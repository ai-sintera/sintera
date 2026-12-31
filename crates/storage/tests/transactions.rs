use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Barrier,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use rusqlite::Connection;
use sintera_domain::{
    AgentSession, AgentSessionState, ErrorCode, Event, Lease, LeaseReleaseReason, NewEvent,
    OffsetDateTime, Run, RunState, Task, TaskRole, TaskState,
};
use sintera_storage::{ProjectionSet, StorageError, Store};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const CANDIDATE: &str = "abcdef0123456789abcdef0123456789abcdef01";
static NEXT_DB: AtomicU64 = AtomicU64::new(1);

struct TestDatabase(PathBuf);

impl TestDatabase {
    fn new(name: &str) -> Self {
        let sequence = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!(
            "sintera-{name}-{}-{sequence}.db",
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

fn run() -> Run {
    Run::new("run-1", "brief", "/fixture/repository", BASE, 1, 2, at(0)).unwrap()
}

fn task(id: &str, key: &str) -> Task {
    Task::new(id, "run-1", key, "description", vec![], TaskRole::Worker).unwrap()
}

fn event(id: &str, request_id: Option<&str>) -> NewEvent {
    let event = NewEvent::new(
        "event-ignored",
        "run-1",
        "run.admitted",
        at(1),
        "test",
        BASE,
    );
    let mut event = NewEvent {
        event_id: id.to_owned(),
        ..event
    };
    event.request_id = request_id.map(str::to_owned);
    event
}

fn admit_event(store: &mut Store) -> Event {
    let mut projected = run();
    projected.transition_to(RunState::Admitted, at(1)).unwrap();
    store
        .append_event(
            event("event-admit", Some("request-admit")),
            ProjectionSet::default().with_run(projected),
        )
        .unwrap()
}

fn admit_ready_task(store: &mut Store, recovery_budget: u32) -> (Run, Task) {
    let mut projected_run = run();
    projected_run.recovery_budget = recovery_budget;
    projected_run
        .transition_to(RunState::Admitted, at(1))
        .unwrap();
    let mut projected_task = task("task-1", "root");
    projected_task.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-admit-ready",
                "run-1",
                "run.admitted",
                at(1),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_run(projected_run.clone())
                .with_task(projected_task.clone()),
        )
        .unwrap();
    projected_run
        .transition_to(RunState::Planning, at(2))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-planning-ready",
                "run-1",
                "run.planning",
                at(2),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_run(projected_run.clone()),
        )
        .unwrap();
    projected_run
        .transition_to(RunState::Running, at(3))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-running-ready",
                "run-1",
                "run.running",
                at(3),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_run(projected_run.clone()),
        )
        .unwrap();
    (projected_run, projected_task)
}

fn claim_ready_task(
    store: &mut Store,
    projected_run: &Run,
    projected_task: &mut Task,
    claimed_at: i64,
    expires_at: i64,
) -> (AgentSession, Lease) {
    projected_task.claim("lease-1", "session-1").unwrap();
    let session = AgentSession::new(
        "session-1",
        "task-1",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(claimed_at),
    )
    .unwrap();
    let lease = Lease::new("lease-1", "task-1", "session-1", 1, at(expires_at)).unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-claim-ready",
                "run-1",
                "task.leased",
                at(claimed_at),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_run(projected_run.clone())
                .with_task(projected_task.clone())
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
        .unwrap();
    (session, lease)
}

fn activate_claimed_task(
    store: &mut Store,
    projected_task: &mut Task,
    session: &mut AgentSession,
    seconds: i64,
) {
    projected_task.transition_to(TaskState::Running).unwrap();
    session
        .transition_to(AgentSessionState::Active, at(seconds))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-helper-active",
                "run-1",
                "session.active",
                at(seconds),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(projected_task.clone())
                .with_session(session.clone()),
        )
        .unwrap();
}

fn complete_claimed_task(
    store: &mut Store,
    projected_run: &Run,
    projected_task: &mut Task,
    session: &mut AgentSession,
    lease: &mut Lease,
    seconds: i64,
) {
    projected_task.complete("result-current").unwrap();
    session
        .transition_to(AgentSessionState::Completed, at(seconds))
        .unwrap();
    lease
        .release(LeaseReleaseReason::Completed, at(seconds))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-helper-success",
                "run-1",
                "task.succeeded",
                at(seconds),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_run(projected_run.clone())
                .with_task(projected_task.clone())
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
        .unwrap();
}

#[test]
fn migration_is_versioned_and_file_storage_uses_wal() {
    let database = TestDatabase::new("migration");
    let store = Store::open(database.path()).unwrap();
    assert_eq!(store.migration_version().unwrap(), 2);
    assert_eq!(store.journal_mode().unwrap().to_lowercase(), "wal");
}

#[test]
fn newer_unknown_migration_versions_fail_closed() {
    let database = TestDatabase::new("unknown-version");
    let connection = Connection::open(database.path()).unwrap();
    connection
        .execute_batch("PRAGMA user_version = 99;")
        .unwrap();
    drop(connection);

    let error = Store::open(database.path()).unwrap_err();
    assert_eq!(
        error.domain_code(),
        Some(ErrorCode::SchemaVersionUnsupported)
    );
    let connection = Connection::open(database.path()).unwrap();
    let journal_mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(journal_mode.to_lowercase(), "delete");
}

