use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use sintera_coordinator::Coordinator;
use sintera_domain::{DomainResult, ErrorCode, OffsetDateTime, RunState, TaskRole};
use sintera_evaluator::{
    EvaluationReport, IndependentEvaluator, VerificationEngine, VerificationRequest,
    prepare_evidence, replay,
};
use sintera_providers::{
    DeterministicProvider, Provider, ProviderRequest, ProviderResponse,
    ReviewDecision as ProviderReviewDecision,
};
use sintera_runner::{
    ExecutionOutcome, LocalExecutionConfig, execute_deterministic, execute_local,
};
use sintera_storage::Store;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
const OTHER_REVISION: &str = "0123456789abcdef0123456789abcdef01234567";

struct Fixture {
    root: PathBuf,
    repository: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sintera-verification-test-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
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

    fn execute(&self) -> ExecutionOutcome {
        execute_deterministic(
            LocalExecutionConfig::new(&self.repository, "Fix the fixture").with_run_id(format!(
                "run-{}",
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            )),
        )
        .unwrap()
    }

    fn execute_rejected(&self) -> ExecutionOutcome {
        execute_local(
            LocalExecutionConfig::new(&self.repository, "Fix the fixture").with_run_id(format!(
                "run-{}",
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            )),
            &RejectingProvider,
        )
        .unwrap()
    }
}

struct RejectingProvider;

impl Provider for RejectingProvider {
    fn name(&self) -> &str {
        "rejecting-fixture"
    }

    fn model(&self) -> &str {
        "fixture-v1"
    }

