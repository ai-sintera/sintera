mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::json;
use sintera_tools::{CancellationToken, ToolResultStatus};

use common::{ENVIRONMENT_LOCK, Fixture, call, command_policy, sealed_policy_with_command};

fn assert_terminated(pid_file: &Path) {
    let pid: i32 = fs::read_to_string(pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut terminated = false;
    for _ in 0..100 {
        let state = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| stat.split_whitespace().nth(2).map(str::to_owned));
        if state.as_deref().is_none_or(|state| state == "Z") {
            terminated = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(terminated, "descendant {pid} survived tool cleanup");
}

#[test]
fn command_uses_fixed_argv_explicit_environment_and_no_provider_credentials() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let command = command_policy("fixture-env", "env", 2, 4096);
    let (gateway, audit) = fixture.gateway(sealed_policy_with_command(command));
    unsafe { std::env::set_var("SINTERA_PROVIDER_TEST_CANARY", "provider-canary-13") };
    let result = gateway
        .dispatch(
            call("command", json!({"id": "fixture-env", "arguments": {}})),
            None,
        )
        .unwrap();
    unsafe { std::env::remove_var("SINTERA_PROVIDER_TEST_CANARY") };
    assert_eq!(result.status, ToolResultStatus::Succeeded, "{result:?}");
    let stdout = result.data["stdout"].as_str().unwrap();
    assert!(stdout.contains("provider_canary=false"));
    assert!(stdout.contains("allowed=visible"));
    assert!(
        !serde_json::to_string(&audit.events())
            .unwrap()
            .contains("provider-canary-13")
    );

    for call in [
        call("command", json!({"id": "not-allowed", "arguments": {}})),
        call(
            "command",
            json!({"id": "fixture-env", "arguments": {"program": "/bin/sh"}}),
        ),
        call(
            "command",
            json!({"id": "fixture-env", "arguments": {}, "executable": "/bin/sh"}),
        ),
    ] {
        let denied = gateway.dispatch(call, None).unwrap();
        assert_eq!(denied.status, ToolResultStatus::Denied);
        assert!(matches!(
            denied.policy_decision.reason_code.as_str(),
            "command_denied" | "invalid_arguments"
        ));
    }
}

#[test]
fn executable_identity_and_dynamic_argument_templates_fail_closed() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let mut wrong_hash = command_policy("wrong-hash", "env", 2, 4096);
    wrong_hash.executable_sha256 = "00".repeat(32);
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(wrong_hash));
    let result = gateway
        .dispatch(
            call("command", json!({"id": "wrong-hash", "arguments": {}})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Denied);
    assert_eq!(result.policy_decision.reason_code, "command_denied");

    let mut dynamic = command_policy("dynamic", "env", 2, 4096);
    dynamic.argument_schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"argument": {"type": "string"}},
        "required": ["argument"]
    });
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(dynamic));
    let result = gateway
        .dispatch(
            call("command", json!({"id": "dynamic", "arguments": {}})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Denied);
    assert_eq!(result.policy_decision.reason_code, "command_denied");
}

#[test]
fn output_flood_is_cut_off_and_the_process_group_is_killed() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let command = command_policy("flood", "flood", 30, 128);
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(command));
    let started = Instant::now();
    let result = gateway
        .dispatch(
            call("command", json!({"id": "flood", "arguments": {}})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Failed);
    assert_eq!(result.data["reason_code"], "output_limit_exceeded");
    assert!(serde_json::to_vec(&result).unwrap().len() < 16 * 1024);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn non_utf8_command_output_is_a_bounded_stable_failure() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let command = command_policy("non-utf8", "non-utf8", 2, 4096);
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(command));
    let result = gateway
        .dispatch(
            call("command", json!({"id": "non-utf8", "arguments": {}})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Failed);
    assert_eq!(result.data["reason_code"], "non_utf8_output");
    assert!(serde_json::to_vec(&result).unwrap().len() < 4096);
}

#[test]
fn timeout_kills_and_reaps_all_descendants() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let mut command = command_policy("timeout", "tree", 1, 4096);
    command.environment.insert(
        "SINTERA_FIXTURE_PID_FILE".into(),
        fixture
            .worktree
            .path()
            .join("src/descendant.pid")
            .to_string_lossy()
            .into_owned(),
    );
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(command));
    let started = Instant::now();
    let result = gateway
        .dispatch(
            call("command", json!({"id": "timeout", "arguments": {}})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Timeout);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_terminated(&fixture.worktree.path().join("src/descendant.pid"));
}

