use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};
use sintera_domain::ErrorCode;
use sintera_skillopt_adapter::{
    SkillOptAdapter, SkillOptInput, SkillOptLimits, SkillOptStatus, SkillRef, TrainingBundleRef,
};

const CANARY: &str = "credential-canary-value";

struct Fixture {
    root: PathBuf,
    input: SkillOptInput,
    binary: PathBuf,
    process_hash: String,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "sintera-skillopt-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("output")).unwrap();
        std::fs::write(
            root.join("training.json"),
            sintera_skillopt_adapter::fixture::training_trajectory(),
        )
        .unwrap();
        let binary = PathBuf::from(env!("CARGO_BIN_EXE_sintera-skillopt-fixture"));
        let process_hash = SkillOptAdapter::process_identity(&binary).unwrap();
        let input = SkillOptInput {
            schema_version: "1.0".to_owned(),
            experiment_id: "experiment-1".to_owned(),
            baseline_version_id: "version-1".to_owned(),
            skill: SkillRef {
                id: "skill-1".to_owned(),
                version_id: "version-1".to_owned(),
                content: "Run checks.".to_owned(),
                content_hash: hash(b"Run checks."),
            },
            training_bundle: TrainingBundleRef {
                path: "training.json".to_owned(),
                sha256: hash(sintera_skillopt_adapter::fixture::training_trajectory().as_bytes()),
                trajectory_count: 1,
                manifest_hash: "1".repeat(64),
            },
            held_out_manifest_hash: "2".repeat(64),
            seed: 42,
            limits: SkillOptLimits {
                max_input_bytes: 65_536,
                max_patch_bytes: 4096,
                max_output_bytes: 16_384,
                timeout_seconds: 1,
            },
            output_path: "output/result.json".to_owned(),
            created_at: sintera_domain::OffsetDateTime::UNIX_EPOCH,
        };
        Self {
            root,
            input,
            binary,
            process_hash,
        }
    }

    fn adapter(&self, mode: &str) -> SkillOptAdapter {
        self.adapter_with_arguments(vec![mode.to_owned()])
    }

    fn adapter_with_arguments(&self, arguments: Vec<String>) -> SkillOptAdapter {
        SkillOptAdapter::new(
            &self.binary,
            arguments,
            "skillopt-fixture",
            "1.0.0",
            "deterministic-fixture",
            &self.process_hash,
        )
        .unwrap()
        .with_forbidden_secret(CANARY)
        .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn valid_candidate_and_no_change_follow_the_versioned_contract() {
    let fixture = Fixture::new("valid");
    let result = fixture
        .adapter("valid")
        .run(&fixture.input, &fixture.root)
        .unwrap();
    let candidate = result.output.candidate.unwrap();
    assert_eq!(result.output.experiment_id, "experiment-1");
    assert_eq!(candidate.content_hash, hash(candidate.content.as_bytes()));
    assert!(candidate.content.contains("record exact output"));
    assert_eq!(result.optimizer.process_hash, fixture.process_hash);
    assert!(
        fixture
            .root
            .join("output/optimizer-process-started")
            .is_file()
    );

    let fixture = Fixture::new("no-change");
    let result = fixture
        .adapter("no-change")
        .run(&fixture.input, &fixture.root)
        .unwrap();
    assert_eq!(result.output.status, SkillOptStatus::NoChange);
    assert!(result.output.candidate.is_none());
}

#[test]
fn malformed_unknown_identity_hash_nonzero_and_secret_output_are_rejected() {
    for (mode, expected) in [
        ("malformed", ErrorCode::ContractValidationFailed),
        ("unknown-version", ErrorCode::SchemaVersionUnsupported),
        ("wrong-experiment", ErrorCode::ContractValidationFailed),
        ("wrong-optimizer", ErrorCode::ContractValidationFailed),
        ("wrong-hash", ErrorCode::ContractValidationFailed),
        ("nonzero", ErrorCode::ExecutionFailed),
        ("secret-output", ErrorCode::PolicyDenied),
    ] {
        let fixture = Fixture::new(mode);
        let error = fixture
            .adapter(mode)
            .run(&fixture.input, &fixture.root)
            .unwrap_err();
        assert_eq!(error.code(), expected, "mode {mode}");
    }
}

#[test]
fn input_patch_file_and_stdout_limits_are_enforced() {
    for mode in ["large-output", "large-patch", "stdout-large"] {
        let fixture = Fixture::new(mode);
        let error = fixture
            .adapter(mode)
            .run(&fixture.input, &fixture.root)
            .unwrap_err();
        assert_eq!(
            error.code(),
            ErrorCode::ContractValidationFailed,
            "mode {mode}"
        );
    }
    let fixture = Fixture::new("small-input");
    let mut input = fixture.input.clone();
    input.limits.max_input_bytes = 1;
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn invalid_versions_paths_and_empty_training_fail_before_process_launch() {
    let fixture = Fixture::new("unknown-input");
    let mut input = fixture.input.clone();
    input.schema_version = "2.0".to_owned();
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::SchemaVersionUnsupported);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );

    for path in ["../outside.json", "/tmp/outside.json"] {
        let fixture = Fixture::new("path");
        let mut input = fixture.input.clone();
        input.output_path = path.to_owned();
        let error = fixture
            .adapter("valid")
            .run(&input, &fixture.root)
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::PolicyDenied);
        assert!(
            !fixture
                .root
                .join("output/optimizer-process-started")
                .exists()
        );
    }

    let fixture = Fixture::new("empty-training");
    std::fs::create_dir(fixture.root.join("empty")).unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.path = "empty".to_owned();
    input.training_bundle.sha256 = hash(b"");
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn invalid_trajectory_contract_is_rejected_before_process_launch() {
    let fixture = Fixture::new("invalid-trajectory");
    std::fs::write(fixture.root.join("training.json"), "not-json").unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.sha256 = hash(b"not-json");
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[cfg(unix)]
#[test]
fn symlink_escape_is_rejected_before_process_launch() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new("symlink");
    let outside = fixture.root.with_extension("outside.json");
    std::fs::write(
        &outside,
        sintera_skillopt_adapter::fixture::training_trajectory(),
    )
    .unwrap();
    symlink(&outside, fixture.root.join("training-link.json")).unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.path = "training-link.json".to_owned();
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
    let _ = std::fs::remove_file(outside);
}

