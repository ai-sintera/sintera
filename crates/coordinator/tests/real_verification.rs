use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_coordinator::{Coordinator, replay_real};
use sintera_domain::{
    ApprovalPolicy, DomainResult, ErrorCode, ExecutionPolicy, FilesystemPolicy, NetworkDefault,
    NetworkPolicy, OffsetDateTime, ResourceLimits, RetentionPolicy, RunState, TaskRole,
};
use sintera_evaluator::{
    CandidateRecordV2, CandidateVerificationState, CheckStatusV2, DiagnosticSanitizer,
    EvidenceUsageStatus, EvidenceUsageV2, RealEvaluationReport, RealVerificationEngine,
    RealVerificationRequest, ReviewDecision, ReviewRecordV2, TrustedEvaluator,
    TrustedEvaluatorPack,
};
use sintera_runner::{ExecutionOutcome, LocalExecutionConfig, execute_deterministic};
use sintera_storage::Store;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
const CANARY: &str = "sintera-coordinator-evaluator-canary-71bd";
const OTHER_REVISION: &str = "0123456789abcdef0123456789abcdef01234567";

struct Sanitizer;
impl DiagnosticSanitizer for Sanitizer {
    fn sanitize(&self, input: &str) -> String {
        input.replace(CANARY, "[REDACTED:coordinator-canary]")
    }
}

