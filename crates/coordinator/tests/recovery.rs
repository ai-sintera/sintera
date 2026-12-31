use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sintera_coordinator::{ClaimRequest, Coordinator, RecoveryDisposition, SubmissionOutcome};
use sintera_domain::{
    AgentSession, AgentSessionState, DomainError, DomainResult, ErrorCode, Lease,
    LeaseReleaseReason, NewEvent, OffsetDateTime, Run, RunState, Task, TaskRole, TaskState,
};
use sintera_storage::{ProjectionSet, Store};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
static NEXT_DB: AtomicU64 = AtomicU64::new(1);

struct TestDatabase(PathBuf);

impl TestDatabase {
    fn new(name: &str) -> Self {
        let sequence = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!(
            "sintera-coordinator-{name}-{}-{sequence}.db",
            std::process::id()
        )))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(self.0.with_extension("db-wal"));
        let _ = std::fs::remove_file(self.0.with_extension("db-shm"));
    }
}

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).unwrap()
}

fn event(id: &str, event_type: &str, seconds: i64) -> NewEvent {
    NewEvent::new(id, "run-1", event_type, at(seconds), "fixture", BASE)
        .with_request_id(format!("request-{id}"))
}

fn append(store: &mut Store, id: &str, event_type: &str, seconds: i64, projections: ProjectionSet) {
    store
        .append_event(event(id, event_type, seconds), projections)
        .unwrap();
}

fn new_run(recovery_budget: u32) -> Run {
    Run::new(
        "run-1",
        "brief",
        "/fixture/repository",
        BASE,
        1,
        recovery_budget,
        at(0),
    )
    .unwrap()
}

fn new_task(id: &str, key: &str) -> Task {
    Task::new(id, "run-1", key, "fixture task", vec![], TaskRole::Worker).unwrap()
}

fn admit_run(store: &mut Store, recovery_budget: u32, second_ready_task: bool) -> Run {
    let concurrency_limit = if second_ready_task { 2 } else { 1 };
    admit_run_with_limit(store, recovery_budget, second_ready_task, concurrency_limit)
}

fn admit_run_with_limit(
    store: &mut Store,
    recovery_budget: u32,
    second_ready_task: bool,
    concurrency_limit: u32,
) -> Run {
    let mut run = new_run(recovery_budget);
    run.concurrency_limit = concurrency_limit;
    run.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut root = new_task("task-1", "root");
    root.transition_to(TaskState::Ready).unwrap();
    let mut projections = ProjectionSet::default()
        .with_run(run.clone())
        .with_task(root);
    if second_ready_task {
        let mut second = new_task("task-2", "second");
        second.transition_to(TaskState::Ready).unwrap();
        projections = projections.with_task(second);
    }
    append(store, "admit", "run.admitted", 1, projections);
    run.transition_to(RunState::Planning, at(2)).unwrap();
    append(
        store,
        "planning",
        "run.planning",
        2,
        ProjectionSet::default().with_run(run.clone()),
    );
    run.transition_to(RunState::Running, at(3)).unwrap();
    append(
        store,
        "running",
        "run.running",
        3,
        ProjectionSet::default().with_run(run.clone()),
    );
    run
}

fn claim_request(task_id: &str, generation: u64, seconds: i64, expires_at: i64) -> ClaimRequest {
    ClaimRequest {
        run_id: "run-1".to_owned(),
        task_id: task_id.to_owned(),
        lease_id: format!("lease-{generation}"),
        session_id: format!("session-{generation}"),
        provider: "fixture".to_owned(),
        model: "fixture-v1".to_owned(),
        harness: "structured".to_owned(),
        process_id: None,
        claimed_at: at(seconds),
        lease_expires_at: at(expires_at),
    }
}