    fn execute(
        &self,
        request: &ProviderRequest,
        worktree: &Path,
    ) -> DomainResult<ProviderResponse> {
        let mut response = DeterministicProvider::new().execute(request, worktree)?;
        if let Some(review) = response.review.as_mut() {
            review.decision = ProviderReviewDecision::ChangesRequested;
            review.summary = "Independent fixture reviewer requested changes.".to_owned();
        }
        Ok(response)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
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

fn request(outcome: &ExecutionOutcome) -> VerificationRequest {
    VerificationRequest {
        run: outcome.run.clone(),
        tasks: outcome.tasks.clone(),
        sessions: outcome.sessions.clone(),
        artifact_root: outcome.artifact_paths[0].parent().unwrap().to_path_buf(),
        worktree_path: outcome.worktree_path.clone(),
        evaluated_at: OffsetDateTime::now_utc(),
    }
}

#[derive(Clone)]
struct StaticEngine(EvaluationReport);

impl VerificationEngine for StaticEngine {
    fn evaluate(
        &self,
        _store: &Store,
        _request: &VerificationRequest,
    ) -> DomainResult<EvaluationReport> {
        Ok(self.0.clone())
    }
}

fn evaluated(
    fixture: &Fixture,
    outcome: &ExecutionOutcome,
) -> (VerificationRequest, EvaluationReport) {
    let request = request(outcome);
    let store = Store::open(&outcome.database_path).unwrap();
    let report = IndependentEvaluator.evaluate(&store, &request).unwrap();
    drop(store);
    let _ = fixture;
    (request, report)
}

#[test]
fn prepared_evidence_recovers_once_and_full_replay_detects_bundle_mutation() {
    let fixture = Fixture::new();
    let outcome = fixture.execute();
    let reviewer = outcome
        .tasks
        .iter()
        .find(|task| task.role == TaskRole::Reviewer)
        .unwrap();
    let mut recovery_coordinator = Coordinator::open(&outcome.database_path).unwrap();
    let late = recovery_coordinator
        .submit_result(
            &outcome.run.id,
            &reviewer.id,
            reviewer.claimed_by.as_deref().unwrap(),
            reviewer.attempt,
            "late-review-result",
            OffsetDateTime::now_utc(),
        )
        .unwrap();
    assert!(matches!(
        late,
        sintera_coordinator::SubmissionOutcome::LateRejected { .. }
    ));
    drop(recovery_coordinator);
    let (request, report) = evaluated(&fixture, &outcome);
    let prepared = prepare_evidence(&report, &request, RunState::Completed).unwrap();
    assert!(
        replay(
            &Store::open(&outcome.database_path).unwrap(),
            &request.run.id,
            &request.artifact_root,
        )
        .is_err()
    );

    let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
    let finalized = coordinator
        .finalize_with(&StaticEngine(report.clone()), request.clone())
        .unwrap();
    assert_eq!(finalized.run.state, RunState::Completed);
    assert!(finalized.run.finished_at.is_some());
    assert_eq!(finalized.evidence, prepared);
    assert_eq!(finalized.evidence.terminal_state, RunState::Completed);
    assert_eq!(finalized.evidence.artifacts.len(), 4);
    assert_eq!(finalized.evidence.recovery_events.len(), 1);
    assert_eq!(
        finalized.evidence.recovery_events[0].event_type,
        "result.late_rejected"
    );
    let event_count = coordinator.events(&request.run.id).unwrap().len();

    let repeated = coordinator
        .finalize_with(&StaticEngine(report.clone()), request.clone())
        .unwrap();
    assert_eq!(repeated.evidence, prepared);
    assert_eq!(
        coordinator.events(&request.run.id).unwrap().len(),
        event_count
    );
    let store = Store::open(&outcome.database_path).unwrap();
    let replayed = replay(&store, &request.run.id, &request.artifact_root).unwrap();
    assert_eq!(replayed, prepared);

    let original = fs::read(&finalized.evidence_path).unwrap();
    let mut conflicting = report.clone();
    conflicting.checks[0].status = sintera_evaluator::CheckStatus::Failed;
    let error = prepare_evidence(&conflicting, &request, RunState::Failed).unwrap_err();
    assert_eq!(error.code(), ErrorCode::EvidenceImmutable);
    assert_eq!(fs::read(&finalized.evidence_path).unwrap(), original);
    let changed = String::from_utf8(original).unwrap().replace(
        "\"terminal_state\": \"completed\"",
        "\"terminal_state\": \"failed\"",
    );
    #[cfg(unix)]
    fs::set_permissions(&finalized.evidence_path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&finalized.evidence_path, changed).unwrap();
    let error = replay(&store, &request.run.id, &request.artifact_root).unwrap_err();
    assert_eq!(error.code(), ErrorCode::EvidenceImmutable);
}

#[test]
fn failed_checks_and_rejected_review_persist_failure_and_block_completion() {
    for reject_review in [false, true] {
        let fixture = Fixture::new();
        let outcome = if reject_review {
            fixture.execute_rejected()
        } else {
            fixture.execute()
        };
        let (request, mut report) = evaluated(&fixture, &outcome);
        if !reject_review {
            report.checks[0].status = sintera_evaluator::CheckStatus::Failed;
        }
        let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
        let finalized = coordinator
            .finalize_with(&StaticEngine(report), request.clone())
            .unwrap();
        assert_eq!(finalized.run.state, RunState::Failed);
        assert_eq!(finalized.evidence.terminal_state, RunState::Failed);
        assert!(finalized.run.finished_at.is_some());
        let store = Store::open(&outcome.database_path).unwrap();
        let replayed = replay(&store, &request.run.id, &request.artifact_root).unwrap();
        assert_eq!(replayed.terminal_state, RunState::Failed);
        assert_eq!(
            coordinator.snapshot(&request.run.id).unwrap(),
            coordinator.replay(&request.run.id).unwrap()
        );
    }
}

#[test]
fn mismatched_check_or_review_candidate_is_rejected_without_terminal_mutation() {
    for mismatch_review in [false, true] {
        let fixture = Fixture::new();
        let outcome = fixture.execute();
        let (request, mut report) = evaluated(&fixture, &outcome);
        if mismatch_review {
            report.review.candidate_revision = OTHER_REVISION.to_owned();
        } else {
            report.checks[0].candidate_revision = OTHER_REVISION.to_owned();
        }
        let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
        let error = coordinator
            .finalize_with(&StaticEngine(report), request.clone())
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::CandidateRevisionMismatch);
        assert_eq!(request.run.state, RunState::Verifying);
        assert_eq!(
            coordinator
                .snapshot(&request.run.id)
                .unwrap()
                .run
                .unwrap()
                .state,
            RunState::Verifying
        );
        assert!(!request.artifact_root.join("evidence.json").exists());
    }
}

#[test]
fn referenced_artifact_mutation_invalidates_replay() {
    let fixture = Fixture::new();
    let outcome = fixture.execute();
    let request = request(&outcome);
    let mut coordinator = Coordinator::open(&outcome.database_path).unwrap();
    let finalized = coordinator.finalize(request.clone()).unwrap();
    assert_eq!(finalized.run.state, RunState::Completed);
    fs::write(request.artifact_root.join("patch.diff"), "tampered\n").unwrap();
    let store = Store::open(&outcome.database_path).unwrap();
    let error = replay(&store, &request.run.id, &request.artifact_root).unwrap_err();
    assert_eq!(error.code(), ErrorCode::EvidenceImmutable);
}
