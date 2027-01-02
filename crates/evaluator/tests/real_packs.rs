use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_domain::{
    ApprovalPolicy, ErrorCode, ExecutionPolicy, FilesystemPolicy, NetworkDefault, NetworkPolicy,
    OffsetDateTime, ResourceLimits, RetentionPolicy, Run, RunState,
};
use sintera_evaluator::{
    CandidateRecordV2, CandidateVerificationState, CheckStatusV2, DiagnosticSanitizer,
    EvidenceUsageStatus, EvidenceUsageV2, IndependentEvaluator, RealVerificationEngine,
    RealVerificationRequest, ReviewDecision, ReviewRecordV2, TrustedEvaluator,
    TrustedEvaluatorPack, VerificationEngine, VerificationRequest, fixture_evaluator_pack,
};
use sintera_storage::Store;
use sintera_worktree::{WorktreeManager, create_contained_directory};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
const CANARY: &str = "sintera-evaluator-credential-91c07e";

#[derive(Default)]
struct Sanitizer;

impl DiagnosticSanitizer for Sanitizer {
    fn sanitize(&self, input: &str) -> String {
        input.replace(CANARY, "[REDACTED:test-canary]")
    }
}

struct Fixture {
    root: PathBuf,
    repository: PathBuf,
    run: Run,
    artifact_root: PathBuf,
    worktree_path: PathBuf,
    candidate: String,
}