#[test]
fn committed_events_and_projections_survive_restart_and_match_replay() {
    let database = TestDatabase::new("restart");
    let mut store = Store::open(database.path()).unwrap();
    let mut admitted = run();
    admitted.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut ready = task("task-1", "root");
    ready.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            event("event-1", Some("request-1")),
            ProjectionSet::default()
                .with_run(admitted)
                .with_task(ready.clone()),
        )
        .unwrap();

    let mut planning = run();
    planning.transition_to(RunState::Admitted, at(1)).unwrap();
    planning.transition_to(RunState::Planning, at(2)).unwrap();
    store
        .append_event(
            event("event-planning", Some("request-planning")),
            ProjectionSet::default().with_run(planning),
        )
        .unwrap();

    let mut running = run();
    running.transition_to(RunState::Admitted, at(1)).unwrap();
    running.transition_to(RunState::Planning, at(2)).unwrap();
    running.transition_to(RunState::Running, at(3)).unwrap();
    let mut claimed = ready;
    claimed.claim("lease-1", "session-1").unwrap();
    let session = AgentSession::new(
        "session-1",
        "task-1",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(3),
    )
    .unwrap();
    let lease = Lease::new("lease-1", "task-1", "session-1", 1, at(30)).unwrap();
    store
        .append_event(
            event("event-2", Some("request-2")),
            ProjectionSet::default()
                .with_run(running)
                .with_task(claimed)
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap();
    assert_eq!(store.event_count("run-1").unwrap(), 3);
    drop(store);

    let reopened = Store::open(database.path()).unwrap();
    let projected = reopened.snapshot("run-1").unwrap();
    let replayed = reopened.replay_run("run-1").unwrap();
    assert_eq!(projected, replayed);
    let projected_run = projected.run.unwrap();
    assert_eq!(projected_run.state, RunState::Running);
    assert_eq!(projected.tasks.len(), 1);
    assert_eq!(projected.tasks[0].state, TaskState::Leased);
    assert_eq!(projected.tasks[0].attempt, 1);
    assert_eq!(projected.sessions.len(), 1);
    assert_eq!(projected.leases.len(), 1);
}

#[test]
fn repeated_event_and_request_ids_return_the_original_without_mutation() {
    let mut store = Store::in_memory().unwrap();
    let original = admit_event(&mut store);

    let mut failed = run();
    failed.transition_to(RunState::Failed, at(2)).unwrap();
    let repeated = store
        .append_event(
            event("event-admit", Some("different-request")),
            ProjectionSet::default().with_run(failed.clone()),
        )
        .unwrap();
    assert_eq!(repeated, original);
    assert_eq!(store.event_count("run-1").unwrap(), 1);
    assert_eq!(
        store.snapshot("run-1").unwrap().run.unwrap().state,
        RunState::Admitted
    );

    let repeated_request = store
        .append_event(
            event("event-new", Some("request-admit")),
            ProjectionSet::default().with_run(failed),
        )
        .unwrap();
    assert_eq!(repeated_request, original);
    assert_eq!(store.event_count("run-1").unwrap(), 1);
    assert_eq!(
        store.snapshot("run-1").unwrap().run.unwrap().state,
        RunState::Admitted
    );
}

#[test]
fn projection_failure_rolls_back_the_event_and_every_projection() {
    let database = TestDatabase::new("rollback");
    let mut store = Store::open(database.path()).unwrap();
    admit_event(&mut store);

    let error = store
        .append_event(
            event("event-duplicate", Some("request-duplicate")),
            ProjectionSet::default()
                .with_task(task("task-1", "duplicate"))
                .with_task(task("task-2", "duplicate")),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::DuplicateTaskKey));
    assert_eq!(store.event_count("run-1").unwrap(), 1);
    assert!(store.snapshot("run-1").unwrap().tasks.is_empty());
    drop(store);

    let reopened = Store::open(database.path()).unwrap();
    assert_eq!(reopened.event_count("run-1").unwrap(), 1);
    assert!(reopened.snapshot("run-1").unwrap().tasks.is_empty());
}

#[test]
fn sequence_gap_stops_replay_instead_of_silently_repairing_it() {
    let database = TestDatabase::new("gap");
    let mut store = Store::open(database.path()).unwrap();
    admit_event(&mut store);
    let mut planning = run();
    planning.transition_to(RunState::Admitted, at(2)).unwrap();
    planning.transition_to(RunState::Planning, at(3)).unwrap();
    store
        .append_event(
            event("event-2", Some("request-2")),
            ProjectionSet::default().with_run(planning.clone()),
        )
        .unwrap();
    store
        .append_event(
            event("event-3", Some("request-3")),
            ProjectionSet::default().with_run(planning),
        )
        .unwrap();
    drop(store);

    let connection = Connection::open(database.path()).unwrap();
    connection
        .execute(
            "DELETE FROM events WHERE run_id = 'run-1' AND sequence = 2",
            [],
        )
        .unwrap();
    drop(connection);

    let reopened = Store::open(database.path()).unwrap();
    assert!(matches!(
        reopened.replay_run("run-1"),
        Err(StorageError::SequenceGap {
            expected: 2,
            actual: 3
        })
    ));
}