#[test]
fn cancellation_kills_and_reaps_all_descendants() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let mut command = command_policy("cancel", "tree", 30, 4096);
    command.environment.insert(
        "SINTERA_FIXTURE_PID_FILE".into(),
        fixture
            .worktree
            .path()
            .join("src/descendant.pid")
            .to_string_lossy()
            .into_owned(),
    );
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(command));
    let cancellation = CancellationToken::new();
    let trigger = cancellation.clone();
    let pid_file = fixture.worktree.path().join("src/descendant.pid");
    let observed_pid = pid_file.clone();
    let thread = std::thread::spawn(move || {
        for _ in 0..150 {
            if observed_pid.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        trigger.cancel();
    });
    let result = gateway
        .dispatch_cancellable(
            call("command", json!({"id": "cancel", "arguments": {}})),
            None,
            &cancellation,
        )
        .unwrap();
    thread.join().unwrap();
    assert_eq!(result.status, ToolResultStatus::Cancelled);
    assert_terminated(&pid_file);
}

#[test]
fn early_leader_exit_does_not_leave_a_descendant_or_hanging_reader() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let mut command = command_policy("orphan", "orphan", 2, 4096);
    command.environment.insert(
        "SINTERA_FIXTURE_PID_FILE".into(),
        fixture
            .worktree
            .path()
            .join("src/descendant.pid")
            .to_string_lossy()
            .into_owned(),
    );
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(command));
    let started = Instant::now();
    gateway
        .dispatch(
            call("command", json!({"id": "orphan", "arguments": {}})),
            None,
        )
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_terminated(&fixture.worktree.path().join("src/descendant.pid"));
}

#[test]
fn denied_name_files_block_commands_and_git_control_is_not_readable() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    fs::write(
        fixture.worktree.path().join(".env"),
        "OPENAI_API_KEY=fixture-canary-not-a-real-secret",
    )
    .unwrap();
    let command = command_policy("credential-scan", "env", 2, 4096);
    let (gateway, audit) = fixture.gateway(sealed_policy_with_command(command));
    let result = gateway
        .dispatch(
            call("command", json!({"id": "credential-scan", "arguments": {}})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Denied);
    assert_eq!(result.policy_decision.reason_code, "credential_path");
    assert!(
        !audit
            .events()
            .iter()
            .any(|event| event.event_type == "tool.call.intent_recorded")
    );
    assert!(
        !serde_json::to_string(&audit.events())
            .unwrap()
            .contains("fixture-canary")
    );

    fs::remove_file(fixture.worktree.path().join(".env")).unwrap();
    let mut command = command_policy("git-control", "read-outside", 2, 4096);
    command.environment.insert(
        "SINTERA_FIXTURE_OUTSIDE".into(),
        fixture
            .worktree
            .path()
            .join(".git")
            .to_string_lossy()
            .into_owned(),
    );
    let (gateway, _) = fixture.gateway(sealed_policy_with_command(command));
    let result = gateway
        .dispatch(
            call("command", json!({"id": "git-control", "arguments": {}})),
            None,
        )
        .unwrap();
    assert_eq!(result.status, ToolResultStatus::Succeeded, "{result:?}");
    assert!(
        result.data["stdout"]
            .as_str()
            .unwrap()
            .contains("outside-denied")
    );
}

#[test]
fn network_and_outside_filesystem_access_are_kernel_denied() {
    let _guard = ENVIRONMENT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new();
    let outside = fixture.outside();
    let original = fs::read_to_string(&outside).unwrap();
    for (id, mode) in [
        ("network", "network"),
        ("read-outside", "read-outside"),
        ("write-outside", "write-outside"),
    ] {
        let mut command = command_policy(id, mode, 2, 4096);
        command.environment.insert(
            "SINTERA_FIXTURE_OUTSIDE".into(),
            outside.to_string_lossy().into_owned(),
        );
        let (gateway, _) = fixture.gateway(sealed_policy_with_command(command));
        let result = gateway
            .dispatch(call("command", json!({"id": id, "arguments": {}})), None)
            .unwrap();
        assert_eq!(result.status, ToolResultStatus::Succeeded, "mode: {mode}");
        assert!(result.data["stdout"].as_str().unwrap().contains("denied"));
    }
    assert_eq!(fs::read_to_string(outside).unwrap(), original);
}