fn seed_claimed(
    store: &mut Store,
    recovery_budget: u32,
    initial_state: AgentSessionState,
    heartbeat: bool,
    process_id: Option<String>,
) {
    admit_run(store, recovery_budget, false);
    let mut task = new_task("task-1", "root");
    task.transition_to(TaskState::Ready).unwrap();
    task.claim("lease-1", "session-1").unwrap();
    let mut session = AgentSession::new(
        "session-1",
        "task-1",
        1,
        TaskRole::Worker,
        "fixture",
        "fixture-v1",
        "structured",
        at(4),
    )
    .unwrap();
    session.process_id = process_id;
    let mut lease = Lease::new("lease-1", "task-1", "session-1", 1, at(10)).unwrap();
    append(
        store,
        "claim",
        "task.leased",
        4,
        ProjectionSet::default()
            .with_task(task.clone())
            .with_session(session.clone())
            .with_lease(lease.clone()),
    );
    if initial_state != AgentSessionState::Starting {
        task.transition_to(TaskState::Running).unwrap();
        session
            .transition_to(AgentSessionState::Active, at(5))
            .unwrap();
        append(
            store,
            "active",
            "session.active",
            5,
            ProjectionSet::default()
                .with_task(task)
                .with_session(session.clone()),
        );
    }
    if heartbeat {
        session.heartbeat(1, at(6)).unwrap();
        lease.renew(&session, 1, at(6), at(10)).unwrap();
        append(
            store,
            "heartbeat",
            "session.heartbeat",
            6,
            ProjectionSet::default()
                .with_session(session)
                .with_lease(lease),
        );
    }
}

fn assert_no_active_lease(snapshot: &sintera_storage::RunSnapshot) {
    assert!(
        snapshot
            .leases
            .iter()
            .all(|lease| lease.released_at.is_some()),
        "a recovered or cancelled fixture retained an active lease"
    );
}

#[test]
fn killed_workers_restart_recover_and_reject_late_results_before_and_after_heartbeat() {
    for heartbeat in [false, true] {
        let database = TestDatabase::new(if heartbeat {
            "restart-heartbeat"
        } else {
            "restart-no-heartbeat"
        });
        let mut child = Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .expect("fixture worker process");
        let worker_pid = child.id().to_string();
        let mut store = Store::open(database.path()).unwrap();
        seed_claimed(
            &mut store,
            1,
            AgentSessionState::Active,
            heartbeat,
            Some(worker_pid),
        );
        drop(store);

        child.kill().unwrap();
        child.wait().unwrap();
        let mut coordinator = Coordinator::open(database.path()).unwrap();
        let report = coordinator.recover("run-1", at(11), |_| Ok(())).unwrap();
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].disposition, RecoveryDisposition::Requeued);
        let recovered = coordinator.snapshot("run-1").unwrap();
        assert_eq!(recovered.tasks[0].state, TaskState::Ready);
        assert_eq!(recovered.tasks[0].attempt, 1);
        assert_eq!(recovered.sessions[0].state, AgentSessionState::Retired);
        assert_eq!(
            recovered.leases[0].release_reason,
            Some(LeaseReleaseReason::Stale)
        );
        assert_no_active_lease(&recovered);

        let before_late = recovered.clone();
        let late = coordinator
            .submit_result("run-1", "task-1", "session-1", 1, "late-result", at(12))
            .unwrap();
        assert!(matches!(late, SubmissionOutcome::LateRejected { .. }));
        assert_eq!(coordinator.snapshot("run-1").unwrap(), before_late);
        assert!(coordinator.events("run-1").unwrap().iter().any(|event| {
            event.event_type == "result.late_rejected" && event.data["result_id"] == "late-result"
        }));
        let error = coordinator
            .heartbeat("run-1", "task-1", "session-1", 1, at(12), at(20))
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::LeaseLost);

        let claimed = coordinator
            .claim_task(claim_request("task-1", 2, 12, 30))
            .unwrap();
        assert_eq!(claimed.task.attempt, 2);
        coordinator
            .activate_task("run-1", "task-1", "session-2", 2, at(13))
            .unwrap();
        let accepted = coordinator
            .submit_result("run-1", "task-1", "session-2", 2, "current-result", at(14))
            .unwrap();
        assert_eq!(accepted, SubmissionOutcome::Accepted);
        let completed = coordinator.snapshot("run-1").unwrap();
        assert_eq!(completed.tasks[0].state, TaskState::Succeeded);
        assert_eq!(completed.tasks[0].attempt, 2);
        assert_eq!(
            completed.tasks[0].result_id.as_deref(),
            Some("current-result")
        );
        assert_no_active_lease(&completed);
        assert_eq!(completed, coordinator.replay("run-1").unwrap());
        let event_count = coordinator.events("run-1").unwrap().len();
        assert!(
            coordinator
                .recover("run-1", at(20), |_| Ok(()))
                .unwrap()
                .is_empty()
        );
        assert_eq!(coordinator.events("run-1").unwrap().len(), event_count);
    }
}

