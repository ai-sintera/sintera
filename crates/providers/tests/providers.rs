use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sintera_domain::{ErrorCode, TaskRole};
use sintera_providers::{
    DeterministicProvider, ProcessProvider, Provider, ProviderRequest, ProviderResponse,
};

static ENVIRONMENT_LOCK: Mutex<()> = Mutex::new(());
const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const CANARY_ENV: &str = "SINTERA_PROVIDER_TEST_CANARY";
const CANARY: &str = "sintera-test-credential-7f4a9c2d";

fn request(role: TaskRole, brief: &str) -> ProviderRequest {
    ProviderRequest {
        schema_version: "1.0".to_owned(),
        run_id: "run-1".to_owned(),
        task_id: "task-1".to_owned(),
        session_id: "session-1".to_owned(),
        attempt: 1,
        role,
        harness: "structured".to_owned(),
        brief: brief.to_owned(),
        base_revision: BASE.to_owned(),
        candidate_revision: None,
        context: String::new(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sintera-provider-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn process_provider(timeout: Duration) -> ProcessProvider {
    ProcessProvider::new(
        env!("CARGO_BIN_EXE_sintera-provider-fixture"),
        "process-fixture",
        "fixture-v1",
    )
    .unwrap()
    .with_timeout(timeout)
}

#[test]
fn deterministic_provider_covers_all_structured_roles() {
    let provider = DeterministicProvider::new();
    let directory = scratch("deterministic");
    let plan = provider
        .execute(&request(TaskRole::Planner, "Fix fixture"), &directory)
        .unwrap();
    assert!(plan.writes.is_empty());
    assert!(plan.review.is_none());
    assert!(plan.messages[0].content.contains("Plan"));

    let worker = provider
        .execute(&request(TaskRole::Worker, "Fix fixture"), &directory)
        .unwrap();
    assert_eq!(worker.writes[0].path, "FIXTURE.md");
    assert!(worker.writes[0].content.contains("Fix fixture"));
    assert!(
        !serde_json::to_string(&worker)
            .unwrap()
            .contains("tool_call_id\":null")
    );

    let review = provider
        .execute(&request(TaskRole::Reviewer, "Fix fixture"), &directory)
        .unwrap();
    assert!(review.writes.is_empty());
    assert_eq!(review.review.unwrap().decision.as_str(), "approved");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn request_and_response_reject_unknown_versions_and_fields() {
    let mut value = serde_json::to_value(request(TaskRole::Worker, "brief")).unwrap();
    value["schema_version"] = serde_json::Value::String("2.0".to_owned());
    let parsed: ProviderRequest = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(
        parsed.validate().unwrap_err().code(),
        ErrorCode::SchemaVersionUnsupported
    );
    value["unexpected"] = serde_json::Value::Bool(true);
    assert!(serde_json::from_value::<ProviderRequest>(value).is_err());

    let response = ProviderResponse {
        schema_version: "2.0".to_owned(),
        messages: vec![],
        writes: vec![],
        review: None,
    };
    assert_eq!(
        response.validate().unwrap_err().code(),
        ErrorCode::SchemaVersionUnsupported
    );
}

#[test]
fn process_adapter_executes_versioned_json_without_inheriting_credentials() {
    let _guard = ENVIRONMENT_LOCK.lock().unwrap();
    // This test does not access the environment concurrently; the child must not inherit this value.
    unsafe { std::env::set_var(CANARY_ENV, CANARY) };
    let directory = scratch("process");
    let response = process_provider(Duration::from_secs(2))
        .execute(&request(TaskRole::Worker, "fixture:env"), &directory)
        .unwrap();
    let rendered = serde_json::to_string(&response).unwrap();
    assert!(rendered.contains("environment-absent"));
    assert!(!rendered.contains(CANARY));
    unsafe { std::env::remove_var(CANARY_ENV) };
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn malformed_unknown_and_oversized_process_output_fail_closed() {
    for (brief, code) in [
        ("fixture:malformed", ErrorCode::ContractValidationFailed),
        (
            "fixture:unknown-version",
            ErrorCode::SchemaVersionUnsupported,
        ),
        ("fixture:nonzero", ErrorCode::ExecutionFailed),
    ] {
        let directory = scratch("invalid");
        let error = process_provider(Duration::from_secs(2))
            .execute(&request(TaskRole::Worker, brief), &directory)
            .unwrap_err();
        assert_eq!(error.code(), code, "brief: {brief}");
        fs::remove_dir_all(directory).unwrap();
    }

    let directory = scratch("oversized");
    let error = process_provider(Duration::from_secs(2))
        .with_output_limits(128, 128)
        .execute(&request(TaskRole::Worker, "fixture:large"), &directory)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(unix)]
#[test]
fn timeout_kills_and_reaps_the_provider_process_group() {
    let directory = scratch("timeout");
    let started = Instant::now();
    let error = process_provider(Duration::from_millis(150))
        .execute(&request(TaskRole::Worker, "fixture:tree"), &directory)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ProcessTimeout);
    assert!(started.elapsed() < Duration::from_secs(5));

    let pid: i32 = fs::read_to_string(directory.join("descendant.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut terminated = false;
    for _ in 0..50 {
        let state = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| stat.split_whitespace().nth(2).map(str::to_owned));
        if state.as_deref().is_none_or(|state| state == "Z") {
            terminated = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(terminated, "descendant {pid} survived the provider timeout");
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(unix)]
#[test]
fn leader_exit_terminates_descendants_before_reader_join() {
    let directory = scratch("orphan");
    let started = Instant::now();
    let response = process_provider(Duration::from_millis(500))
        .execute(&request(TaskRole::Worker, "fixture:orphan"), &directory)
        .unwrap();
    assert!(!response.writes.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "reader join waited for the descendant: {:?}",
        started.elapsed()
    );

    let pid: i32 = fs::read_to_string(directory.join("descendant.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut terminated = false;
    for _ in 0..50 {
        let state = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| stat.split_whitespace().nth(2).map(str::to_owned));
        if state.as_deref().is_none_or(|state| state == "Z") {
            terminated = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(terminated, "descendant {pid} survived leader cleanup");
    fs::remove_dir_all(directory).unwrap();
}