#[cfg(unix)]
#[test]
fn symlinked_output_parent_is_rejected_even_when_target_is_inside_staging() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new("output-registry-symlink");
    std::fs::remove_dir(fixture.root.join("output")).unwrap();
    std::fs::create_dir(fixture.root.join(".sintera")).unwrap();
    std::fs::write(fixture.root.join(".sintera/sintera.db"), CANARY).unwrap();
    symlink(fixture.root.join(".sintera"), fixture.root.join("output")).unwrap();
    let error = fixture
        .adapter("valid")
        .run(&fixture.input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );

    let fixture = Fixture::new("output-root-symlink");
    std::fs::remove_dir(fixture.root.join("output")).unwrap();
    symlink(&fixture.root, fixture.root.join("output")).unwrap();
    let error = fixture
        .adapter("valid")
        .run(&fixture.input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn timeout_terminates_the_optimizer_process_group() {
    let fixture = Fixture::new("tree");
    let started = Instant::now();
    let error = fixture
        .adapter("tree")
        .run(&fixture.input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ProcessTimeout);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(
        fixture
            .root
            .join("output/optimizer-process-started")
            .is_file()
    );
    assert!(fixture.root.join("output/descendant.pid").is_file());
}

#[test]
fn credentials_are_not_inherited_or_accepted_in_optimizer_input() {
    let fixture = Fixture::new("environment");
    unsafe { std::env::set_var("SINTERA_SKILLOPT_TEST_CANARY", CANARY) };
    let result = fixture.adapter("env").run(&fixture.input, &fixture.root);
    unsafe { std::env::remove_var("SINTERA_SKILLOPT_TEST_CANARY") };
    let result = result.unwrap();
    assert!(!result.output.candidate.unwrap().content.contains(CANARY));

    let fixture = Fixture::new("secret-skill");
    let mut input = fixture.input.clone();
    input.skill.content = CANARY.to_owned();
    input.skill.content_hash = hash(CANARY.as_bytes());
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );

    let fixture = Fixture::new("secret-training");
    std::fs::write(fixture.root.join("training.json"), CANARY).unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.sha256 = hash(CANARY.as_bytes());
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn decoded_multiline_secrets_are_rejected_in_input_training_and_output() {
    let secret = "line1\nline2";
    let fixture = Fixture::new("escaped-skill");
    let mut input = fixture.input.clone();
    input.skill.content = secret.to_owned();
    input.skill.content_hash = hash(secret.as_bytes());
    let adapter = fixture
        .adapter("valid")
        .with_forbidden_secret(secret)
        .unwrap();
    let error = adapter.run(&input, &fixture.root).unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );

    let fixture = Fixture::new("escaped-trajectory");
    let mut trajectory: serde_json::Value =
        serde_json::from_str(&sintera_skillopt_adapter::fixture::training_trajectory()).unwrap();
    trajectory["messages"][0]["content"] = serde_json::Value::String(secret.to_owned());
    trajectory.as_object_mut().unwrap().remove("content_hash");
    let content_hash = hash(&serde_json::to_vec(&trajectory).unwrap());
    trajectory["content_hash"] = serde_json::Value::String(content_hash);
    let bytes = serde_json::to_vec(&trajectory).unwrap();
    std::fs::write(fixture.root.join("training.json"), &bytes).unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.sha256 = hash(&bytes);
    let adapter = fixture
        .adapter("valid")
        .with_forbidden_secret(secret)
        .unwrap();
    let error = adapter.run(&input, &fixture.root).unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );

    let fixture = Fixture::new("escaped-output");
    let output = fixture
        .adapter("valid")
        .run(&fixture.input, &fixture.root)
        .unwrap()
        .output;
    let mut output = serde_json::to_value(output).unwrap();
    output["candidate"]["content"] = serde_json::Value::String(secret.to_owned());
    output["candidate"]["content_hash"] = serde_json::Value::String(hash(secret.as_bytes()));
    std::fs::write(
        fixture.root.join(&fixture.input.output_path),
        output.to_string(),
    )
    .unwrap();
    let adapter = fixture
        .adapter("valid")
        .with_forbidden_secret(secret)
        .unwrap();
    let error = adapter
        .read_output(&fixture.input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
}