#[test]
fn starting_lease_expiry_and_budget_exhaustion_are_durable_and_bounded() {
    let database = TestDatabase::new("starting-exhausted");
    let mut store = Store::open(database.path()).unwrap();
    seed_claimed(&mut store, 0, AgentSessionState::Starting, false, None);
    drop(store);

    let mut coordinator = Coordinator::open(database.path()).unwrap();
    let report = coordinator.recover("run-1", at(10), |_| Ok(())).unwrap();
    assert_eq!(report[0].disposition, RecoveryDisposition::Exhausted);
    let snapshot = coordinator.snapshot("run-1").unwrap();
    assert_eq!(snapshot.run.as_ref().unwrap().state, RunState::Failed);
    assert_eq!(snapshot.tasks[0].state, TaskState::Failed);
    assert_eq!(snapshot.tasks[0].attempt, 1);
    assert_eq!(snapshot.sessions[0].state, AgentSessionState::Retired);
    assert_no_active_lease(&snapshot);
    assert_eq!(snapshot, coordinator.replay("run-1").unwrap());
    let count = coordinator.events("run-1").unwrap().len();
    assert!(
        coordinator
            .recover("run-1", at(20), |_| Ok(()))
            .unwrap()
            .is_empty()
    );
    assert_eq!(coordinator.events("run-1").unwrap().len(), count);
    assert!(
        coordinator
            .claim_task(claim_request("task-1", 2, 21, 30))
            .is_err()
    );
}

#[test]
fn pause_blocks_new_claims_and_resume_reconciles_retry_wait() {
    let database = TestDatabase::new("pause-resume");
    let coordinator = Coordinator::open(database.path()).unwrap();
    // Seed through the public store, then reopen through the coordinator boundary.
    drop(coordinator);
    let mut store = Store::open(database.path()).unwrap();
    admit_run(&mut store, 1, true);
    drop(store);
    let mut coordinator = Coordinator::open(database.path()).unwrap();

    let paused = coordinator.pause("run-1", at(4)).unwrap();
    assert_eq!(paused.run.as_ref().unwrap().state, RunState::Paused);
    let error = coordinator
        .claim_task(claim_request("task-2", 1, 5, 30))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidTransition);
    let resumed = coordinator.resume("run-1", at(6)).unwrap();
    assert_eq!(resumed.run.as_ref().unwrap().state, RunState::Running);
    coordinator
        .claim_task(claim_request("task-1", 1, 7, 10))
        .unwrap();
    coordinator
        .activate_task("run-1", "task-1", "session-1", 1, at(8))
        .unwrap();
    coordinator.pause("run-1", at(9)).unwrap();
    let recovered = coordinator.recover("run-1", at(11), |_| Ok(())).unwrap();
    assert_eq!(
        recovered[0].disposition,
        RecoveryDisposition::WaitingForResume
    );
    assert_eq!(
        coordinator
            .snapshot("run-1")
            .unwrap()
            .tasks
            .iter()
            .find(|task| task.id == "task-1")
            .unwrap()
            .state,
        TaskState::RetryWait
    );
    let resumed = coordinator.resume("run-1", at(12)).unwrap();
    assert_eq!(
        resumed
            .tasks
            .iter()
            .find(|task| task.id == "task-1")
            .unwrap()
            .state,
        TaskState::Ready
    );
    assert_eq!(resumed, coordinator.replay("run-1").unwrap());
}