struct Fixture {
    root: PathBuf,
    repository: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sintera-real-finalization-{}-{sequence}-{name}",
            std::process::id()
        ));
        let repository = root.join("repository");
        fs::create_dir_all(&repository).unwrap();
        git(&repository, &["init", "--quiet"]);
        git(&repository, &["config", "user.name", "Fixture"]);
        git(
            &repository,
            &["config", "user.email", "fixture@example.invalid"],
        );
        fs::write(repository.join("README.md"), "base\n").unwrap();
        git(&repository, &["add", "README.md"]);
        git(&repository, &["commit", "--quiet", "-m", "base"]);
        Self { root, repository }
    }

    // This is an explicit deterministic scheduler-state fixture, not an evaluator selection. The real
    // checks below always execute through TrustedEvaluator in fresh candidate worktrees.
    fn execute(&self) -> ExecutionOutcome {
        execute_deterministic(
            LocalExecutionConfig::new(&self.repository, "Fix the fixture").with_run_id(format!(
                "run-real-finalization-{}",
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            )),
        )
        .unwrap()
    }

    fn pack(&self, id: &str, script: &str) -> TrustedEvaluatorPack {
        let trusted = self.root.join("trusted");
        fs::create_dir_all(&trusted).unwrap();
        let source = trusted.join("implementation.txt");
        fs::write(&source, "sintera-fixed-process-evaluator-v2\n").unwrap();
        let node = tool("node");
        let mut value = json!({
            "schema_version": "2.0",
            "id": id,
            "version": "2.0.0",
            "project_kind": "node",
            "source_hashes": [{"path": "implementation.txt", "sha256": hex(&Sha256::digest(fs::read(&source).unwrap()))}],
            "checks": [{
                "id": "node-real-check",
                "kind": "test",
                "executable": node.to_str().unwrap(),
                "executable_sha256": hex(&Sha256::digest(fs::read(node).unwrap())),
                "fixed_arguments": ["-e", script],
                "working_directory": ".",
                "environment": {"CI": "true"},
                "timeout_seconds": 20,
                "max_output_bytes": 65536,
                "network": "deny"
            }],
            "capabilities": ["linux", "node"],
            "content_hash": ""
        });
        let mut without_hash = value.clone();
        without_hash.as_object_mut().unwrap().remove("content_hash");
        let mut hasher = Sha256::new();
        hasher.update(serde_json::to_vec(&without_hash).unwrap());
        let bytes = fs::read(source).unwrap();
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
        value["content_hash"] = Value::String(hex(&hasher.finalize()));
        let path = trusted.join(format!("{id}-2.0.0.json"));
        fs::write(path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        TrustedEvaluatorPack::load(trusted.join(format!("{id}-2.0.0.json"))).unwrap()
    }

    fn request(
        &self,
        outcome: &ExecutionOutcome,
        pack: TrustedEvaluatorPack,
    ) -> RealVerificationRequest {
        let candidate = outcome.run.candidate_revision.clone().unwrap();
        let reviewer = outcome
            .sessions
            .iter()
            .find(|session| session.role == TaskRole::Reviewer)
            .unwrap();
        RealVerificationRequest {
            run: outcome.run.clone(),
            worktree_path: outcome.worktree_path.clone(),
            artifact_root: outcome.artifact_paths[0].parent().unwrap().to_path_buf(),
            packs: vec![pack],
            execution_policy: policy(),
            configuration_hash: "11".repeat(32),
            provider_profile_hash: "22".repeat(32),
            disclosure_grant_hash: "33".repeat(32),
            candidate: CandidateRecordV2 {
                candidate_revision: candidate.clone(),
                parent_revision: None,
                repair_sequence: 0,
                verification_state: CandidateVerificationState::Verifying,
                candidate_evidence_hash: None,
            },
            review: ReviewRecordV2 {
                review_id: "review-real-coordinator".into(),
                candidate_revision: candidate,
                reviewer_session_id: reviewer.id.clone(),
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

#[derive(Clone)]
struct StaticEngine(RealEvaluationReport);
impl RealVerificationEngine for StaticEngine {
    fn evaluate(&self, _request: &RealVerificationRequest) -> DomainResult<RealEvaluationReport> {
        Ok(self.0.clone())
    }
}

#[test]
fn passed_real_checks_complete_with_immutable_candidate_pinned_v2_evidence() {
    let fixture = Fixture::new("success");
    let outcome = fixture.execute();
    let pack = fixture.pack("node-real-success", "console.log('real check passed')");
    let request = fixture.request(&outcome, pack);
    let reviewer = outcome
        .tasks
        .iter()
        .find(|task| task.role == TaskRole::Reviewer)
        .unwrap();
    let mut recovery = Coordinator::open(&outcome.database_path).unwrap();
    let late = recovery
        .submit_result(
            &outcome.run.id,
            &reviewer.id,
            reviewer.claimed_by.as_deref().unwrap(),
            reviewer.attempt,
            "late-real-review",
            OffsetDateTime::now_utc(),
        )
        .unwrap();
    assert!(matches!(
        late,
        sintera_coordinator::SubmissionOutcome::LateRejected { .. }
    ));
    drop(recovery);
    let evaluator = TrustedEvaluator::new(&Sanitizer);
    let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
    let finalized = coordinator
        .finalize_real_with(&evaluator, request.clone())
        .unwrap();

    assert_eq!(finalized.run.state, RunState::Completed);
    assert_eq!(finalized.evidence.schema_version, "2.0");
    assert_eq!(finalized.evidence.terminal_state, RunState::Completed);
    assert_eq!(finalized.results.len(), 1);
    assert_eq!(finalized.results[0].status, CheckStatusV2::Passed);
    assert_eq!(
        finalized.results[0].candidate_revision,
        request.run.candidate_revision.clone().unwrap()
    );
    assert_eq!(finalized.evidence.checks.len(), 1);
    assert_eq!(
        finalized.evidence.checks[0].evaluator_result_hash,
        finalized.results[0].content_hash
    );
    assert_eq!(
        finalized.evidence.candidates[0].verification_state,
        CandidateVerificationState::Verified
    );
    assert!(finalized.evidence_path.ends_with("evidence-v2.json"));
    assert!(
        finalized
            .evidence
            .artifacts
            .iter()
            .any(|artifact| artifact.path == "evaluation-node-real-check.json")
    );
    assert_eq!(finalized.evidence.recovery_events.len(), 1);
    assert_eq!(
        finalized.evidence.recovery_events[0].event_type,
        "result.late_rejected"
    );
    let event_count = coordinator.events(&request.run.id).unwrap().len();

    let replayed = replay_real(
        &Store::open(&outcome.database_path).unwrap(),
        &request.run.id,
        &request.artifact_root,
    )
    .unwrap();
    assert_eq!(replayed, finalized.evidence);
    let repeated = coordinator
        .finalize_real_with(&evaluator, request.clone())
        .unwrap();
    assert_eq!(repeated.evidence, finalized.evidence);
    assert_eq!(
        coordinator.events(&request.run.id).unwrap().len(),
        event_count
    );
    assert_eq!(
        coordinator.snapshot(&request.run.id).unwrap(),
        coordinator.replay(&request.run.id).unwrap()
    );
}

#[test]
fn failed_real_check_blocks_completed_and_preserves_redacted_diagnostic_evidence() {
    let fixture = Fixture::new("failed");
    let outcome = fixture.execute();
    let pack = fixture.pack(
        "node-real-failure",
        &format!("console.error('useful failing assertion {CANARY}');process.exit(1)"),
    );
    let request = fixture.request(&outcome, pack);
    let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
    let finalized = coordinator
        .finalize_real_with(&TrustedEvaluator::new(&Sanitizer), request.clone())
        .unwrap();

    assert_eq!(finalized.run.state, RunState::Failed);
    assert_eq!(finalized.evidence.terminal_state, RunState::Failed);
    assert_eq!(
        finalized.evidence.candidates[0].verification_state,
        CandidateVerificationState::Failed
    );
    assert_eq!(finalized.results[0].status, CheckStatusV2::Failed);
    assert!(
        finalized.results[0]
            .diagnostics
            .contains("useful failing assertion")
    );
    assert!(
        finalized.results[0]
            .diagnostics
            .contains("[REDACTED:coordinator-canary]")
    );
    assert!(!finalized.results[0].diagnostics.contains(CANARY));
    let result_path = request
        .artifact_root
        .join("evaluation-node-real-check.json");
    let persisted = fs::read_to_string(result_path).unwrap();
    assert!(persisted.contains("useful failing assertion"));
    assert!(!persisted.contains(CANARY));
    let replayed = replay_real(
        &Store::open(&outcome.database_path).unwrap(),
        &request.run.id,
        &request.artifact_root,
    )
    .unwrap();
    assert_eq!(replayed, finalized.evidence);
}

#[test]
fn stale_candidate_or_substituted_pack_result_is_rejected_without_terminal_mutation() {
    for pack_mismatch in [false, true] {
        let fixture = Fixture::new(if pack_mismatch {
            "pack-mismatch"
        } else {
            "stale-candidate"
        });
        let outcome = fixture.execute();
        let pack = fixture.pack("node-identity-gate", "process.exit(0)");
        let request = fixture.request(&outcome, pack);
        let evaluator = TrustedEvaluator::new(&Sanitizer);
        let mut report = evaluator.evaluate(&request).unwrap();
        if pack_mismatch {
            report.results[0].pack_content_hash = "ff".repeat(32);
        } else {
            report.results[0].candidate_revision = OTHER_REVISION.into();
        }
        report.results[0] = report.results[0].clone().seal().unwrap();
        let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
        let error = coordinator
            .finalize_real_with(&StaticEngine(report), request.clone())
            .unwrap_err();
        assert_eq!(
            error.code(),
            if pack_mismatch {
                ErrorCode::ContractValidationFailed
            } else {
                ErrorCode::CandidateRevisionMismatch
            }
        );
        assert_eq!(
            coordinator
                .snapshot(&request.run.id)
                .unwrap()
                .run
                .unwrap()
                .state,
            RunState::Verifying
        );
        assert!(!request.artifact_root.join("evidence-v2.json").exists());
    }
}

#[test]
fn real_replay_detects_result_or_evidence_mutation() {
    let fixture = Fixture::new("replay-mutation");
    let outcome = fixture.execute();
    let pack = fixture.pack("node-replay", "process.exit(0)");
    let request = fixture.request(&outcome, pack);
    let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
    let finalized = coordinator
        .finalize_real_with(&TrustedEvaluator::new(&Sanitizer), request.clone())
        .unwrap();
    let result_path = request
        .artifact_root
        .join("evaluation-node-real-check.json");
    make_writable(&result_path);
    fs::write(&result_path, "{}\n").unwrap();
    let error = replay_real(
        &Store::open(&outcome.database_path).unwrap(),
        &request.run.id,
        &request.artifact_root,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::EvidenceImmutable);
    assert_eq!(finalized.run.state, RunState::Completed);
}

fn policy() -> ExecutionPolicy {
    ExecutionPolicy {
        schema_version: "1.0".into(),
        id: "real-finalization-policy".into(),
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

fn tool(name: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|directory| directory.join(name))
        .find(|path| path.is_file())
        .unwrap()
        .canonicalize()
        .unwrap()
}

fn git(repository: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .args(arguments)
        .current_dir(repository)
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .status()
        .unwrap();
    assert!(status.success());
}

fn make_writable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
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
