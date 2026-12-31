use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sintera_domain::{DomainResult, ErrorCode, RunState, TaskRole, TaskState};
use sintera_providers::{DeterministicProvider, Provider, ProviderRequest, ProviderResponse};
use sintera_runner::{LocalExecutionConfig, Redactor, execute_local};
use sintera_storage::Store;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
const CANARY: &str = "sintera-runner-credential-91c6e2f0";

struct Fixture {
    root: PathBuf,
    repository: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sintera-runner-test-{}-{}",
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

struct CanaryProvider;

impl Provider for CanaryProvider {
    fn name(&self) -> &str {
        "canary-fixture"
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
        response.messages[0].content.push_str(CANARY);
        if let Some(write) = response.writes.first_mut() {
            write.content.push_str(CANARY);
        }
        if let Some(review) = response.review.as_mut() {
            review.summary.push_str(CANARY);
        }
        Ok(response)
    }
}

struct SlowProvider;

impl Provider for SlowProvider {
    fn name(&self) -> &str {
        "slow-fixture"
    }

    fn model(&self) -> &str {
        "fixture-v1"
    }

    fn execute(
        &self,
        request: &ProviderRequest,
        worktree: &Path,
    ) -> DomainResult<ProviderResponse> {
        if request.role == TaskRole::Planner {
            std::thread::sleep(Duration::from_millis(140));
        }
        DeterministicProvider::new().execute(request, worktree)
    }
}

struct EscapeProvider;

impl Provider for EscapeProvider {
    fn name(&self) -> &str {
        "escape-fixture"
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
        if request.role == TaskRole::Worker {
            response.writes[0].path = "../escape".to_owned();
        }
        Ok(response)
    }
}

#[test]
fn deterministic_execution_persists_claims_heartbeats_candidate_and_valid_trajectories() {
    let fixture = Fixture::new();
    let outcome = execute_local(
        LocalExecutionConfig::new(&fixture.repository, "Fix the fixture")
            .with_run_id("run-success"),
        &DeterministicProvider::new(),
    )
    .unwrap();

    assert_eq!(outcome.run.state, RunState::Verifying);
    assert!(outcome.run.finished_at.is_none());
    let skill_version_id = outcome.run.skill_version_id.as_deref().unwrap();
    assert!(skill_version_id.starts_with("fixture-skill-version-"));
    assert!(
        outcome
            .run
            .evaluator_version_id
            .as_deref()
            .is_some_and(|id| id.starts_with("fixture-checks@"))
    );
    let candidate = outcome.run.candidate_revision.as_deref().unwrap();
    assert_eq!(candidate.len(), 40);
    assert_eq!(outcome.tasks.len(), 3);
    assert!(outcome.tasks.iter().all(|task| {
        task.state == TaskState::Succeeded && task.attempt == 1 && task.result_id.is_some()
    }));
    assert!(
        outcome
            .sessions
            .iter()
            .all(|session| { session.last_heartbeat.is_some() && session.process_id.is_some() })
    );
    assert!(
        outcome
            .leases
            .iter()
            .all(|lease| lease.released_at.is_some())
    );
    assert_eq!(outcome.trajectories.len(), 3);
    assert!(outcome.trajectories.iter().all(|trajectory| {
        trajectory.candidate_revision == candidate
            && trajectory.content_hash.len() == 64
            && trajectory.verify_content_hash()
    }));
    assert!(outcome.artifact_paths.iter().all(|path| path.is_file()));
    assert!(
        fs::read_to_string(outcome.worktree_path.join("FIXTURE.md"))
            .unwrap()
            .contains("Fix the fixture")
    );

    let store = Store::open(&outcome.database_path).unwrap();
    assert_eq!(
        store
            .skill_version(skill_version_id)
            .unwrap()
            .unwrap()
            .content,
        sintera_skills::FIXTURE_SKILL_CONTENT
    );
    let projected = store.snapshot(&outcome.run.id).unwrap();
    let replayed = store.replay_run(&outcome.run.id).unwrap();
    assert_eq!(projected, replayed);
    assert_eq!(projected.run.unwrap().state, RunState::Verifying);

    let mut mutated = outcome.trajectories[0].clone();
    mutated.messages[0].content.push_str("mutation");
    assert!(!mutated.verify_content_hash());
}

#[test]
fn credential_canary_is_redacted_before_git_sqlite_and_artifact_persistence() {
    let fixture = Fixture::new();
    let redactor = Redactor::new()
        .with_secret("credential-canary", CANARY)
        .unwrap();
    let outcome = execute_local(
        LocalExecutionConfig::new(&fixture.repository, "Fix the fixture")
            .with_run_id("run-redacted")
            .with_redactor(redactor),
        &CanaryProvider,
    )
    .unwrap();

    let mut persisted = fs::read(&outcome.database_path).unwrap();
    for path in outcome
        .artifact_paths
        .iter()
        .chain([&outcome.worktree_path.join("FIXTURE.md")])
    {
        persisted.extend(fs::read(path).unwrap());
    }
    assert!(!String::from_utf8_lossy(&persisted).contains(CANARY));
    assert!(!outcome.run.brief.contains(CANARY));
    assert!(
        outcome
            .trajectories
            .iter()
            .flat_map(|trajectory| &trajectory.redactions)
            .any(|redaction| redaction.rule == "credential-canary")
    );
    for trajectory in outcome.trajectories {
        assert!(trajectory.verify_content_hash());
        assert!(!serde_json::to_string(&trajectory).unwrap().contains(CANARY));
    }
}

#[test]
fn provider_path_escape_fails_the_run_and_releases_the_active_lease() {
    let fixture = Fixture::new();
    let error = execute_local(
        LocalExecutionConfig::new(&fixture.repository, "Fix the fixture").with_run_id("run-escape"),
        &EscapeProvider,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(
        !fixture
            .repository
            .join(".sintera/worktrees/escape")
            .exists()
    );

    let store = Store::open(fixture.repository.join(".sintera/sintera.db")).unwrap();
    let snapshot = store.snapshot("run-escape").unwrap();
    assert_eq!(snapshot.run.unwrap().state, RunState::Failed);
    assert_eq!(snapshot.tasks.last().unwrap().state, TaskState::Blocked);
    assert!(
        snapshot
            .leases
            .iter()
            .all(|lease| lease.released_at.is_some())
    );
}

#[test]
fn slow_provider_receives_durable_heartbeats_and_lease_renewals() {
    let baseline_fixture = Fixture::new();
    let baseline = execute_local(
        LocalExecutionConfig::new(&baseline_fixture.repository, "Fix the fixture")
            .with_run_id("run-baseline"),
        &DeterministicProvider::new(),
    )
    .unwrap();
    let baseline_store = Store::open(&baseline.database_path).unwrap();
    let baseline_events = baseline_store.event_count("run-baseline").unwrap();

    let slow_fixture = Fixture::new();
    let slow = execute_local(
        LocalExecutionConfig::new(&slow_fixture.repository, "Fix the fixture")
            .with_run_id("run-slow")
            .with_heartbeat(Duration::from_millis(20), Duration::from_secs(2)),
        &SlowProvider,
    )
    .unwrap();
    let slow_store = Store::open(&slow.database_path).unwrap();
    let slow_events = slow_store.event_count("run-slow").unwrap();
    assert!(
        slow_events > baseline_events,
        "slow={slow_events}, baseline={baseline_events}"
    );
    assert!(slow.leases.iter().all(|lease| lease.released_at.is_some()));
}

#[cfg(unix)]
#[test]
fn symlinked_artifact_root_is_denied_before_outside_creation() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let outside = fixture.root.join("outside-artifacts");
    fs::create_dir(&outside).unwrap();
    fs::create_dir(fixture.repository.join(".sintera")).unwrap();
    symlink(&outside, fixture.repository.join(".sintera/artifacts")).unwrap();
    let error = execute_local(
        LocalExecutionConfig::new(&fixture.repository, "Fix the fixture")
            .with_run_id("run-artifact-escape"),
        &DeterministicProvider::new(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(!outside.join("run-artifact-escape").exists());
}

#[test]
fn credential_bearing_repository_and_run_paths_are_rejected_before_persistence() {
    let fixture = Fixture::new();
    let repository = fixture.root.join(CANARY);
    fs::rename(&fixture.repository, &repository).unwrap();
    let redactor = Redactor::new()
        .with_secret("credential-canary", CANARY)
        .unwrap();
    let error = execute_local(
        LocalExecutionConfig::new(&repository, "Fix the fixture")
            .with_run_id("run-safe")
            .with_redactor(redactor.clone()),
        &DeterministicProvider::new(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(!repository.join(".sintera").exists());
    assert!(!error.message().contains(CANARY));

    let fixture = Fixture::new();
    let error = execute_local(
        LocalExecutionConfig::new(&fixture.repository, "Fix the fixture")
            .with_run_id(CANARY)
            .with_redactor(redactor),
        &DeterministicProvider::new(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert!(!fixture.repository.join(".sintera").exists());
}