#[test]
fn event_hash_disagreement_stops_replay() {
    let database = TestDatabase::new("hash");
    let mut store = Store::open(database.path()).unwrap();
    admit_event(&mut store);
    drop(store);

    let connection = Connection::open(database.path()).unwrap();
    let document: String = connection
        .query_row(
            "SELECT event_json FROM events WHERE event_id = 'event-admit'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let mut parsed: serde_json::Value = serde_json::from_str(&document).unwrap();
    parsed["event_hash"] = serde_json::Value::String("0".repeat(64));
    connection
        .execute(
            "UPDATE events SET event_json = ?1 WHERE event_id = 'event-admit'",
            [serde_json::to_string(&parsed).unwrap()],
        )
        .unwrap();
    drop(connection);

    let reopened = Store::open(database.path()).unwrap();
    assert!(matches!(
        reopened.replay_run("run-1"),
        Err(StorageError::EventHashMismatch { event_id }) if event_id == "event-admit"
    ));
}

#[test]
fn invalid_initial_and_existing_run_transitions_are_rejected_atomically() {
    let mut store = Store::in_memory().unwrap();
    let mut terminal = run();
    terminal.state = RunState::Completed;
    terminal.finished_at = Some(at(1));
    let error = store
        .append_event(
            event("event-terminal", None),
            ProjectionSet::default().with_run(terminal),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::InvalidTransition));
    assert_eq!(store.event_count("run-1").unwrap(), 0);

    admit_event(&mut store);
    let mut completed = store.snapshot("run-1").unwrap().run.unwrap();
    completed.state = RunState::Completed;
    completed.finished_at = Some(at(2));
    let error = store
        .append_event(
            event("event-invalid-transition", None),
            ProjectionSet::default().with_run(completed),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::InvalidTransition));
    assert_eq!(store.event_count("run-1").unwrap(), 1);
    assert_eq!(
        store.snapshot("run-1").unwrap().run.unwrap().state,
        RunState::Admitted
    );
}

#[test]
fn immutable_projection_fields_cannot_change_during_a_transition() {
    let mut store = Store::in_memory().unwrap();
    admit_event(&mut store);
    let mut changed = store.snapshot("run-1").unwrap().run.unwrap();
    changed.brief = "rewritten brief".to_owned();

    let error = store
        .append_event(
            event("event-immutable", None),
            ProjectionSet::default().with_run(changed),
        )
        .unwrap_err();
    assert_eq!(
        error.domain_code(),
        Some(ErrorCode::ContractValidationFailed)
    );
    assert_eq!(store.event_count("run-1").unwrap(), 1);
    assert_eq!(store.snapshot("run-1").unwrap().run.unwrap().brief, "brief");
}

#[test]
fn claim_projections_must_share_the_current_task_generation() {
    let mut store = Store::in_memory().unwrap();
    let mut admitted = run();
    admitted.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut ready = task("task-1", "root");
    ready.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            event("event-admit-task", None),
            ProjectionSet::default()
                .with_run(admitted)
                .with_task(ready.clone()),
        )
        .unwrap();

    let mut claimed = ready;
    claimed.claim("lease-1", "session-1").unwrap();
    let session = AgentSession::new(
        "session-1",
        "task-1",
        2,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(1),
    )
    .unwrap();
    let lease = Lease::new("lease-1", "task-1", "session-1", 2, at(30)).unwrap();
    let error = store
        .append_event(
            event("event-wrong-generation", None),
            ProjectionSet::default()
                .with_task(claimed)
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    assert_eq!(store.event_count("run-1").unwrap(), 1);
    let snapshot = store.snapshot("run-1").unwrap();
    assert_eq!(snapshot.tasks[0].state, TaskState::Ready);
    assert!(snapshot.sessions.is_empty());
    assert!(snapshot.leases.is_empty());
}

#[test]
fn storage_cannot_force_a_task_ready_before_dependencies_succeed() {
    let mut store = Store::in_memory().unwrap();
    let mut admitted = run();
    admitted.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut root = task("task-root", "root");
    root.transition_to(TaskState::Ready).unwrap();
    let child = Task::new(
        "task-child",
        "run-1",
        "child",
        "child task",
        vec!["root".to_owned()],
        TaskRole::Worker,
    )
    .unwrap();
    store
        .append_event(
            event("event-admit-graph", None),
            ProjectionSet::default()
                .with_run(admitted)
                .with_task(root)
                .with_task(child.clone()),
        )
        .unwrap();

    let mut prematurely_ready = child;
    prematurely_ready.transition_to(TaskState::Ready).unwrap();
    let error = store
        .append_event(
            event("event-premature-ready", None),
            ProjectionSet::default().with_task(prematurely_ready),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::InvalidTransition));
    assert_eq!(store.event_count("run-1").unwrap(), 1);
    let snapshot = store.snapshot("run-1").unwrap();
    let stored_child = snapshot
        .tasks
        .iter()
        .find(|task| task.id == "task-child")
        .unwrap();
    assert_eq!(stored_child.state, TaskState::Pending);
}