#[test]
fn cancellation_terminates_the_child_and_releases_every_lease() {
    let database = TestDatabase::new("cancel-child");
    let mut child = Command::new("/bin/sleep")
        .arg("30")
        .spawn()
        .expect("fixture worker process");
    let worker_pid = child.id().to_string();
    let mut store = Store::open(database.path()).unwrap();
    seed_claimed(
        &mut store,
        1,
        AgentSessionState::Active,
        true,
        Some(worker_pid.clone()),
    );
    drop(store);
    let mut coordinator = Coordinator::open(database.path()).unwrap();

    let cancelled = coordinator
        .cancel(
            "run-1",
            at(7),
            |session: &AgentSession| -> DomainResult<()> {
                assert_eq!(session.process_id.as_deref(), Some(worker_pid.as_str()));
                child.kill().map_err(|_| {
                    DomainError::new(ErrorCode::ExecutionFailed, "fixture child kill failed")
                })?;
                child.wait().map_err(|_| {
                    DomainError::new(ErrorCode::ExecutionFailed, "fixture child wait failed")
                })?;
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(cancelled.run.as_ref().unwrap().state, RunState::Cancelled);
    assert!(
        cancelled
            .tasks
            .iter()
            .all(|task| task.state == TaskState::Cancelled)
    );
    assert_eq!(cancelled.sessions[0].state, AgentSessionState::Retired);
    assert_no_active_lease(&cancelled);
    assert_eq!(cancelled, coordinator.replay("run-1").unwrap());
    let late = coordinator
        .submit_result("run-1", "task-1", "session-1", 1, "cancelled-late", at(8))
        .unwrap();
    assert!(matches!(late, SubmissionOutcome::LateRejected { .. }));
}

#[test]
fn recovery_exhaustion_terminates_siblings_before_failed_terminal_state() {
    let database = TestDatabase::new("exhaustion-sibling");
    let mut store = Store::open(database.path()).unwrap();
    admit_run(&mut store, 0, true);
    drop(store);
    let mut sibling = Command::new("/bin/sleep")
        .arg("30")
        .spawn()
        .expect("live sibling worker");
    let sibling_pid = sibling.id().to_string();
    let mut coordinator = Coordinator::open(database.path()).unwrap();
    coordinator
        .claim_task(claim_request("task-1", 1, 4, 10))
        .unwrap();
    coordinator
        .activate_task("run-1", "task-1", "session-1", 1, at(5))
        .unwrap();
    let mut peer_claim = claim_request("task-2", 1, 4, 10);
    peer_claim.lease_id = "lease-peer".to_owned();
    peer_claim.session_id = "session-peer".to_owned();
    peer_claim.process_id = Some(sibling_pid.clone());
    coordinator.claim_task(peer_claim).unwrap();
    coordinator
        .activate_task("run-1", "task-2", "session-peer", 1, at(5))
        .unwrap();

    let report = coordinator
        .recover(
            "run-1",
            at(11),
            |session: &AgentSession| -> DomainResult<()> {
                assert_eq!(session.id, "session-peer");
                assert_eq!(session.process_id.as_deref(), Some(sibling_pid.as_str()));
                sibling.kill().map_err(|_| {
                    DomainError::new(ErrorCode::ExecutionFailed, "sibling kill failed")
                })?;
                sibling.wait().map_err(|_| {
                    DomainError::new(ErrorCode::ExecutionFailed, "sibling wait failed")
                })?;
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(report[0].disposition, RecoveryDisposition::Exhausted);
    let snapshot = coordinator.snapshot("run-1").unwrap();
    assert_eq!(snapshot.run.as_ref().unwrap().state, RunState::Failed);
    assert_eq!(
        snapshot
            .tasks
            .iter()
            .find(|task| task.id == "task-1")
            .unwrap()
            .state,
        TaskState::Failed
    );
    assert_eq!(
        snapshot
            .tasks
            .iter()
            .find(|task| task.id == "task-2")
            .unwrap()
            .state,
        TaskState::Cancelled
    );
    assert_no_active_lease(&snapshot);
    assert!(
        snapshot
            .sessions
            .iter()
            .all(|session| session.state == AgentSessionState::Retired)
    );
    assert_eq!(snapshot, coordinator.replay("run-1").unwrap());
    let event_count = coordinator.events("run-1").unwrap().len();
    assert!(
        coordinator
            .recover("run-1", at(20), |_| Ok(()))
            .unwrap()
            .is_empty()
    );
    assert_eq!(coordinator.events("run-1").unwrap().len(), event_count);
}

#[test]
fn concurrency_limit_rejects_over_capacity_and_restores_capacity_after_completion() {
    let database = TestDatabase::new("concurrency-completion");
    let mut store = Store::open(database.path()).unwrap();
    admit_run_with_limit(&mut store, 1, true, 1);
    drop(store);
    let mut coordinator = Coordinator::open(database.path()).unwrap();

    let first_request = claim_request("task-1", 1, 4, 30);
    coordinator.claim_task(first_request.clone()).unwrap();
    let repeated = coordinator.claim_task(first_request).unwrap();
    assert_eq!(repeated.task.id, "task-1");
    assert_eq!(repeated.lease.id, "lease-1");

    let mut peer_request = claim_request("task-2", 1, 4, 30);
    peer_request.lease_id = "lease-peer".to_owned();
    peer_request.session_id = "session-peer".to_owned();
    let before_denial = coordinator.snapshot("run-1").unwrap();
    let event_count = coordinator.events("run-1").unwrap().len();
    let error = coordinator.claim_task(peer_request.clone()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    assert_eq!(coordinator.snapshot("run-1").unwrap(), before_denial);
    assert_eq!(coordinator.events("run-1").unwrap().len(), event_count);

    coordinator
        .activate_task("run-1", "task-1", "session-1", 1, at(5))
        .unwrap();
    let error = coordinator.claim_task(peer_request.clone()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    coordinator
        .submit_result("run-1", "task-1", "session-1", 1, "result-1", at(6))
        .unwrap();
    coordinator.claim_task(peer_request).unwrap();
    assert_eq!(
        coordinator.snapshot("run-1").unwrap(),
        coordinator.replay("run-1").unwrap()
    );
}

#[test]
fn concurrency_limit_recovers_capacity_and_allows_the_configured_parallelism() {
    let database = TestDatabase::new("concurrency-recovery");
    let mut store = Store::open(database.path()).unwrap();
    admit_run_with_limit(&mut store, 1, true, 1);
    drop(store);
    let mut coordinator = Coordinator::open(database.path()).unwrap();
    coordinator
        .claim_task(claim_request("task-1", 1, 4, 10))
        .unwrap();
    let recovered = coordinator.recover("run-1", at(11), |_| Ok(())).unwrap();
    assert_eq!(recovered[0].disposition, RecoveryDisposition::Requeued);

    let mut peer_request = claim_request("task-2", 1, 12, 30);
    peer_request.lease_id = "lease-peer".to_owned();
    peer_request.session_id = "session-peer".to_owned();
    coordinator.claim_task(peer_request.clone()).unwrap();
    let error = coordinator
        .claim_task(claim_request("task-1", 2, 12, 30))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::PolicyDenied);
    coordinator
        .activate_task("run-1", "task-2", "session-peer", 1, at(13))
        .unwrap();
    coordinator
        .submit_result("run-1", "task-2", "session-peer", 1, "result-peer", at(14))
        .unwrap();
    coordinator
        .claim_task(claim_request("task-1", 2, 15, 40))
        .unwrap();
    assert_eq!(
        coordinator.snapshot("run-1").unwrap(),
        coordinator.replay("run-1").unwrap()
    );

    let database = TestDatabase::new("concurrency-two-active");
    let mut store = Store::open(database.path()).unwrap();
    admit_run_with_limit(&mut store, 0, true, 2);
    drop(store);
    let mut coordinator = Coordinator::open(database.path()).unwrap();
    coordinator
        .claim_task(claim_request("task-1", 1, 4, 30))
        .unwrap();
    let mut peer_request = claim_request("task-2", 1, 4, 30);
    peer_request.lease_id = "lease-peer".to_owned();
    peer_request.session_id = "session-peer".to_owned();
    coordinator.claim_task(peer_request).unwrap();
    coordinator
        .activate_task("run-1", "task-1", "session-1", 1, at(5))
        .unwrap();
    coordinator
        .activate_task("run-1", "task-2", "session-peer", 1, at(5))
        .unwrap();
    let snapshot = coordinator.snapshot("run-1").unwrap();
    assert_eq!(
        snapshot
            .tasks
            .iter()
            .filter(|task| task.state == TaskState::Running)
            .count(),
        2
    );
    assert_eq!(snapshot, coordinator.replay("run-1").unwrap());
}