impl Fixture {
    fn new(project: &str, name: &str) -> Self {
        let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sintera-real-evaluator-{}-{sequence}-{name}",
            std::process::id()
        ));
        let repository = root.join("repository");
        copy_project(project, &repository);
        git(&repository, &["init", "--quiet"]);
        git(&repository, &["config", "user.name", "Fixture"]);
        git(
            &repository,
            &["config", "user.email", "fixture@example.invalid"],
        );
        git(&repository, &["add", "."]);
        git(&repository, &["commit", "--quiet", "-m", "base"]);
        let base = head(&repository);
        fs::write(
            repository.join("CANDIDATE.txt"),
            format!("candidate {name}\n"),
        )
        .unwrap();
        git(&repository, &["add", "CANDIDATE.txt"]);
        git(&repository, &["commit", "--quiet", "-m", "candidate"]);
        let candidate = head(&repository);
        assert_ne!(base, candidate);

        let run_id = format!("run-{name}-{sequence}");
        let now = OffsetDateTime::now_utc();
        let mut run = Run::new(
            &run_id,
            "evaluate the exact candidate",
            repository.to_str().unwrap(),
            &base,
            1,
            0,
            now,
        )
        .unwrap();
        run.transition_to(RunState::Admitted, now).unwrap();
        run.transition_to(RunState::Planning, now).unwrap();
        run.transition_to(RunState::Running, now).unwrap();
        run.begin_verification(&candidate, now).unwrap();
        let manager = WorktreeManager::in_repository(&repository).unwrap();
        let worktree_path = manager.path_for(&run_id).unwrap();
        run.worktree_path = Some(worktree_path.to_str().unwrap().to_owned());
        manager.create(&run_id, &candidate).unwrap();
        let artifact_root = create_contained_directory(
            &repository,
            repository.join(".sintera/artifacts").join(&run_id),
            "test artifact root",
        )
        .unwrap();
        Self {
            root,
            repository,
            run,
            artifact_root,
            worktree_path,
            candidate,
        }
    }

    #[cfg(unix)]
    fn with_committed_symlink(mut self) -> Self {
        std::os::unix::fs::symlink("/etc", self.repository.join("candidate-link")).unwrap();
        git(&self.repository, &["add", "candidate-link"]);
        git(
            &self.repository,
            &["commit", "--quiet", "-m", "link candidate"],
        );
        self.candidate = head(&self.repository);
        self.run.candidate_revision = Some(self.candidate.clone());
        git(&self.worktree_path, &["reset", "--hard", &self.candidate]);
        self
    }

    fn trusted_root(&self) -> PathBuf {
        self.root.join("trusted")
    }

    fn request(&self, packs: Vec<TrustedEvaluatorPack>) -> RealVerificationRequest {
        RealVerificationRequest {
            run: self.run.clone(),
            worktree_path: self.worktree_path.clone(),
            artifact_root: self.artifact_root.clone(),
            packs,
            execution_policy: policy(),
            configuration_hash: "11".repeat(32),
            provider_profile_hash: "22".repeat(32),
            disclosure_grant_hash: "33".repeat(32),
            candidate: CandidateRecordV2 {
                candidate_revision: self.candidate.clone(),
                parent_revision: None,
                repair_sequence: 0,
                verification_state: CandidateVerificationState::Verifying,
                candidate_evidence_hash: None,
            },
            review: ReviewRecordV2 {
                review_id: "review-real-fixture".into(),
                candidate_revision: self.candidate.clone(),
                reviewer_session_id: "session-independent-reviewer".into(),
                decision: ReviewDecision::Approved,
                review_hash: String::new(),
            }
            .seal()
            .unwrap(),
            trajectories: Vec::new(),
            model_usage: EvidenceUsageV2 {
                status: EvidenceUsageStatus::Unknown,
                input_tokens: None,
                output_tokens: None,
                cost_micro_usd: None,
                currency: None,
            },
            artifacts: Vec::new(),
            evaluated_at: OffsetDateTime::now_utc(),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn real_rust_pack_executes_test_lint_typecheck_and_build_in_isolated_worktrees() {
    let fixture = Fixture::new("rust", "rust-success");
    let cargo = tool("cargo");
    let checks = vec![
        check(
            "rust-test",
            "test",
            &cargo,
            &["test", "--offline", "--locked"],
            60,
        ),
        check(
            "rust-lint",
            "lint",
            &cargo,
            &["clippy", "--offline", "--locked", "--", "-D", "warnings"],
            60,
        ),
        check(
            "rust-typecheck",
            "typecheck",
            &cargo,
            &["check", "--offline", "--locked"],
            60,
        ),
        check(
            "rust-build",
            "build",
            &cargo,
            &["build", "--offline", "--locked"],
            60,
        ),
    ];
    let pack = write_pack(&fixture, "rust-real-checks", "rust", &cargo, checks);
    let expected_checks = pack.checks.clone();
    let evaluator = TrustedEvaluator::new(&Sanitizer);
    let report = evaluator.evaluate(&fixture.request(vec![pack])).unwrap();

    assert_eq!(report.results.len(), 4);
    assert_eq!(
        expected_checks
            .iter()
            .map(|check| check.kind.as_str())
            .collect::<BTreeSet<_>>(),
        ["build", "lint", "test", "typecheck"].into_iter().collect()
    );
    for result in &report.results {
        assert_eq!(result.status, CheckStatusV2::Passed, "{result:?}");
        assert_eq!(result.exit_code, Some(0));
        assert_eq!(result.candidate_revision, fixture.candidate);
        assert_eq!(result.run_id, fixture.run.id);
        assert_eq!(result.pack_id, "rust-real-checks");
        assert_eq!(result.command_identity.executable, cargo.to_str().unwrap());
        result.validate_structure().unwrap();
    }
    assert_only_original_worktree_remains(&fixture);
}

#[test]
fn real_node_pack_executes_test_lint_typecheck_and_build_in_isolated_worktrees() {
    let fixture = Fixture::new("node", "node-success");
    let node = tool("node");
    let checks = vec![
        check("node-test", "test", &node, &["--test", "test.js"], 20),
        check("node-lint", "lint", &node, &["--check", "index.js"], 20),
        check("node-typecheck", "typecheck", &node, &["typecheck.js"], 20),
        check("node-build", "build", &node, &["build.js"], 20),
    ];
    let pack = write_pack(&fixture, "node-real-checks", "node", &node, checks);
    let evaluator = TrustedEvaluator::new(&Sanitizer);
    let report = evaluator.evaluate(&fixture.request(vec![pack])).unwrap();

    assert_eq!(report.results.len(), 4);
    for result in &report.results {
        assert_eq!(result.status, CheckStatusV2::Passed, "{result:?}");
        assert_eq!(result.exit_code, Some(0));
        assert_eq!(result.candidate_revision, fixture.candidate);
        assert_eq!(result.pack_id, "node-real-checks");
        result.validate_structure().unwrap();
    }
    assert!(
        report.results[2]
            .diagnostics
            .contains("interface typecheck passed")
    );
    assert!(report.results[3].diagnostics.contains("dist/output.txt"));
    assert_only_original_worktree_remains(&fixture);
}

#[test]
fn failed_real_check_preserves_useful_redacted_diagnostics() {
    let fixture = Fixture::new("node", "node-redaction");
    // Uncommitted worker-worktree edits are deliberately different: evaluation must use a fresh checkout
    // of the pinned candidate rather than this mutable path.
    fs::write(
        fixture.worktree_path.join("test.js"),
        "this uncommitted content must not be evaluated",
    )
    .unwrap();
    let node = tool("node");
    let failing = check(
        "node-test",
        "test",
        &node,
        &[
            "-e",
            &format!("console.error('deliberate failing diagnostic {CANARY}'); process.exit(1)"),
        ],
        20,
    );
    let pack = write_pack(&fixture, "node-redaction", "node", &node, vec![failing]);
    let report = TrustedEvaluator::new(&Sanitizer)
        .evaluate(&fixture.request(vec![pack]))
        .unwrap();
    assert_eq!(report.results[0].status, CheckStatusV2::Failed);
    assert_eq!(report.results[0].exit_code, Some(1));
    assert!(
        report.results[0]
            .diagnostics
            .contains("deliberate failing diagnostic")
    );
    assert!(
        report.results[0]
            .diagnostics
            .contains("[REDACTED:test-canary]")
    );
    assert!(!report.results[0].diagnostics.contains(CANARY));
    assert_only_original_worktree_remains(&fixture);
}

#[test]
fn pack_manifest_source_executable_and_selection_identities_fail_closed() {
    let fixture = Fixture::new("node", "pack-identity");
    let node = tool("node");
    let checks = vec![check(
        "node-test",
        "test",
        &node,
        &["--check", "index.js"],
        20,
    )];
    let path = pack_path(&fixture, "node-identity", "2.0.0");
    let value = pack_value(&fixture, "node-identity", "node", &node, checks.clone());
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let loaded = TrustedEvaluatorPack::load(&path).unwrap();
    assert_eq!(loaded.id, "node-identity");
    assert_eq!(loaded.version, "2.0.0");
    assert_eq!(loaded.content_hash, value["content_hash"].as_str().unwrap());

    let mut tampered = value.clone();
    tampered["checks"][0]["environment"]["CI"] = Value::String("false".into());
    fs::write(&path, serde_json::to_vec(&tampered).unwrap()).unwrap();
    assert_eq!(
        TrustedEvaluatorPack::load(&path).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );

    fs::write(
        fixture.trusted_root().join("implementation.txt"),
        "substituted\n",
    )
    .unwrap();
    assert_eq!(
        TrustedEvaluatorPack::load(&path).unwrap_err().code(),
        ErrorCode::ContractValidationFailed
    );

    let mut wrong_executable = value;
    fs::write(
        fixture.trusted_root().join("implementation.txt"),
        "sintera-fixed-process-evaluator-v2\n",
    )
    .unwrap();
    wrong_executable["checks"][0]["executable_sha256"] = Value::String("00".repeat(32));
    seal_pack_independently(&fixture, &mut wrong_executable);
    fs::write(&path, serde_json::to_vec(&wrong_executable).unwrap()).unwrap();
    assert_eq!(
        TrustedEvaluatorPack::load(&path).unwrap_err().code(),
        ErrorCode::PolicyDenied
    );
}

#[test]
fn untrusted_commands_environments_paths_and_symlinks_are_denied_before_execution() {
    let fixture = Fixture::new("node", "policy-denials");
    let node = tool("node");
    let shell = Path::new("/bin/sh").canonicalize().unwrap();
    let error = write_pack_error(
        &fixture,
        "shell-command",
        "node",
        &shell,
        vec![check("shell", "test", &shell, &["-c", "exit 0"], 20)],
    );
    assert_eq!(error.code(), ErrorCode::PolicyDenied);

    for (name, value) in [
        ("LD_PRELOAD", "/tmp/untrusted.so"),
        ("OPENAI_API_KEY", CANARY),
    ] {
        let mut check = check("environment", "test", &node, &["--check", "index.js"], 20);
        check["environment"][name] = Value::String(value.into());
        let error = write_pack_error(&fixture, "bad-environment", "node", &node, vec![check]);
        assert_eq!(error.code(), ErrorCode::PolicyDenied);
    }

    for directory in ["../outside", "/tmp", ".git"] {
        let mut check = check("path", "test", &node, &["--check", "index.js"], 20);
        check["working_directory"] = Value::String(directory.into());
        let error = write_pack_error(&fixture, "bad-path", "node", &node, vec![check]);
        assert_eq!(error.code(), ErrorCode::PolicyDenied);
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            fixture.trusted_root().join("implementation.txt"),
            fixture.trusted_root().join("source-link"),
        )
        .unwrap();
        let checks = vec![check(
            "node-test",
            "test",
            &node,
            &["--check", "index.js"],
            20,
        )];
        let mut value = pack_value(&fixture, "source-symlink", "node", &node, checks);
        let source = fixture.trusted_root().join("source-link");
        value["source_hashes"][0]["path"] = Value::String("source-link".into());
        value["source_hashes"][0]["sha256"] =
            Value::String(hex(&Sha256::digest(fs::read(&source).unwrap())));
        seal_pack_independently(&fixture, &mut value);
        let path = pack_path(&fixture, "source-symlink", "2.0.0");
        fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
        // seal_pack_independently deliberately hashes bytes, never making the link trusted.
        let error =
            TrustedEvaluatorPack::load(pack_path(&fixture, "source-symlink", "2.0.0")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::PolicyDenied);
    }

    let linked = Fixture::new("node", "candidate-symlink").with_committed_symlink();
    let pack = write_pack(
        &linked,
        "candidate-symlink-pack",
        "node",
        &node,
        vec![check(
            "node-test",
            "test",
            &node,
            &["--check", "index.js"],
            20,
        )],
    );
    let report = TrustedEvaluator::new(&Sanitizer)
        .evaluate(&linked.request(vec![pack]))
        .unwrap();
    assert_eq!(report.results[0].status, CheckStatusV2::Denied);
    assert!(report.results[0].diagnostics.contains("link_escape"));
}

#[test]
fn output_flood_timeout_descendants_and_network_fail_closed() {
    let node = tool("node");
    let flood_fixture = Fixture::new("node", "output-flood");
    let mut flood = check(
        "node-flood",
        "test",
        &node,
        &["-e", "process.stdout.write('x'.repeat(200000))"],
        20,
    );
    flood["max_output_bytes"] = Value::from(64);
    let pack = write_pack(&flood_fixture, "node-flood", "node", &node, vec![flood]);
    let report = TrustedEvaluator::new(&Sanitizer)
        .evaluate(&flood_fixture.request(vec![pack]))
        .unwrap();
    assert_eq!(report.results[0].status, CheckStatusV2::Denied);
    assert!(
        report.results[0]
            .diagnostics
            .contains("output_limit_exceeded")
    );
    assert!(report.results[0].diagnostics.len() <= 65_536);

    let timeout_fixture = Fixture::new("node", "process-timeout");
    let timeout = check(
        "node-timeout",
        "test",
        &node,
        &[
            "-e",
            "require('node:child_process').spawn(process.execPath,['-e','setInterval(()=>{},1000)']);setInterval(()=>{},1000)",
        ],
        1,
    );
    let pack = write_pack(
        &timeout_fixture,
        "node-timeout",
        "node",
        &node,
        vec![timeout],
    );
    let report = TrustedEvaluator::new(&Sanitizer)
        .evaluate(&timeout_fixture.request(vec![pack]))
        .unwrap();
    assert_eq!(report.results[0].status, CheckStatusV2::Timeout);
    assert!(report.results[0].diagnostics.contains("timeout"));
    assert_no_live_process_in(&timeout_fixture, "node-timeout");

    let network_fixture = Fixture::new("node", "network-denial");
    let network = check(
        "node-network",
        "test",
        &node,
        &["-e", "require('node:net').connect(9,'127.0.0.1')"],
        20,
    );
    let pack = write_pack(
        &network_fixture,
        "node-network",
        "node",
        &node,
        vec![network],
    );
    let report = TrustedEvaluator::new(&Sanitizer)
        .evaluate(&network_fixture.request(vec![pack]))
        .unwrap();
    assert_eq!(report.results[0].status, CheckStatusV2::Failed);
    assert!(report.results[0].diagnostics.contains("EPERM"));
}

#[test]
fn explicit_environment_replaces_ambient_credentials_and_fixture_v1_is_not_a_real_pack() {
    let fixture = Fixture::new("node", "environment-clear");
    let node = tool("node");
    let mut environment = check(
        "node-environment",
        "test",
        &node,
        &[
            "-e",
            "const names=Object.keys(process.env).sort();if(names.join(',')!=='CI')throw new Error(names.join(','));console.log('explicit environment only')",
        ],
        20,
    );
    environment["environment"] = json!({"CI": "true"});
    let pack = write_pack(
        &fixture,
        "node-environment",
        "node",
        &node,
        vec![environment],
    );
    let report = TrustedEvaluator::new(&Sanitizer)
        .evaluate(&fixture.request(vec![pack]))
        .unwrap();
    assert_eq!(
        report.results[0].status,
        CheckStatusV2::Passed,
        "{report:?}"
    );
    assert!(
        report.results[0]
            .diagnostics
            .contains("explicit environment only")
    );

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let error = TrustedEvaluatorPack::load(root.join("verification-packs/fixture-checks.json"))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::SchemaVersionUnsupported);
    let mut real_run = fixture.run.clone();
    real_run.evaluator_version_id = Some("node-environment@2.0.0:operator-selected".into());
    let request = VerificationRequest {
        run: real_run,
        tasks: Vec::new(),
        sessions: Vec::new(),
        artifact_root: fixture.artifact_root.clone(),
        worktree_path: fixture.worktree_path.clone(),
        evaluated_at: OffsetDateTime::now_utc(),
    };
    let store = Store::open(fixture.repository.join(".sintera/sintera.db")).unwrap();
    let error = IndependentEvaluator.evaluate(&store, &request).unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    let fixture = fixture_evaluator_pack().unwrap();
    assert_eq!(fixture.schema_version, "1.0");
    assert_eq!(fixture.command, ["internal:fixture-candidate-v1"]);
}