#[test]
fn existing_hash_corruption_blocks_new_projection_advance() {
    let database = TestDatabase::new("append-corruption");
    let mut store = Store::open(database.path()).unwrap();
    admit_event(&mut store);
    drop(store);

    let connection = Connection::open(database.path()).unwrap();
    let document: String = connection
        .query_row(
            "SELECT event_json FROM events WHERE event_id = 'event-admit'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let mut parsed: serde_json::Value = serde_json::from_str(&document).unwrap();
    parsed["event_hash"] = serde_json::Value::String("0".repeat(64));
    connection
        .execute(
            "UPDATE events SET event_json = ?1 WHERE event_id = 'event-admit'",
            [serde_json::to_string(&parsed).unwrap()],
        )
        .unwrap();
    drop(connection);

    let mut reopened = Store::open(database.path()).unwrap();
    let mut planning = run();
    planning.transition_to(RunState::Admitted, at(1)).unwrap();
    planning.transition_to(RunState::Planning, at(2)).unwrap();
    assert!(matches!(
        reopened.append_event(
            event("event-after-corruption", None),
            ProjectionSet::default().with_run(planning),
        ),
        Err(StorageError::EventHashMismatch { event_id }) if event_id == "event-admit"
    ));
    assert_eq!(reopened.event_count("run-1").unwrap(), 1);
    assert_eq!(
        reopened.snapshot("run-1").unwrap().run.unwrap().state,
        RunState::Admitted
    );
}

#[test]
fn mirrored_sqlite_run_metadata_is_checked_against_the_envelope() {
    let database = TestDatabase::new("metadata");
    let mut store = Store::open(database.path()).unwrap();
    admit_event(&mut store);
    drop(store);

    let connection = Connection::open(database.path()).unwrap();
    connection
        .execute("UPDATE events SET run_id = 'run-other'", [])
        .unwrap();
    drop(connection);

    let reopened = Store::open(database.path()).unwrap();
    assert!(matches!(
        reopened.replay_run("run-other"),
        Err(StorageError::StoredMetadataMismatch {
            field: "run_id",
            ..
        })
    ));
}

#[test]
fn a_task_cannot_move_between_runs() {
    let mut store = Store::in_memory().unwrap();
    let mut admitted = run();
    admitted.transition_to(RunState::Admitted, at(1)).unwrap();
    store
        .append_event(
            event("event-admit-task", None),
            ProjectionSet::default()
                .with_run(admitted)
                .with_task(task("task-1", "root")),
        )
        .unwrap();

    let mut other_run = Run::new("run-2", "brief", "/repo", BASE, 1, 2, at(0)).unwrap();
    other_run.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut moved = task("task-1", "root");
    moved.run_id = "run-2".to_owned();
    let error = store
        .append_event(
            NewEvent::new("event-move", "run-2", "run.admitted", at(2), "test", BASE),
            ProjectionSet::default()
                .with_run(other_run)
                .with_task(moved),
        )
        .unwrap_err();
    assert_eq!(
        error.domain_code(),
        Some(ErrorCode::ContractValidationFailed)
    );
    assert_eq!(store.event_count("run-2").unwrap(), 0);
    assert!(store.snapshot("run-2").unwrap().run.is_none());
    assert_eq!(store.snapshot("run-1").unwrap().tasks[0].run_id, "run-1");
}

#[test]
fn unsupported_projection_versions_fail_before_commit() {
    let mut store = Store::in_memory().unwrap();
    let mut unsupported = run();
    unsupported.schema_version = "2.0".to_owned();
    let error = store
        .append_event(
            event("event-version", None),
            ProjectionSet::default().with_run(unsupported),
        )
        .unwrap_err();
    assert_eq!(
        error.domain_code(),
        Some(ErrorCode::SchemaVersionUnsupported)
    );
    assert_eq!(store.event_count("run-1").unwrap(), 0);
}

#[test]
fn lease_cannot_reference_a_session_from_another_task() {
    let mut store = Store::in_memory().unwrap();
    let mut admitted = run();
    admitted.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut task_a = task("task-a", "a");
    task_a.transition_to(TaskState::Ready).unwrap();
    let mut task_b = task("task-b", "b");
    task_b.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            event("event-admit-tasks", None),
            ProjectionSet::default()
                .with_run(admitted.clone())
                .with_task(task_a.clone())
                .with_task(task_b.clone()),
        )
        .unwrap();
    admitted.transition_to(RunState::Planning, at(1)).unwrap();
    store
        .append_event(
            event("event-plan-tasks", None),
            ProjectionSet::default().with_run(admitted.clone()),
        )
        .unwrap();
    admitted.transition_to(RunState::Running, at(1)).unwrap();
    store
        .append_event(
            event("event-run-tasks", None),
            ProjectionSet::default().with_run(admitted),
        )
        .unwrap();

    task_a.claim("lease-a", "session-a").unwrap();
    let session_a = AgentSession::new(
        "session-a",
        "task-a",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(1),
    )
    .unwrap();
    let lease_a = Lease::new("lease-a", "task-a", "session-a", 1, at(30)).unwrap();
    store
        .append_event(
            event("event-claim-a", None),
            ProjectionSet::default()
                .with_task(task_a)
                .with_session(session_a)
                .with_lease(lease_a),
        )
        .unwrap();

    task_b.claim("lease-b", "session-a").unwrap();
    let wrong_lease = Lease::new("lease-b", "task-b", "session-a", 1, at(30)).unwrap();
    let error = store
        .append_event(
            event("event-wrong-lease", None),
            ProjectionSet::default()
                .with_task(task_b.clone())
                .with_lease(wrong_lease),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    let snapshot = store.snapshot("run-1").unwrap();
    assert_eq!(snapshot.leases.len(), 1);
    assert_eq!(snapshot.leases[0].id, "lease-a");
    assert_eq!(
        snapshot
            .tasks
            .iter()
            .find(|task| task.id == "task-b")
            .unwrap()
            .state,
        TaskState::Ready
    );
}

#[test]
fn concurrent_repeated_requests_return_the_same_accepted_event() {
    let database = TestDatabase::new("concurrent-idempotency");
    let first_store = Store::open(database.path()).unwrap();
    let second_store = Store::open(database.path()).unwrap();
    let barrier = Arc::new(Barrier::new(3));

    let first_barrier = Arc::clone(&barrier);
    let first = thread::spawn(move || {
        let mut admitted = run();
        admitted.transition_to(RunState::Admitted, at(1)).unwrap();
        first_barrier.wait();
        let mut store = first_store;
        store.append_event(
            event("event-first", Some("shared-request")),
            ProjectionSet::default().with_run(admitted),
        )
    });
    let second_barrier = Arc::clone(&barrier);
    let second = thread::spawn(move || {
        let mut admitted = run();
        admitted.transition_to(RunState::Admitted, at(1)).unwrap();
        second_barrier.wait();
        let mut store = second_store;
        store.append_event(
            event("event-second", Some("shared-request")),
            ProjectionSet::default().with_run(admitted),
        )
    });
    barrier.wait();
    let first = first.join().unwrap().unwrap();
    let second = second.join().unwrap().unwrap();

    assert_eq!(first, second);
    let store = Store::open(database.path()).unwrap();
    assert_eq!(store.event_count("run-1").unwrap(), 1);
}

#[test]
fn valid_claim_heartbeat_completion_and_release_sequence_commits_and_replays() {
    let mut store = Store::in_memory().unwrap();
    let mut projected_run = run();
    projected_run
        .transition_to(RunState::Admitted, at(1))
        .unwrap();
    let mut projected_task = task("task-1", "root");
    projected_task.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            event("event-1", None),
            ProjectionSet::default()
                .with_run(projected_run.clone())
                .with_task(projected_task.clone()),
        )
        .unwrap();

    projected_run
        .transition_to(RunState::Planning, at(2))
        .unwrap();
    store
        .append_event(
            NewEvent::new("event-2", "run-1", "run.planning", at(2), "test", BASE),
            ProjectionSet::default().with_run(projected_run.clone()),
        )
        .unwrap();

    projected_run
        .transition_to(RunState::Running, at(3))
        .unwrap();
    projected_task.claim("lease-1", "session-1").unwrap();
    let mut session = AgentSession::new(
        "session-1",
        "task-1",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(3),
    )
    .unwrap();
    let mut lease = Lease::new("lease-1", "task-1", "session-1", 1, at(30)).unwrap();
    store
        .append_event(
            NewEvent::new("event-3", "run-1", "task.leased", at(3), "test", BASE),
            ProjectionSet::default()
                .with_run(projected_run.clone())
                .with_task(projected_task.clone())
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
        .unwrap();

    projected_task.transition_to(TaskState::Running).unwrap();
    session
        .transition_to(sintera_domain::AgentSessionState::Active, at(4))
        .unwrap();
    store
        .append_event(
            NewEvent::new("event-4", "run-1", "session.active", at(4), "test", BASE),
            ProjectionSet::default()
                .with_task(projected_task.clone())
                .with_session(session.clone()),
        )
        .unwrap();

    session.heartbeat(1, at(5)).unwrap();
    lease.renew(&session, 1, at(5), at(40)).unwrap();
    store
        .append_event(
            NewEvent::new("event-5", "run-1", "session.heartbeat", at(5), "test", BASE),
            ProjectionSet::default()
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
        .unwrap();

    projected_run.begin_verification(CANDIDATE, at(6)).unwrap();
    projected_task.complete("result-1").unwrap();
    session
        .transition_to(sintera_domain::AgentSessionState::Completed, at(6))
        .unwrap();
    lease
        .release(sintera_domain::LeaseReleaseReason::Completed, at(6))
        .unwrap();
    store
        .append_event(
            NewEvent::new("event-6", "run-1", "task.succeeded", at(6), "test", BASE),
            ProjectionSet::default()
                .with_run(projected_run.clone())
                .with_task(projected_task.clone())
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
        .unwrap();

    projected_run
        .transition_to(RunState::Completed, at(7))
        .unwrap();
    let mut terminal = NewEvent::new(
        "event-7",
        "run-1",
        "verification.completed",
        at(7),
        "test",
        BASE,
    )
    .with_candidate_revision(CANDIDATE);
    terminal.data = serde_json::json!({
        "evidence_content_hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "evidence": {
            "schema_version": "1.0",
            "run_id": "run-1",
            "base_revision": BASE,
            "candidate_revision": CANDIDATE,
            "terminal_state": "completed",
            "content_hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "checks": [{"candidate_revision": CANDIDATE, "status": "passed"}],
            "review": {"candidate_revision": CANDIDATE, "decision": "approved", "generation": 1},
            "artifacts": [{"path": "patch.diff", "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]
        }
    });
    store
        .append_event(terminal, ProjectionSet::default().with_run(projected_run))
        .unwrap();

    let projected = store.snapshot("run-1").unwrap();
    let replayed = store.replay_run("run-1").unwrap();
    assert_eq!(projected, replayed);
    assert_eq!(projected.run.unwrap().state, RunState::Completed);
    assert_eq!(projected.tasks[0].state, TaskState::Succeeded);
    assert_eq!(projected.tasks[0].result_id.as_deref(), Some("result-1"));
    assert_eq!(projected.leases[0].released_at, Some(at(6)));
}

#[test]
fn recovery_budget_exhaustion_commits_the_terminal_failure() {
    let mut store = Store::in_memory().unwrap();
    let (mut projected_run, mut projected_task) = admit_ready_task(&mut store, 0);
    let (mut session, mut lease) =
        claim_ready_task(&mut store, &projected_run, &mut projected_task, 4, 30);
    projected_task.transition_to(TaskState::Running).unwrap();
    session
        .transition_to(AgentSessionState::Active, at(5))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-budget-active",
                "run-1",
                "session.active",
                at(5),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(projected_task.clone())
                .with_session(session.clone()),
        )
        .unwrap();

    let error = projected_task.retry_or_fail(0).unwrap_err();
    assert_eq!(error.code(), ErrorCode::RecoveryBudgetExhausted);
    session
        .transition_to(AgentSessionState::Failed, at(6))
        .unwrap();
    lease.release(LeaseReleaseReason::Failed, at(6)).unwrap();
    projected_run
        .transition_to(RunState::Failed, at(6))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-budget-failed",
                "run-1",
                "recovery.exhausted",
                at(6),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_run(projected_run)
                .with_task(projected_task)
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap();

    let projected = store.snapshot("run-1").unwrap();
    assert_eq!(projected.tasks[0].state, TaskState::Failed);
    assert_eq!(projected.run.as_ref().unwrap().state, RunState::Failed);
    assert!(projected.leases[0].released_at.is_some());
    assert_eq!(projected, store.replay_run("run-1").unwrap());
}

#[test]
fn task_lease_and_session_ids_must_match_the_claimed_ownership() {
    let mut store = Store::in_memory().unwrap();
    let mut admitted = run();
    admitted.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut ready = task("task-1", "root");
    ready.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            event("event-admit-ownership", None),
            ProjectionSet::default()
                .with_run(admitted)
                .with_task(ready.clone()),
        )
        .unwrap();

    let mut claimed = ready;
    claimed.claim("lease-a", "session-a").unwrap();
    let other_session = AgentSession::new(
        "session-b",
        "task-1",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(1),
    )
    .unwrap();
    let other_lease = Lease::new("lease-b", "task-1", "session-b", 1, at(30)).unwrap();
    let error = store
        .append_event(
            event("event-mismatched-ownership", None),
            ProjectionSet::default()
                .with_task(claimed)
                .with_session(other_session)
                .with_lease(other_lease),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    let snapshot = store.snapshot("run-1").unwrap();
    assert_eq!(snapshot.tasks[0].state, TaskState::Ready);
    assert!(snapshot.sessions.is_empty());
    assert!(snapshot.leases.is_empty());
}

#[test]
fn same_event_dependency_release_is_independent_of_projection_order() {
    let mut store = Store::in_memory().unwrap();
    let mut admitted = run();
    admitted.transition_to(RunState::Admitted, at(1)).unwrap();
    let mut root = task("task-root", "root");
    root.transition_to(TaskState::Ready).unwrap();
    let child = Task::new(
        "task-child",
        "run-1",
        "child",
        "child task",
        vec!["root".to_owned()],
        TaskRole::Worker,
    )
    .unwrap();
    store
        .append_event(
            event("event-admit-ordered", None),
            ProjectionSet::default()
                .with_run(admitted.clone())
                .with_task(root.clone())
                .with_task(child.clone()),
        )
        .unwrap();
    admitted.transition_to(RunState::Planning, at(1)).unwrap();
    store
        .append_event(
            event("event-plan-ordered", None),
            ProjectionSet::default().with_run(admitted.clone()),
        )
        .unwrap();
    admitted.transition_to(RunState::Running, at(1)).unwrap();
    store
        .append_event(
            event("event-run-ordered", None),
            ProjectionSet::default().with_run(admitted),
        )
        .unwrap();
    root.claim("lease-root", "session-root").unwrap();
    let mut session = AgentSession::new(
        "session-root",
        "task-root",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(1),
    )
    .unwrap();
    let mut lease = Lease::new("lease-root", "task-root", "session-root", 1, at(30)).unwrap();
    store
        .append_event(
            event("event-claim-root", None),
            ProjectionSet::default()
                .with_task(root.clone())
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
        .unwrap();
    root.transition_to(TaskState::Running).unwrap();
    session
        .transition_to(AgentSessionState::Active, at(1))
        .unwrap();
    store
        .append_event(
            event("event-running-root", None),
            ProjectionSet::default()
                .with_task(root.clone())
                .with_session(session.clone()),
        )
        .unwrap();

    root.complete("result-root").unwrap();
    session
        .transition_to(AgentSessionState::Completed, at(1))
        .unwrap();
    lease.release(LeaseReleaseReason::Completed, at(1)).unwrap();
    let mut ready_child = child;
    ready_child.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            event("event-release-child", None),
            ProjectionSet::default()
                .with_task(ready_child)
                .with_task(root)
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap();

    let projected = store.snapshot("run-1").unwrap();
    assert_eq!(
        projected
            .tasks
            .iter()
            .find(|task| task.id == "task-child")
            .unwrap()
            .state,
        TaskState::Ready
    );
    assert_eq!(projected, store.replay_run("run-1").unwrap());
}

#[test]
fn duplicate_identity_returns_original_before_replacement_validation() {
    let mut store = Store::in_memory().unwrap();
    let original = admit_event(&mut store);
    let mut unsupported = run();
    unsupported.schema_version = "2.0".to_owned();

    let repeated = store
        .append_event(
            event("event-admit", Some("request-admit")),
            ProjectionSet::default().with_run(unsupported),
        )
        .unwrap();
    assert_eq!(repeated, original);
    assert_eq!(store.event_count("run-1").unwrap(), 1);
}

#[test]
fn paused_run_rejects_a_new_claim_atomically() {
    let mut store = Store::in_memory().unwrap();
    let (mut projected_run, mut projected_task) = admit_ready_task(&mut store, 2);
    projected_run
        .transition_to(RunState::Paused, at(4))
        .unwrap();
    store
        .append_event(
            NewEvent::new("event-pause", "run-1", "run.paused", at(4), "test", BASE),
            ProjectionSet::default().with_run(projected_run.clone()),
        )
        .unwrap();

    projected_task.claim("lease-1", "session-1").unwrap();
    let session = AgentSession::new(
        "session-1",
        "task-1",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(5),
    )
    .unwrap();
    let lease = Lease::new("lease-1", "task-1", "session-1", 1, at(30)).unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-paused-claim",
                "run-1",
                "task.leased",
                at(5),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(projected_task)
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::InvalidTransition));
    let snapshot = store.snapshot("run-1").unwrap();
    assert_eq!(snapshot.tasks[0].state, TaskState::Ready);
    assert!(snapshot.sessions.is_empty());
    assert!(snapshot.leases.is_empty());
}

#[test]
fn expired_current_lease_cannot_commit_a_late_success() {
    let mut store = Store::in_memory().unwrap();
    let (projected_run, mut projected_task) = admit_ready_task(&mut store, 2);
    let (mut session, mut lease) =
        claim_ready_task(&mut store, &projected_run, &mut projected_task, 4, 10);
    projected_task.transition_to(TaskState::Running).unwrap();
    session
        .transition_to(AgentSessionState::Active, at(5))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-active-late",
                "run-1",
                "session.active",
                at(5),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(projected_task.clone())
                .with_session(session.clone()),
        )
        .unwrap();

    projected_task.complete("result-late").unwrap();
    session
        .transition_to(AgentSessionState::Completed, at(11))
        .unwrap();
    lease
        .release(LeaseReleaseReason::Completed, at(11))
        .unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-late-success",
                "run-1",
                "task.succeeded",
                at(11),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(projected_task)
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    let snapshot = store.snapshot("run-1").unwrap();
    assert_eq!(snapshot.tasks[0].state, TaskState::Running);
    assert_eq!(snapshot.sessions[0].state, AgentSessionState::Active);
    assert!(snapshot.leases[0].released_at.is_none());
}

#[test]
fn success_requires_same_event_session_completion_and_lease_release() {
    let mut store = Store::in_memory().unwrap();
    let (projected_run, mut projected_task) = admit_ready_task(&mut store, 2);
    let (mut session, _lease) =
        claim_ready_task(&mut store, &projected_run, &mut projected_task, 4, 30);
    projected_task.transition_to(TaskState::Running).unwrap();
    session
        .transition_to(AgentSessionState::Active, at(5))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-active-dangling",
                "run-1",
                "session.active",
                at(5),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(projected_task.clone())
                .with_session(session),
        )
        .unwrap();

    projected_task.complete("result-dangling").unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-dangling-success",
                "run-1",
                "task.succeeded",
                at(6),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_task(projected_task),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    assert_eq!(
        store.snapshot("run-1").unwrap().tasks[0].state,
        TaskState::Running
    );
}