#[cfg(unix)]
#[test]
fn fifo_output_is_rejected_without_blocking() {
    let fixture = Fixture::new("fifo");
    let path = fixture.root.join(&fixture.input.output_path);
    let path_string = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: path_string is NUL-terminated and the path is inside the temporary fixture root.
    assert_eq!(unsafe { libc::mkfifo(path_string.as_ptr(), 0o600) }, 0);
    let started = Instant::now();
    let error = fixture
        .adapter("valid")
        .read_output(&fixture.input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn mount_layout_rejects_root_output_and_training_overlap() {
    let fixture = Fixture::new("root-output");
    let mut input = fixture.input.clone();
    input.output_path = "result.json".to_owned();
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );

    let fixture = Fixture::new("training-overlap");
    std::fs::copy(
        fixture.root.join("training.json"),
        fixture.root.join("output/training.json"),
    )
    .unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.path = "output/training.json".to_owned();
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn preexisting_output_hard_link_aliases_are_rejected_before_launch() {
    let fixture = Fixture::new("registry-hard-link");
    std::fs::create_dir(fixture.root.join(".sintera")).unwrap();
    std::fs::write(fixture.root.join(".sintera/sintera.db"), CANARY).unwrap();
    std::fs::hard_link(
        fixture.root.join(".sintera/sintera.db"),
        fixture.root.join("output/registry-copy"),
    )
    .unwrap();
    let error = fixture
        .adapter("valid")
        .run(&fixture.input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );

    let fixture = Fixture::new("training-hard-link");
    std::fs::hard_link(
        fixture.root.join("training.json"),
        fixture.root.join("output/training-copy"),
    )
    .unwrap();
    let error = fixture
        .adapter("valid")
        .run(&fixture.input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn nested_file_and_directory_bundles_preserve_mount_paths() {
    let fixture = Fixture::new("nested-file");
    std::fs::create_dir(fixture.root.join("inputs")).unwrap();
    std::fs::rename(
        fixture.root.join("training.json"),
        fixture.root.join("inputs/training.json"),
    )
    .unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.path = "inputs/training.json".to_owned();
    let adapter =
        fixture.adapter_with_arguments(vec!["inspect-training".to_owned(), String::new()]);
    let result = adapter.run(&input, &fixture.root).unwrap();
    assert_eq!(result.output.candidate.unwrap().content, "training-present");

    let fixture = Fixture::new("directory-bundle");
    std::fs::create_dir(fixture.root.join("training")).unwrap();
    std::fs::rename(
        fixture.root.join("training.json"),
        fixture.root.join("training/case.json"),
    )
    .unwrap();
    let mut input = fixture.input.clone();
    input.training_bundle.path = "training".to_owned();
    input.training_bundle.sha256 = directory_hash(
        "case.json",
        &std::fs::read(fixture.root.join("training/case.json")).unwrap(),
    );
    let adapter =
        fixture.adapter_with_arguments(vec!["inspect-training".to_owned(), "case.json".to_owned()]);
    let result = adapter.run(&input, &fixture.root).unwrap();
    assert_eq!(result.output.candidate.unwrap().content, "training-present");
}

#[test]
fn staged_trajectory_count_must_match_the_declared_bundle() {
    let fixture = Fixture::new("trajectory-count");
    let mut input = fixture.input.clone();
    input.training_bundle.trajectory_count = 2;
    let error = fixture
        .adapter("valid")
        .run(&input, &fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn kernel_sandbox_denies_outside_files_and_network_access() {
    let fixture = Fixture::new("outside-read");
    let outside = fixture.root.with_extension("canary");
    std::fs::write(&outside, CANARY).unwrap();
    let adapter = fixture.adapter_with_arguments(vec![
        "read-outside".to_owned(),
        outside.to_string_lossy().into_owned(),
    ]);
    let result = adapter.run(&fixture.input, &fixture.root).unwrap();
    assert_eq!(
        result.output.candidate.unwrap().content,
        "outside-read-denied"
    );
    let _ = std::fs::remove_file(outside);

    let fixture = Fixture::new("network");
    let result = fixture
        .adapter("network")
        .run(&fixture.input, &fixture.root)
        .unwrap();
    assert_eq!(result.output.candidate.unwrap().content, "network-denied");
}

#[test]
fn sandbox_keeps_registry_invisible_and_training_read_only() {
    let fixture = Fixture::new("registry-invisible");
    std::fs::create_dir(fixture.root.join(".sintera")).unwrap();
    std::fs::write(fixture.root.join(".sintera/sintera.db"), CANARY).unwrap();
    let adapter = fixture.adapter_with_arguments(vec![
        "read-outside".to_owned(),
        "/sintera/.sintera/sintera.db".to_owned(),
    ]);
    let result = adapter.run(&fixture.input, &fixture.root).unwrap();
    assert_eq!(
        result.output.candidate.unwrap().content,
        "outside-read-denied"
    );

    let fixture = Fixture::new("read-only-training");
    let result = fixture
        .adapter("modify-training")
        .run(&fixture.input, &fixture.root)
        .unwrap();
    assert_eq!(
        result.output.candidate.unwrap().content,
        "training-write-denied"
    );
    let training = std::fs::read(fixture.root.join("training.json")).unwrap();
    assert_eq!(hash(&training), fixture.input.training_bundle.sha256);
}

#[test]
fn executable_identity_is_pinned_before_launch() {
    let fixture = Fixture::new("wrong-binary");
    let error = SkillOptAdapter::new(
        &fixture.binary,
        vec!["valid".to_owned()],
        "skillopt-fixture",
        "1.0.0",
        "deterministic-fixture",
        &"0".repeat(64),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::EvidenceImmutable);
    assert!(
        !fixture
            .root
            .join("output/optimizer-process-started")
            .exists()
    );
}

#[test]
fn output_contract_requires_candidate_and_rejects_unknown_fields() {
    let fixture = Fixture::new("output-fields");
    let result = fixture
        .adapter("valid")
        .run(&fixture.input, &fixture.root)
        .unwrap();
    let mut value = serde_json::to_value(result.output).unwrap();
    value.as_object_mut().unwrap().remove("candidate");
    assert!(sintera_skillopt_adapter::SkillOptOutput::from_json(&value.to_string()).is_err());
    let result = fixture.adapter("valid");
    let second = Fixture::new("output-unknown-field");
    let result = result.run(&second.input, &second.root).unwrap();
    let mut value = serde_json::to_value(result.output).unwrap();
    value["unexpected"] = serde_json::Value::Bool(true);
    assert!(sintera_skillopt_adapter::SkillOptOutput::from_json(&value.to_string()).is_err());
}

fn directory_hash(relative: &str, bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update((relative.len() as u64).to_le_bytes());
    hasher.update(relative.as_bytes());
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