fn check(
    id: &str,
    kind: &str,
    executable: &Path,
    arguments: &[&str],
    timeout_seconds: u64,
) -> Value {
    let environment = if id.starts_with("rust-") {
        json!({
            "CARGO_TERM_COLOR": "never",
            "CARGO_NET_OFFLINE": "true",
            "CARGO_TARGET_DIR": "target",
            "TMPDIR": "target",
            "HOME": "/nonexistent",
            "PATH": format!("{}:/usr/bin:/bin", executable.parent().unwrap().display())
        })
    } else {
        json!({"CI": "true"})
    };
    json!({
        "id": id,
        "kind": kind,
        "executable": executable.to_str().unwrap(),
        "executable_sha256": hex(&Sha256::digest(fs::read(executable).unwrap())),
        "fixed_arguments": arguments,
        "working_directory": ".",
        "environment": environment,
        "timeout_seconds": timeout_seconds,
        "max_output_bytes": 65536,
        "network": "deny"
    })
}

fn write_pack(
    fixture: &Fixture,
    id: &str,
    project_kind: &str,
    executable: &Path,
    checks: Vec<Value>,
) -> TrustedEvaluatorPack {
    let path = pack_path(fixture, id, "2.0.0");
    let value = pack_value(fixture, id, project_kind, executable, checks);
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    TrustedEvaluatorPack::load(path).unwrap()
}