#[test]
fn completed_run_requires_candidate_pinned_passed_evidence_event() {
    let mut store = Store::in_memory().unwrap();
    let (mut projected_run, mut projected_task) = admit_ready_task(&mut store, 2);
    let (mut session, mut lease) =
        claim_ready_task(&mut store, &projected_run, &mut projected_task, 4, 30);
    activate_claimed_task(&mut store, &mut projected_task, &mut session, 5);
    complete_claimed_task(
        &mut store,
        &projected_run,
        &mut projected_task,
        &mut session,
        &mut lease,
        6,
    );
    projected_run.begin_verification(CANDIDATE, at(7)).unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-pin-bypass",
                "run-1",
                "run.verifying",
                at(7),
                "test",
                BASE,
            )
            .with_candidate_revision(CANDIDATE),
            ProjectionSet::default().with_run(projected_run.clone()),
        )
        .unwrap();

    projected_run
        .transition_to(RunState::Completed, at(8))
        .unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-ungated-complete",
                "run-1",
                "run.completed",
                at(8),
                "test",
                BASE,
            )
            .with_candidate_revision(CANDIDATE),
            ProjectionSet::default().with_run(projected_run),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::InvalidTransition));
    assert_eq!(
        store.snapshot("run-1").unwrap().run.unwrap().state,
        RunState::Verifying
    );
}