fn write_pack_error(
    fixture: &Fixture,
    id: &str,
    project_kind: &str,
    executable: &Path,
    checks: Vec<Value>,
) -> sintera_domain::DomainError {
    let path = pack_path(fixture, id, "2.0.0");
    let value = pack_value(fixture, id, project_kind, executable, checks);
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    TrustedEvaluatorPack::load(path).unwrap_err()
}

fn pack_value(
    fixture: &Fixture,
    id: &str,
    project_kind: &str,
    _executable: &Path,
    checks: Vec<Value>,
) -> Value {
    fs::create_dir_all(fixture.trusted_root()).unwrap();
    let source = fixture.trusted_root().join("implementation.txt");
    if !source.exists() {
        fs::write(&source, "sintera-fixed-process-evaluator-v2\n").unwrap();
    }
    let mut value = json!({
        "schema_version": "2.0",
        "id": id,
        "version": "2.0.0",
        "project_kind": project_kind,
        "source_hashes": [{"path": "implementation.txt", "sha256": hex(&Sha256::digest(fs::read(source).unwrap()))}],
        "checks": checks,
        "capabilities": ["linux", project_kind],
        "content_hash": ""
    });
    seal_pack_independently(fixture, &mut value);
    value
}

fn seal_pack_independently(_fixture: &Fixture, value: &mut Value) {
    value["content_hash"] = Value::String(String::new());
    let without_hash = {
        let mut value = value.clone();
        value.as_object_mut().unwrap().remove("content_hash");
        value
    };
    let mut hasher = Sha256::new();
    hasher.update(serde_json::to_vec(&without_hash).unwrap());
    for source in value["source_hashes"].as_array().unwrap() {
        // All independently sealed fixtures use this source unless the test explicitly substitutes it.
        let source_name = source["path"].as_str().unwrap();
        let source_path = _fixture.trusted_root().join(source_name);
        let bytes = fs::read(source_path).unwrap();
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    value["content_hash"] = Value::String(hex(&hasher.finalize()));
}

fn pack_path(fixture: &Fixture, id: &str, version: &str) -> PathBuf {
    fs::create_dir_all(fixture.trusted_root()).unwrap();
    fixture.trusted_root().join(format!("{id}-{version}.json"))
}

fn policy() -> ExecutionPolicy {
    ExecutionPolicy {
        schema_version: "1.0".into(),
        id: "real-evaluator-test-policy".into(),
        version: "1.0.0".into(),
        filesystem: FilesystemPolicy {
            read_roots: vec![".".into()],
            write_roots: vec![".".into()],
            denied_names: vec![".git".into(), ".env".into(), "credentials.json".into()],
        },
        commands: Vec::new(),
        network: NetworkPolicy {
            default: NetworkDefault::Deny,
            provider_origins: vec!["https://api.openai.com".into()],
            allow_tools: false,
            allow_evaluators: false,
        },
        approvals: ApprovalPolicy {
            required_for: Vec::new(),
            max_lifetime_seconds: 300,
        },
        limits: ResourceLimits {
            max_file_bytes: 1_048_576,
            max_tool_output_bytes: 65_536,
            max_tool_calls: 64,
            max_command_seconds: 60,
        },
        retention: RetentionPolicy {
            preserve_candidates: true,
            preserve_evidence: true,
            disposable_worktree: true,
        },
        content_hash: String::new(),
    }
    .seal()
    .unwrap()
}

fn copy_project(project: &str, destination: &Path) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../verification-packs/fixtures")
        .join(project);
    copy_directory(&source, destination);
}