#[test]
fn cancelling_run_rejects_direct_task_activation() {
    let mut store = Store::in_memory().unwrap();
    let (mut projected_run, mut projected_task) = admit_ready_task(&mut store, 2);
    let (mut session, _lease) =
        claim_ready_task(&mut store, &projected_run, &mut projected_task, 4, 30);
    projected_run
        .transition_to(RunState::Cancelling, at(5))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-cancel-activate",
                "run-1",
                "run.cancelling",
                at(5),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_run(projected_run),
        )
        .unwrap();

    projected_task.transition_to(TaskState::Running).unwrap();
    session
        .transition_to(AgentSessionState::Active, at(6))
        .unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-cancelled-active",
                "run-1",
                "session.active",
                at(6),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(projected_task)
                .with_session(session),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::InvalidTransition));
    let snapshot = store.snapshot("run-1").unwrap();
    assert_eq!(snapshot.tasks[0].state, TaskState::Leased);
    assert_eq!(snapshot.sessions[0].state, AgentSessionState::Starting);
}

#[test]
fn cancelling_run_rejects_direct_heartbeat() {
    let mut store = Store::in_memory().unwrap();
    let (mut projected_run, mut projected_task) = admit_ready_task(&mut store, 2);
    let (mut session, mut lease) =
        claim_ready_task(&mut store, &projected_run, &mut projected_task, 4, 30);
    activate_claimed_task(&mut store, &mut projected_task, &mut session, 5);
    projected_run
        .transition_to(RunState::Cancelling, at(6))
        .unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-cancel-heartbeat",
                "run-1",
                "run.cancelling",
                at(6),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_run(projected_run),
        )
        .unwrap();

    session.heartbeat(1, at(7)).unwrap();
    lease.renew(&session, 1, at(7), at(40)).unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-cancelled-heartbeat",
                "run-1",
                "session.heartbeat",
                at(7),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    let snapshot = store.snapshot("run-1").unwrap();
    assert!(snapshot.sessions[0].last_heartbeat.is_none());
    assert_eq!(snapshot.leases[0].expires_at, at(30));

    let mut lease_only = snapshot.leases[0].clone();
    lease_only
        .renew(&snapshot.sessions[0], 1, at(8), at(41))
        .unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-cancelled-lease-only-heartbeat",
                "run-1",
                "session.heartbeat",
                at(8),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_lease(lease_only),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    assert_eq!(
        store.snapshot("run-1").unwrap().leases[0].expires_at,
        at(30)
    );
}

#[test]
fn session_completion_requires_same_event_task_success() {
    let mut store = Store::in_memory().unwrap();
    let (projected_run, mut projected_task) = admit_ready_task(&mut store, 2);
    let (mut session, _lease) =
        claim_ready_task(&mut store, &projected_run, &mut projected_task, 4, 30);
    activate_claimed_task(&mut store, &mut projected_task, &mut session, 5);

    session
        .transition_to(AgentSessionState::Completed, at(6))
        .unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-orphan-complete",
                "run-1",
                "session.completed",
                at(6),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_session(session),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::LeaseLost));
    assert_eq!(
        store.snapshot("run-1").unwrap().sessions[0].state,
        AgentSessionState::Active
    );
}

#[test]
fn durable_claim_rejects_active_tasks_above_run_concurrency_limit() {
    let database = TestDatabase::new("concurrency-limit");
    let mut store = Store::open(database.path()).unwrap();
    let (projected_run, mut first) = admit_ready_task(&mut store, 2);
    let mut second = task("task-2", "second");
    second.transition_to(TaskState::Ready).unwrap();
    store
        .append_event(
            NewEvent::new(
                "event-second-ready",
                "run-1",
                "task.ready",
                at(3),
                "test",
                BASE,
            ),
            ProjectionSet::default().with_task(second.clone()),
        )
        .unwrap();
    claim_ready_task(&mut store, &projected_run, &mut first, 4, 30);

    second.claim("lease-2", "session-2").unwrap();
    let session = AgentSession::new(
        "session-2",
        "task-2",
        1,
        TaskRole::Worker,
        "provider",
        "model",
        "worker",
        at(5),
    )
    .unwrap();
    let lease = Lease::new("lease-2", "task-2", "session-2", 1, at(30)).unwrap();
    let before = store.snapshot("run-1").unwrap();
    let event_count = store.event_count("run-1").unwrap();
    let error = store
        .append_event(
            NewEvent::new(
                "event-over-limit-claim",
                "run-1",
                "task.leased",
                at(5),
                "test",
                BASE,
            ),
            ProjectionSet::default()
                .with_task(second)
                .with_session(session)
                .with_lease(lease),
        )
        .unwrap_err();
    assert_eq!(error.domain_code(), Some(ErrorCode::PolicyDenied));
    assert_eq!(store.snapshot("run-1").unwrap(), before);
    assert_eq!(store.event_count("run-1").unwrap(), event_count);
}