fn copy_directory(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let file_type = entry.file_type().unwrap();
        assert!(!file_type.is_symlink());
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_directory(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn tool(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("test toolchain PATH");
    let executable = std::env::split_paths(&path)
        .map(|directory| directory.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("required offline test tool {name} is unavailable"));
    let canonical = executable.canonicalize().unwrap();
    if canonical.file_name().unwrap() == "rustup" {
        let output = Command::new(&canonical)
            .args(["which", name])
            .output()
            .unwrap();
        assert!(output.status.success());
        return Path::new(std::str::from_utf8(&output.stdout).unwrap().trim())
            .canonicalize()
            .unwrap();
    }
    canonical
}

fn head(repository: &Path) -> String {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(repository)
        .output()
        .unwrap();
    assert!(output.status.success());
    std::str::from_utf8(&output.stdout)
        .unwrap()
        .trim()
        .to_owned()
}

fn git(repository: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .args(arguments)
        .current_dir(repository)
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .status()
        .unwrap();
    assert!(status.success(), "git {arguments:?} failed");
}

fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 15)]));
    }
    output
}

fn assert_only_original_worktree_remains(fixture: &Fixture) {
    let root = fixture.repository.join(".sintera/worktrees");
    let entries = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(entries, [fixture.run.id.as_str()]);
}

fn assert_no_live_process_in(fixture: &Fixture, check_id: &str) {
    let worktree = fixture
        .repository
        .join(".sintera/worktrees")
        .join(format!("{}-eval-{check_id}", fixture.run.id));
    for entry in fs::read_dir("/proc").unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if !name
            .to_str()
            .is_some_and(|name| name.bytes().all(|byte| byte.is_ascii_digit()))
        {
            continue;
        }
        let Ok(cwd) = fs::read_link(entry.path().join("cwd")) else {
            continue;
        };
        if cwd.starts_with(&worktree) {
            let stat = fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
            let state = stat
                .rsplit(") ")
                .next()
                .and_then(|tail| tail.chars().next());
            assert_eq!(
                state,
                Some('Z'),
                "live evaluator descendant remains at {cwd:?}"
            );
        }
    }
}
