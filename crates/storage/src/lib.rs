//! SQLite-backed durable events, atomic projections, idempotency, and verified replay.

mod skills;

pub use rusqlite;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::Path,
};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sintera_domain::{
    AgentSession, AgentSessionState, DomainError, ErrorCode, Event, Lease, LeaseReleaseReason,
    NewEvent, OffsetDateTime, Run, RunState, SCHEMA_VERSION, Task, TaskState,
};

const INITIAL_MIGRATION: &str = include_str!("initial_migration.sql");
const SKILL_MIGRATION: &str = include_str!("skill_migration.sql");
const SUPPORTED_MIGRATION: u32 = 2;

#[derive(Debug)]
pub enum StorageError {
    Domain(DomainError),
    Sqlite(rusqlite::Error),
    Json(serde_json::Error),
    Migration(String),
    SequenceGap {
        expected: u64,
        actual: u64,
    },
    PreviousHashMismatch {
        event_id: String,
    },
    EventHashMismatch {
        event_id: String,
    },
    StoredMetadataMismatch {
        event_id: String,
        field: &'static str,
    },
}

impl StorageError {
    pub const fn domain_code(&self) -> Option<ErrorCode> {
        match self {
            Self::Domain(error) => Some(error.code()),
            _ => None,
        }
    }

    fn sequence_gap(expected: u64, actual: u64) -> Self {
        Self::SequenceGap { expected, actual }
    }
}

impl fmt::Display for StorageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Domain(error) => write!(formatter, "{error}"),
            Self::Sqlite(error) => write!(formatter, "SQLite error: {error}"),
            Self::Json(error) => write!(formatter, "stored JSON error: {error}"),
            Self::Migration(message) => write!(formatter, "migration error: {message}"),
            Self::SequenceGap { expected, actual } => write!(
                formatter,
                "event sequence gap: expected {expected}, found {actual}"
            ),
            Self::PreviousHashMismatch { event_id } => {
                write!(formatter, "previous hash mismatch at event {event_id}")
            }
            Self::EventHashMismatch { event_id } => {
                write!(formatter, "event hash mismatch at event {event_id}")
            }
            Self::StoredMetadataMismatch { event_id, field } => write!(
                formatter,
                "stored SQLite {field} does not match event {event_id}"
            ),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(error) => Some(error),
            Self::Sqlite(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<DomainError> for StorageError {
    fn from(error: DomainError) -> Self {
        Self::Domain(error)
    }
}

impl From<rusqlite::Error> for StorageError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectionSet {
    pub run: Option<Run>,
    pub tasks: Vec<Task>,
    pub sessions: Vec<AgentSession>,
    pub leases: Vec<Lease>,
}

impl ProjectionSet {
    pub fn with_run(mut self, run: Run) -> Self {
        self.run = Some(run);
        self
    }

    pub fn with_task(mut self, task: Task) -> Self {
        self.tasks.push(task);
        self
    }

    pub fn with_session(mut self, session: AgentSession) -> Self {
        self.sessions.push(session);
        self
    }

    pub fn with_lease(mut self, lease: Lease) -> Self {
        self.leases.push(lease);
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunSnapshot {
    pub run: Option<Run>,
    pub tasks: Vec<Task>,
    pub sessions: Vec<AgentSession>,
    pub leases: Vec<Lease>,
}

impl RunSnapshot {
    fn apply(&mut self, projections: ProjectionSet) {
        if let Some(run) = projections.run {
            self.run = Some(run);
        }
        for task in projections.tasks {
            upsert_by_id(&mut self.tasks, task, |entity| &entity.id);
        }
        for session in projections.sessions {
            upsert_by_id(&mut self.sessions, session, |entity| &entity.id);
        }
        for lease in projections.leases {
            upsert_by_id(&mut self.leases, lease, |entity| &entity.id);
        }
        self.tasks.sort_by(|left, right| {
            left.key
                .cmp(&right.key)
                .then_with(|| left.id.cmp(&right.id))
        });
        self.sessions.sort_by(|left, right| {
            left.task_id
                .cmp(&right.task_id)
                .then_with(|| left.generation.cmp(&right.generation))
                .then_with(|| left.id.cmp(&right.id))
        });
        self.leases.sort_by(|left, right| {
            left.task_id
                .cmp(&right.task_id)
                .then_with(|| left.generation.cmp(&right.generation))
                .then_with(|| left.id.cmp(&right.id))
        });
    }
}

fn upsert_by_id<T>(entities: &mut Vec<T>, entity: T, id: impl Fn(&T) -> &String) {
    if let Some(existing) = entities
        .iter_mut()
        .find(|existing| id(existing) == id(&entity))
    {
        *existing = entity;
    } else {
        entities.push(entity);
    }
}

pub struct Store {
    connection: Connection,
}

impl fmt::Debug for Store {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Store").finish_non_exhaustive()
    }
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> StorageResult<Self> {
        Self::initialize(Connection::open(path)?)
    }

    pub fn in_memory() -> StorageResult<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }

    fn initialize(connection: Connection) -> StorageResult<Self> {
        connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
        let version: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0 => {
                connection.execute_batch(INITIAL_MIGRATION)?;
                connection.execute_batch(SKILL_MIGRATION)?;
            }
            1 => connection.execute_batch(SKILL_MIGRATION)?,
            SUPPORTED_MIGRATION => {}
            _ => {
                return Err(DomainError::new(
                    ErrorCode::SchemaVersionUnsupported,
                    format!("SQLite migration version {version} is not supported"),
                )
                .into());
            }
        }
        let _: String = connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        Ok(Self { connection })
    }

    pub fn migration_version(&self) -> StorageResult<u32> {
        Ok(self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    pub fn journal_mode(&self) -> StorageResult<String> {
        Ok(self
            .connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))?)
    }

    pub fn append_event(
        &mut self,
        mut event: NewEvent,
        projections: ProjectionSet,
    ) -> StorageResult<Event> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(existing) = find_event(&transaction, &event.event_id)? {
            return Ok(existing);
        }
        if let Some(request_id) = &event.request_id
            && let Some(existing) = find_request_event(&transaction, &event.run_id, request_id)?
        {
            return Ok(existing);
        }

        validate_projection_versions(&projections)?;
        let projection_value = serde_json::to_value(&projections)?;
        let data = event.data.as_object_mut().ok_or_else(|| {
            DomainError::validation("Event.data must be an object before projection attachment")
        })?;
        if data.contains_key("projections") {
            return Err(DomainError::validation(
                "Event.data.projections is reserved for Sintera storage",
            )
            .into());
        }
        data.insert("projections".to_owned(), projection_value);

        let last = verify_event_chain(&transaction, &event.run_id)?;
        let sequence = match &last {
            Some(event) => event.sequence.checked_add(1).ok_or_else(|| {
                DomainError::validation("Event.sequence exceeds the supported integer range")
            })?,
            None => 1,
        };
        let previous_hash = last.map(|event| event.event_hash);
        let event = Event::seal(event, sequence, previous_hash)?;
        let document = serde_json::to_string(&event)?;
        transaction.execute(
            "INSERT INTO events (event_id, run_id, sequence, request_id, event_json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                event.event_id,
                event.run_id,
                sql_integer(event.sequence, "Event.sequence")?,
                event.request_id,
                document
            ],
        )?;
        apply_projections(&transaction, &event, &projections)?;
        transaction.commit()?;
        Ok(event)
    }

    pub fn event_count(&self, run_id: &str) -> StorageResult<u64> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM events WHERE run_id = ?1",
            [run_id],
            |row| row.get(0),
        )?;
        u64::try_from(count).map_err(|_| {
            StorageError::Migration("SQLite returned a negative event count".to_owned())
        })
    }

    /// Return a run's raw events only after verifying the complete sequence and hash chain.
    pub fn events(&self, run_id: &str) -> StorageResult<Vec<Event>> {
        let events = read_events(&self.connection, run_id)?;
        let mut previous_hash: Option<String> = None;
        for (expected_sequence, event) in (1_u64..).zip(&events) {
            verify_event(event, expected_sequence, previous_hash.as_deref())?;
            previous_hash = Some(event.event_hash.clone());
        }
        Ok(events)
    }

    pub fn snapshot(&self, run_id: &str) -> StorageResult<RunSnapshot> {
        let run = self
            .connection
            .query_row("SELECT document FROM runs WHERE id = ?1", [run_id], |row| {
                row.get::<usize, String>(0)
            })
            .optional()?
            .map(|document| parse_json(&document))
            .transpose()?;
        let tasks = self.load_tasks(run_id)?;
        let sessions = self.load_sessions(run_id)?;
        let leases = self.load_leases(run_id)?;
        Ok(RunSnapshot {
            run,
            tasks,
            sessions,
            leases,
        })
    }

    pub fn replay_run(&self, run_id: &str) -> StorageResult<RunSnapshot> {
        let events = read_events(&self.connection, run_id)?;
        let mut snapshot = RunSnapshot::default();
        let mut previous_hash: Option<String> = None;
        for (expected_sequence, event) in (1_u64..).zip(events) {
            verify_event(&event, expected_sequence, previous_hash.as_deref())?;
            let projections = event_projections(&event)?;
            snapshot.apply(projections);
            previous_hash = Some(event.event_hash);
        }
        Ok(snapshot)
    }

    fn load_tasks(&self, run_id: &str) -> StorageResult<Vec<Task>> {
        let mut statement = self
            .connection
            .prepare("SELECT document FROM tasks WHERE run_id = ?1 ORDER BY key, id")?;
        let rows = statement.query_map([run_id], |row| row.get::<usize, String>(0))?;
        collect_documents(rows)
    }

    fn load_sessions(&self, run_id: &str) -> StorageResult<Vec<AgentSession>> {
        let mut statement = self.connection.prepare(
            "SELECT session.document FROM agent_sessions session
             JOIN tasks task ON task.id = session.task_id
             WHERE task.run_id = ?1
             ORDER BY session.task_id, session.generation, session.id",
        )?;
        let rows = statement.query_map([run_id], |row| row.get::<usize, String>(0))?;
        collect_documents(rows)
    }

    fn load_leases(&self, run_id: &str) -> StorageResult<Vec<Lease>> {
        let mut statement = self.connection.prepare(
            "SELECT lease.document FROM leases lease
             JOIN tasks task ON task.id = lease.task_id
             WHERE task.run_id = ?1
             ORDER BY lease.task_id, lease.generation, lease.id",
        )?;
        let rows = statement.query_map([run_id], |row| row.get::<usize, String>(0))?;
        collect_documents(rows)
    }
}

fn collect_documents<T: DeserializeOwned, I>(rows: I) -> StorageResult<Vec<T>>
where
    I: Iterator<Item = rusqlite::Result<String>>,
{
    let mut documents = Vec::new();
    for row in rows {
        documents.push(parse_json(&row?)?);
    }
    Ok(documents)
}

fn parse_json<T: DeserializeOwned>(document: &str) -> StorageResult<T> {
    Ok(serde_json::from_str(document)?)
}

fn find_event(connection: &Connection, event_id: &str) -> StorageResult<Option<Event>> {
    connection
        .query_row(
            "SELECT event_json FROM events WHERE event_id = ?1",
            [event_id],
            |row| row.get::<usize, String>(0),
        )
        .optional()?
        .map(|document| parse_json(&document))
        .transpose()
}

fn find_request_event(
    connection: &Connection,
    run_id: &str,
    request_id: &str,
) -> StorageResult<Option<Event>> {
    connection
        .query_row(
            "SELECT event_json FROM events WHERE run_id = ?1 AND request_id = ?2",
            params![run_id, request_id],
            |row| row.get::<usize, String>(0),
        )
        .optional()?
        .map(|document| parse_json(&document))
        .transpose()
}

fn read_events(connection: &Connection, run_id: &str) -> StorageResult<Vec<Event>> {
    let mut statement = connection.prepare(
        "SELECT event_id, run_id, sequence, request_id, event_json FROM events
         ORDER BY run_id, sequence, event_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<usize, String>(0)?,
            row.get::<usize, String>(1)?,
            row.get::<usize, i64>(2)?,
            row.get::<usize, Option<String>>(3)?,
            row.get::<usize, String>(4)?,
        ))
    })?;
    let mut events = Vec::new();
    for row in rows {
        let (stored_id, stored_run, stored_sequence, stored_request, document) = row?;
        let event: Event = parse_json(&document)?;
        if event.event_id != stored_id {
            return Err(StorageError::StoredMetadataMismatch {
                event_id: stored_id,
                field: "event_id",
            });
        }
        if event.run_id != stored_run {
            return Err(StorageError::StoredMetadataMismatch {
                event_id: event.event_id,
                field: "run_id",
            });
        }
        let stored_sequence =
            u64::try_from(stored_sequence).map_err(|_| StorageError::StoredMetadataMismatch {
                event_id: event.event_id.clone(),
                field: "sequence",
            })?;
        if event.sequence != stored_sequence {
            return Err(StorageError::StoredMetadataMismatch {
                event_id: event.event_id,
                field: "sequence",
            });
        }
        if event.request_id != stored_request {
            return Err(StorageError::StoredMetadataMismatch {
                event_id: event.event_id,
                field: "request_id",
            });
        }
        if event.run_id == run_id {
            events.push(event);
        }
    }
    Ok(events)
}

fn verify_event_chain(connection: &Connection, run_id: &str) -> StorageResult<Option<Event>> {
    let events = read_events(connection, run_id)?;
    let mut previous_hash: Option<String> = None;
    let mut last = None;
    for (expected_sequence, event) in (1_u64..).zip(events) {
        verify_event(&event, expected_sequence, previous_hash.as_deref())?;
        let _ = event_projections(&event)?;
        previous_hash = Some(event.event_hash.clone());
        last = Some(event);
    }
    Ok(last)
}

fn verify_event(
    event: &Event,
    expected_sequence: u64,
    previous_hash: Option<&str>,
) -> StorageResult<()> {
    if event.sequence != expected_sequence {
        return Err(StorageError::sequence_gap(
            expected_sequence,
            event.sequence,
        ));
    }
    if event.previous_hash.as_deref() != previous_hash {
        return Err(StorageError::PreviousHashMismatch {
            event_id: event.event_id.clone(),
        });
    }
    if let Err(error) = event.verify(expected_sequence, previous_hash) {
        if error.code() == ErrorCode::SchemaVersionUnsupported {
            return Err(error.into());
        }
        return Err(StorageError::EventHashMismatch {
            event_id: event.event_id.clone(),
        });
    }
    Ok(())
}

fn event_projections(event: &Event) -> StorageResult<ProjectionSet> {
    let projections_value = event.data.get("projections").cloned().ok_or_else(|| {
        StorageError::Migration(format!(
            "event {} has no projection payload",
            event.event_id
        ))
    })?;
    let projections: ProjectionSet = serde_json::from_value(projections_value)?;
    validate_projection_versions(&projections)?;
    Ok(projections)
}

fn validate_projection_versions(projections: &ProjectionSet) -> StorageResult<()> {
    if let Some(run) = &projections.run {
        validate_projection_version(&run.schema_version, "Run.schema_version")?;
    }
    for task in &projections.tasks {
        validate_projection_version(&task.schema_version, "Task.schema_version")?;
    }
    for session in &projections.sessions {
        validate_projection_version(&session.schema_version, "AgentSession.schema_version")?;
    }
    for lease in &projections.leases {
        validate_projection_version(&lease.schema_version, "Lease.schema_version")?;
    }
    Ok(())
}

fn validate_projection_version(version: &str, field: &str) -> StorageResult<()> {
    if version != SCHEMA_VERSION {
        return Err(DomainError::new(
            ErrorCode::SchemaVersionUnsupported,
            format!("{field} {version} is not supported"),
        )
        .into());
    }
    Ok(())
}

fn apply_projections(
    transaction: &Transaction<'_>,
    event: &Event,
    projections: &ProjectionSet,
) -> StorageResult<()> {
    let run_id = event.run_id.as_str();
    let occurred_at = event.occurred_at;
    if let Some(run) = &projections.run {
        if run.id != run_id {
            return Err(
                DomainError::validation("Run projection does not match Event.run_id").into(),
            );
        }
        validate_run_projection(transaction, run_id, run, occurred_at, event)?;
        let document = serde_json::to_string(run)?;
        transaction
            .execute(
                "INSERT INTO runs (id, state, document) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET state = excluded.state, document = excluded.document",
                params![run.id, json_string(&run.state)?, document],
            )
            .map_err(map_projection_error)?;
    }

    let mut claimed_ready_task = false;
    for task in ordered_tasks(&projections.tasks)? {
        if task.run_id != run_id {
            return Err(
                DomainError::validation("Task projection does not match Event.run_id").into(),
            );
        }
        claimed_ready_task |= task.state == TaskState::Leased
            && load_task(transaction, &task.id)?
                .is_some_and(|previous| previous.state == TaskState::Ready);
        validate_task_projection(transaction, run_id, task, occurred_at)?;
        let document = serde_json::to_string(task)?;
        transaction
            .execute(
                "INSERT INTO tasks (id, run_id, key, state, attempt, document)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET run_id = excluded.run_id, key = excluded.key,
                     state = excluded.state, attempt = excluded.attempt, document = excluded.document",
                params![
                    task.id,
                    task.run_id,
                    task.key,
                    json_string(&task.state)?,
                    sql_integer(task.attempt, "Task.attempt")?,
                    document
                ],
            )
            .map_err(map_projection_error)?;
    }

    for session in &projections.sessions {
        validate_session_projection(transaction, run_id, session, occurred_at)?;
        let document = serde_json::to_string(session)?;
        transaction
            .execute(
                "INSERT INTO agent_sessions (id, task_id, generation, state, document)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET task_id = excluded.task_id,
                     generation = excluded.generation, state = excluded.state,
                     document = excluded.document",
                params![
                    session.id,
                    session.task_id,
                    sql_integer(session.generation, "AgentSession.generation")?,
                    json_string(&session.state)?,
                    document
                ],
            )
            .map_err(map_projection_error)?;
    }

    for lease in &projections.leases {
        validate_lease_projection(transaction, run_id, lease, occurred_at)?;
        let document = serde_json::to_string(lease)?;
        transaction
            .execute(
                "INSERT INTO leases (id, task_id, session_id, generation, document)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET task_id = excluded.task_id,
                     session_id = excluded.session_id, generation = excluded.generation,
                     document = excluded.document",
                params![
                    lease.id,
                    lease.task_id,
                    lease.session_id,
                    sql_integer(lease.generation, "Lease.generation")?,
                    document
                ],
            )
            .map_err(map_projection_error)?;
    }
    for task in &projections.tasks {
        validate_task_liveness(transaction, run_id, task, occurred_at)?;
    }
    for session in &projections.sessions {
        if session.state == AgentSessionState::Completed
            && !projections
                .tasks
                .iter()
                .any(|task| task.id == session.task_id && task.state == TaskState::Succeeded)
        {
            return Err(DomainError::new(
                ErrorCode::LeaseLost,
                "AgentSession.completed requires same-event Task success and lease cleanup",
            )
            .into());
        }
    }
    if claimed_ready_task {
        let run = load_run(transaction, run_id)?.ok_or_else(|| {
            DomainError::new(ErrorCode::NotFound, format!("unknown Run.id: {run_id}"))
        })?;
        let active_claims: i64 = transaction.query_row(
            "SELECT COUNT(*) FROM tasks
             WHERE run_id = ?1 AND state IN ('leased', 'running')",
            [run_id],
            |row| row.get(0),
        )?;
        if active_claims > i64::from(run.concurrency_limit) {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "Run.concurrency_limit is exhausted by active task claims",
            )
            .into());
        }
    }
    Ok(())
}

fn load_projection<T: DeserializeOwned>(
    transaction: &Transaction<'_>,
    query: &str,
    id: &str,
) -> StorageResult<Option<T>> {
    transaction
        .query_row(query, [id], |row| row.get::<usize, String>(0))
        .optional()?
        .map(|document| parse_json(&document))
        .transpose()
}

fn load_run(transaction: &Transaction<'_>, run_id: &str) -> StorageResult<Option<Run>> {
    load_projection(
        transaction,
        "SELECT document FROM runs WHERE id = ?1",
        run_id,
    )
}

fn load_task(transaction: &Transaction<'_>, task_id: &str) -> StorageResult<Option<Task>> {
    load_projection(
        transaction,
        "SELECT document FROM tasks WHERE id = ?1",
        task_id,
    )
}

fn load_task_for_run(
    transaction: &Transaction<'_>,
    task_id: &str,
    run_id: &str,
) -> StorageResult<Task> {
    let task = load_task(transaction, task_id)?.ok_or_else(|| {
        DomainError::new(ErrorCode::NotFound, format!("unknown Task.id: {task_id}"))
    })?;
    if task.run_id != run_id {
        return Err(DomainError::new(
            ErrorCode::NotFound,
            format!("Task {task_id} does not belong to Run {run_id}"),
        )
        .into());
    }
    Ok(task)
}

fn load_session(
    transaction: &Transaction<'_>,
    session_id: &str,
) -> StorageResult<Option<AgentSession>> {
    load_projection(
        transaction,
        "SELECT document FROM agent_sessions WHERE id = ?1",
        session_id,
    )
}

fn load_lease(transaction: &Transaction<'_>, lease_id: &str) -> StorageResult<Option<Lease>> {
    load_projection(
        transaction,
        "SELECT document FROM leases WHERE id = ?1",
        lease_id,
    )
}

fn ensure_projection_matches<T: PartialEq>(
    expected: &T,
    actual: &T,
    entity: &str,
) -> StorageResult<()> {
    if expected != actual {
        return Err(DomainError::validation(format!(
            "{entity} projection does not match its validated transition"
        ))
        .into());
    }
    Ok(())
}

fn invalid_transition(message: &str) -> StorageError {
    DomainError::new(ErrorCode::InvalidTransition, message).into()
}

fn validate_run_projection(
    transaction: &Transaction<'_>,
    run_id: &str,
    run: &Run,
    occurred_at: OffsetDateTime,
    event: &Event,
) -> StorageResult<()> {
    let previous = load_run(transaction, &run.id)?;
    if let Some(previous) = previous {
        if previous.id != run.id
            || previous.brief != run.brief
            || previous.repository_path != run.repository_path
            || previous.base_revision != run.base_revision
            || previous.worktree_path != run.worktree_path
            || previous.skill_version_id != run.skill_version_id
            || previous.evaluator_version_id != run.evaluator_version_id
            || previous.concurrency_limit != run.concurrency_limit
            || previous.recovery_budget != run.recovery_budget
            || previous.created_at != run.created_at
        {
            return Err(DomainError::validation("Run immutable fields changed").into());
        }
        if previous == *run {
            return Ok(());
        }
        let mut expected = previous;
        if run.state == RunState::Verifying {
            let candidate = run.candidate_revision.as_deref().ok_or_else(|| {
                DomainError::validation("verifying Run has no candidate revision")
            })?;
            expected.begin_verification(candidate, occurred_at)?;
        } else {
            expected.transition_to(run.state, run.finished_at.unwrap_or(occurred_at))?;
        }
        ensure_projection_matches(&expected, run, "Run")?;
        if run.state == RunState::Completed {
            validate_completed_evidence(event, run)?;
        }
        return Ok(());
    }

    let mut expected = Run::new(
        run.id.clone(),
        run.brief.clone(),
        run.repository_path.clone(),
        run.base_revision.clone(),
        run.concurrency_limit,
        run.recovery_budget,
        run.created_at,
    )?;
    expected.worktree_path = run.worktree_path.clone();
    expected.skill_version_id = run.skill_version_id.clone();
    expected.evaluator_version_id = run.evaluator_version_id.clone();
    match run.state {
        RunState::Pending => {}
        RunState::Admitted => expected.transition_to(RunState::Admitted, occurred_at)?,
        _ => {
            return Err(invalid_transition(
                "initial Run must be pending or admitted",
            ));
        }
    }
    ensure_projection_matches(&expected, run, "Run")?;
    if run.id != run_id {
        return Err(DomainError::validation("Run projection has the wrong run identity").into());
    }
    Ok(())
}

fn validate_completed_evidence(event: &Event, run: &Run) -> StorageResult<()> {
    let candidate = run.candidate_revision.as_deref().ok_or_else(|| {
        DomainError::new(
            ErrorCode::InvalidTransition,
            "completed Run has no candidate",
        )
    })?;
    let evidence = event
        .data
        .get("evidence")
        .and_then(|value| value.as_object());
    let evidence_hash = evidence
        .and_then(|evidence| evidence.get("content_hash"))
        .and_then(|value| value.as_str());
    let event_evidence_hash = event
        .data
        .get("evidence_content_hash")
        .and_then(|value| value.as_str());
    let valid_structure = evidence.is_some_and(|evidence| {
        valid_completed_evidence_v1(evidence, run, candidate)
            || valid_completed_evidence_v2(evidence, run, candidate)
    });
    if event.event_type != "verification.completed"
        || event.candidate_revision.as_deref() != Some(candidate)
        || event_evidence_hash != evidence_hash
        || !valid_structure
    {
        return Err(invalid_transition(
            "Run.completed requires verification.completed with candidate-pinned passed checks, approved review, artifacts, and evidence hash",
        ));
    }
    Ok(())
}

fn valid_completed_evidence_v1(
    evidence: &serde_json::Map<String, Value>,
    run: &Run,
    candidate: &str,
) -> bool {
    let checks = evidence.get("checks").and_then(|value| value.as_array());
    let review = evidence.get("review").and_then(|value| value.as_object());
    evidence
        .get("schema_version")
        .and_then(|value| value.as_str())
        == Some("1.0")
        && evidence.get("run_id").and_then(|value| value.as_str()) == Some(run.id.as_str())
        && evidence
            .get("base_revision")
            .and_then(|value| value.as_str())
            == Some(run.base_revision.as_str())
        && evidence
            .get("candidate_revision")
            .and_then(|value| value.as_str())
            == Some(candidate)
        && evidence
            .get("terminal_state")
            .and_then(|value| value.as_str())
            == Some("completed")
        && evidence
            .get("content_hash")
            .and_then(|value| value.as_str())
            .is_some_and(valid_hash)
        && checks.is_some_and(|checks| {
            !checks.is_empty()
                && checks.iter().all(|check| {
                    check
                        .get("candidate_revision")
                        .and_then(|value| value.as_str())
                        == Some(candidate)
                        && check.get("status").and_then(|value| value.as_str()) == Some("passed")
                })
        })
        && review.is_some_and(|review| {
            review
                .get("candidate_revision")
                .and_then(|value| value.as_str())
                == Some(candidate)
                && review.get("decision").and_then(|value| value.as_str()) == Some("approved")
                && review
                    .get("generation")
                    .and_then(|value| value.as_u64())
                    .is_some_and(|generation| generation > 0)
        })
        && evidence
            .get("artifacts")
            .and_then(|value| value.as_array())
            .is_some_and(|artifacts| !artifacts.is_empty())
}

fn valid_completed_evidence_v2(
    evidence: &serde_json::Map<String, Value>,
    run: &Run,
    candidate: &str,
) -> bool {
    let checks = evidence.get("checks").and_then(|value| value.as_array());
    let reviews = evidence.get("reviews").and_then(|value| value.as_array());
    let candidates = evidence
        .get("candidates")
        .and_then(|value| value.as_array());
    evidence
        .get("schema_version")
        .and_then(|value| value.as_str())
        == Some("2.0")
        && evidence.get("run_id").and_then(|value| value.as_str()) == Some(run.id.as_str())
        && evidence
            .get("base_revision")
            .and_then(|value| value.as_str())
            == Some(run.base_revision.as_str())
        && evidence
            .get("current_candidate")
            .and_then(|value| value.as_str())
            == Some(candidate)
        && evidence
            .get("terminal_state")
            .and_then(|value| value.as_str())
            == Some("completed")
        && evidence
            .get("content_hash")
            .and_then(|value| value.as_str())
            .is_some_and(valid_hash)
        && checks.is_some_and(|checks| {
            !checks.is_empty()
                && checks.iter().all(|check| {
                    check
                        .get("candidate_revision")
                        .and_then(|value| value.as_str())
                        == Some(candidate)
                        && check.get("status").and_then(|value| value.as_str()) == Some("passed")
                })
        })
        && reviews.is_some_and(|reviews| {
            reviews.iter().any(|review| {
                review
                    .get("candidate_revision")
                    .and_then(|value| value.as_str())
                    == Some(candidate)
                    && review.get("decision").and_then(|value| value.as_str()) == Some("approved")
                    && review
                        .get("reviewer_session_id")
                        .and_then(|value| value.as_str())
                        .is_some_and(|identity| !identity.is_empty())
            })
        })
        && candidates.is_some_and(|candidates| {
            candidates.iter().any(|record| {
                record
                    .get("candidate_revision")
                    .and_then(|value| value.as_str())
                    == Some(candidate)
                    && record
                        .get("verification_state")
                        .and_then(|value| value.as_str())
                        == Some("verified")
            })
        })
        && evidence
            .get("artifacts")
            .and_then(|value| value.as_array())
            .is_some_and(|artifacts| !artifacts.is_empty())
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn ordered_tasks(tasks: &[Task]) -> StorageResult<Vec<&Task>> {
    let mut by_key = BTreeMap::new();
    for task in tasks {
        if by_key.insert(task.key.as_str(), task).is_some() {
            return Err(DomainError::new(
                ErrorCode::DuplicateTaskKey,
                format!("duplicate Task.key: {}", task.key),
            )
            .into());
        }
    }

    let mut indegree = BTreeMap::new();
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for task in tasks {
        indegree.insert(task.key.as_str(), 0_usize);
    }
    for task in tasks {
        for dependency in &task.depends_on {
            if by_key.contains_key(dependency.as_str()) {
                *indegree
                    .get_mut(task.key.as_str())
                    .expect("task key exists") += 1;
                dependents
                    .entry(dependency.as_str())
                    .or_default()
                    .push(task.key.as_str());
            }
        }
    }

    let mut ready: BTreeSet<&str> = indegree
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(key, _)| *key)
        .collect();
    let mut ordered = Vec::with_capacity(tasks.len());
    while let Some(key) = ready.pop_first() {
        ordered.push(by_key[key]);
        if let Some(children) = dependents.get(key) {
            for child in children {
                let count = indegree.get_mut(child).expect("task key exists");
                *count -= 1;
                if *count == 0 {
                    ready.insert(child);
                }
            }
        }
    }
    if ordered.len() != tasks.len() {
        return Err(DomainError::new(
            ErrorCode::DependencyCycle,
            "Task projection batch contains a dependency cycle",
        )
        .into());
    }
    Ok(ordered)
}

fn validate_task_projection(
    transaction: &Transaction<'_>,
    run_id: &str,
    task: &Task,
    occurred_at: OffsetDateTime,
) -> StorageResult<()> {
    let previous = load_task(transaction, &task.id)?;
    if let Some(previous) = previous {
        if previous.id != task.id
            || previous.run_id != task.run_id
            || previous.key != task.key
            || previous.description != task.description
            || previous.depends_on != task.depends_on
            || previous.role != task.role
        {
            return Err(DomainError::validation("Task immutable fields changed").into());
        }
        if previous == *task {
            return Ok(());
        }
        let run = load_run(transaction, run_id)?.ok_or_else(|| {
            DomainError::new(ErrorCode::NotFound, format!("unknown Run.id: {run_id}"))
        })?;
        let mut expected = previous.clone();
        match task.state {
            TaskState::Leased => {
                let lease_id = task
                    .lease_id
                    .as_deref()
                    .ok_or_else(|| DomainError::validation("leased Task has no lease ID"))?;
                let session_id = task
                    .claimed_by
                    .as_deref()
                    .ok_or_else(|| DomainError::validation("leased Task has no session ID"))?;
                expected.claim(lease_id, session_id)?;
            }
            TaskState::RetryWait => {
                expected.retry_or_fail(run.recovery_budget)?;
            }
            TaskState::Succeeded => {
                let result_id = task
                    .result_id
                    .as_deref()
                    .ok_or_else(|| DomainError::validation("succeeded Task has no result ID"))?;
                expected.complete(result_id)?;
            }
            TaskState::Failed
                if matches!(previous.state, TaskState::Leased | TaskState::Running)
                    && task.attempt > u64::from(run.recovery_budget) =>
            {
                match expected.retry_or_fail(run.recovery_budget) {
                    Err(error) if error.code() == ErrorCode::RecoveryBudgetExhausted => {}
                    Err(error) => return Err(error.into()),
                    Ok(()) => {
                        return Err(invalid_transition("Task retry budget was not exhausted"));
                    }
                }
            }
            _ => expected.transition_to(task.state)?,
        }
        ensure_projection_matches(&expected, task, "Task")?;
        if task.state == TaskState::Leased
            && let Some(previous_lease_id) = &previous.lease_id
        {
            let previous_lease = load_lease(transaction, previous_lease_id)?.ok_or_else(|| {
                DomainError::new(ErrorCode::LeaseLost, "previous Task lease is missing")
            })?;
            if previous_lease.released_at.is_none() {
                return Err(DomainError::new(
                    ErrorCode::LeaseLost,
                    "a new Task claim requires every earlier lease to be released",
                )
                .into());
            }
        }
        if task.state == TaskState::Succeeded {
            if !matches!(
                run.state,
                RunState::Running | RunState::Paused | RunState::Verifying
            ) {
                return Err(invalid_transition(
                    "Task success is not allowed in the current Run state",
                ));
            }
            ensure_current_result(transaction, &previous, occurred_at)?;
        }
        if task.state == TaskState::Ready {
            ensure_dependencies_ready(transaction, task)?;
        }
        return Ok(());
    }

    let mut expected = Task::new(
        task.id.clone(),
        task.run_id.clone(),
        task.key.clone(),
        task.description.clone(),
        task.depends_on.clone(),
        task.role,
    )?;
    match task.state {
        TaskState::Pending => {}
        TaskState::Ready => expected.transition_to(TaskState::Ready)?,
        _ => return Err(invalid_transition("initial Task must be pending or ready")),
    }
    ensure_projection_matches(&expected, task, "Task")?;
    if task.state == TaskState::Ready {
        ensure_dependencies_ready(transaction, task)?;
    }
    let _ = occurred_at;
    Ok(())
}

fn ensure_dependencies_ready(transaction: &Transaction<'_>, task: &Task) -> StorageResult<()> {
    for dependency in &task.depends_on {
        let dependency_task: Option<Task> = transaction
            .query_row(
                "SELECT document FROM tasks WHERE run_id = ?1 AND key = ?2",
                params![task.run_id, dependency],
                |row| row.get::<usize, String>(0),
            )
            .optional()?
            .map(|document| parse_json(&document))
            .transpose()?;
        let dependency_task = dependency_task.ok_or_else(|| {
            DomainError::new(
                ErrorCode::NotFound,
                format!("Task {} depends on unknown key {dependency}", task.key),
            )
        })?;
        if dependency_task.state != TaskState::Succeeded {
            return Err(invalid_transition(
                "Task cannot become ready until every dependency succeeds",
            ));
        }
    }
    Ok(())
}

fn validate_session_projection(
    transaction: &Transaction<'_>,
    run_id: &str,
    session: &AgentSession,
    occurred_at: OffsetDateTime,
) -> StorageResult<()> {
    let previous = load_session(transaction, &session.id)?;
    let task = load_task_for_run(transaction, &session.task_id, run_id)?;
    if let Some(previous) = previous {
        if previous.id != session.id
            || previous.task_id != session.task_id
            || previous.generation != session.generation
            || previous.role != session.role
            || previous.provider != session.provider
            || previous.model != session.model
            || previous.harness != session.harness
            || previous.process_id != session.process_id
            || previous.started_at != session.started_at
        {
            return Err(DomainError::validation("AgentSession immutable fields changed").into());
        }
        if previous == *session {
            return Ok(());
        }
        let heartbeat_changed = previous.last_heartbeat != session.last_heartbeat;
        let mut expected = previous.clone();
        if previous.state == session.state {
            if !heartbeat_changed {
                return Err(DomainError::validation(
                    "unchanged AgentSession state has an invalid projection mutation",
                )
                .into());
            }
            expected.heartbeat(
                session.generation,
                session.last_heartbeat.unwrap_or(occurred_at),
            )?;
        } else {
            expected.transition_to(session.state, session.ended_at.unwrap_or(occurred_at))?;
        }
        ensure_projection_matches(&expected, session, "AgentSession")?;
        if heartbeat_changed || session.state == AgentSessionState::Active {
            let run = load_run(transaction, run_id)?.ok_or_else(|| {
                DomainError::new(ErrorCode::NotFound, format!("unknown Run.id: {run_id}"))
            })?;
            if !matches!(
                run.state,
                RunState::Running | RunState::Paused | RunState::Verifying
            ) {
                return Err(if heartbeat_changed {
                    DomainError::new(
                        ErrorCode::LeaseLost,
                        "heartbeat is denied after cancellation or terminal completion",
                    )
                    .into()
                } else {
                    invalid_transition("session activation is denied in the current Run state")
                });
            }
        }
        if heartbeat_changed {
            ensure_current_session(&task, session)?;
        }
        return Ok(());
    }

    let mut expected = AgentSession::new(
        session.id.clone(),
        session.task_id.clone(),
        session.generation,
        session.role,
        session.provider.clone(),
        session.model.clone(),
        session.harness.clone(),
        session.started_at,
    )?;
    expected.process_id = session.process_id.clone();
    if session.state != AgentSessionState::Starting {
        return Err(invalid_transition("initial AgentSession must be starting"));
    }
    ensure_projection_matches(&expected, session, "AgentSession")?;
    ensure_current_session(&task, session)?;
    Ok(())
}

fn validate_lease_projection(
    transaction: &Transaction<'_>,
    run_id: &str,
    lease: &Lease,
    occurred_at: OffsetDateTime,
) -> StorageResult<()> {
    let previous = load_lease(transaction, &lease.id)?;
    let task = load_task_for_run(transaction, &lease.task_id, run_id)?;
    if let Some(previous) = previous {
        if previous.id != lease.id
            || previous.task_id != lease.task_id
            || previous.session_id != lease.session_id
            || previous.generation != lease.generation
        {
            return Err(DomainError::validation("Lease immutable fields changed").into());
        }
        if previous == *lease {
            return Ok(());
        }
        let mut expected = previous;
        if let Some(released_at) = lease.released_at {
            let reason = lease
                .release_reason
                .ok_or_else(|| DomainError::validation("released Lease has no release reason"))?;
            expected.release(reason, released_at)?;
            return ensure_projection_matches(&expected, lease, "Lease");
        }
        let session = load_session(transaction, &lease.session_id)?.ok_or_else(|| {
            DomainError::new(
                ErrorCode::NotFound,
                format!("unknown AgentSession.id: {}", lease.session_id),
            )
        })?;
        let run = load_run(transaction, run_id)?.ok_or_else(|| {
            DomainError::new(ErrorCode::NotFound, format!("unknown Run.id: {run_id}"))
        })?;
        if !matches!(
            run.state,
            RunState::Running | RunState::Paused | RunState::Verifying
        ) {
            return Err(DomainError::new(
                ErrorCode::LeaseLost,
                "lease renewal is denied after cancellation or terminal completion",
            )
            .into());
        }
        expected.renew(&session, lease.generation, occurred_at, lease.expires_at)?;
        ensure_projection_matches(&expected, lease, "Lease")?;
        return ensure_current_lease(&task, &session, lease);
    }

    let expected = Lease::new(
        lease.id.clone(),
        lease.task_id.clone(),
        lease.session_id.clone(),
        lease.generation,
        lease.expires_at,
    )?;
    ensure_projection_matches(&expected, lease, "Lease")?;
    if !lease.is_active(occurred_at) {
        return Err(DomainError::new(
            ErrorCode::LeaseLost,
            "an initial Lease must be active at its claim event",
        )
        .into());
    }
    let session = load_session(transaction, &lease.session_id)?.ok_or_else(|| {
        DomainError::new(
            ErrorCode::NotFound,
            format!("unknown AgentSession.id: {}", lease.session_id),
        )
    })?;
    ensure_current_lease(&task, &session, lease)
}

fn load_current_claim(
    transaction: &Transaction<'_>,
    task: &Task,
) -> StorageResult<(AgentSession, Lease)> {
    let session_id = task.claimed_by.as_deref().ok_or_else(|| {
        DomainError::new(
            ErrorCode::LeaseLost,
            "claimed Task has no current AgentSession",
        )
    })?;
    let lease_id = task.lease_id.as_deref().ok_or_else(|| {
        DomainError::new(ErrorCode::LeaseLost, "claimed Task has no current Lease")
    })?;
    let session = load_session(transaction, session_id)?.ok_or_else(|| {
        DomainError::new(
            ErrorCode::LeaseLost,
            "current AgentSession projection is missing",
        )
    })?;
    let lease = load_lease(transaction, lease_id)?.ok_or_else(|| {
        DomainError::new(ErrorCode::LeaseLost, "current Lease projection is missing")
    })?;
    ensure_current_lease(task, &session, &lease)?;
    Ok((session, lease))
}

fn ensure_current_result(
    transaction: &Transaction<'_>,
    task: &Task,
    occurred_at: OffsetDateTime,
) -> StorageResult<()> {
    let (session, lease) = load_current_claim(transaction, task)?;
    if session.state != AgentSessionState::Active || !lease.is_active(occurred_at) {
        return Err(DomainError::new(
            ErrorCode::LeaseLost,
            "only an active current session with an unexpired lease can submit a result",
        )
        .into());
    }
    session.can_submit(session.generation)?;
    Ok(())
}

fn validate_task_liveness(
    transaction: &Transaction<'_>,
    run_id: &str,
    task: &Task,
    occurred_at: OffsetDateTime,
) -> StorageResult<()> {
    let task = load_task_for_run(transaction, &task.id, run_id)?;
    if task.attempt == 0 {
        return Ok(());
    }
    let (session, lease) = load_current_claim(transaction, &task)?;
    if matches!(task.state, TaskState::Leased | TaskState::Running) {
        let run = load_run(transaction, run_id)?.ok_or_else(|| {
            DomainError::new(ErrorCode::NotFound, format!("unknown Run.id: {run_id}"))
        })?;
        let verification_role = matches!(
            task.role,
            sintera_domain::TaskRole::Reviewer | sintera_domain::TaskRole::Evaluator
        );
        let allowed = match task.state {
            TaskState::Leased => {
                run.state == RunState::Running
                    || (run.state == RunState::Verifying && verification_role)
            }
            TaskState::Running => matches!(
                run.state,
                RunState::Running | RunState::Paused | RunState::Verifying
            ),
            _ => unreachable!(),
        };
        if !allowed {
            return Err(invalid_transition(
                "task claim/activation is denied in the current Run state",
            ));
        }
    }
    let valid = match task.state {
        TaskState::Leased => {
            matches!(
                session.state,
                AgentSessionState::Starting | AgentSessionState::Active
            ) && lease.is_active(occurred_at)
        }
        TaskState::Running => {
            matches!(
                session.state,
                AgentSessionState::Active | AgentSessionState::Terminating
            ) && lease.is_active(occurred_at)
        }
        TaskState::Succeeded => {
            session.state == AgentSessionState::Completed
                && lease.release_reason == Some(LeaseReleaseReason::Completed)
                && lease.released_at.is_some()
        }
        TaskState::Ready
        | TaskState::RetryWait
        | TaskState::Blocked
        | TaskState::Failed
        | TaskState::Cancelled => lease.released_at.is_some(),
        TaskState::Pending => false,
    };
    if !valid {
        return Err(DomainError::new(
            ErrorCode::LeaseLost,
            "Task projection has a dangling, expired, or mismatched session/lease",
        )
        .into());
    }
    Ok(())
}

fn ensure_current_session(task: &Task, session: &AgentSession) -> StorageResult<()> {
    if task.attempt != session.generation || task.claimed_by.as_deref() != Some(session.id.as_str())
    {
        return Err(DomainError::new(
            ErrorCode::LeaseLost,
            "AgentSession is not the session claimed by the current Task attempt",
        )
        .into());
    }
    Ok(())
}

fn ensure_current_lease(task: &Task, session: &AgentSession, lease: &Lease) -> StorageResult<()> {
    if task.attempt != lease.generation
        || session.generation != lease.generation
        || session.task_id != lease.task_id
        || session.id != lease.session_id
        || task.lease_id.as_deref() != Some(lease.id.as_str())
        || task.claimed_by.as_deref() != Some(session.id.as_str())
    {
        return Err(DomainError::new(
            ErrorCode::LeaseLost,
            "Lease does not match the current Task and AgentSession generation",
        )
        .into());
    }
    Ok(())
}

fn sql_integer(value: u64, field: &str) -> StorageResult<i64> {
    i64::try_from(value).map_err(|_| {
        DomainError::validation(format!("{field} exceeds SQLite's signed integer range")).into()
    })
}

fn json_string<T: Serialize>(value: &T) -> StorageResult<String> {
    serde_json::to_value(value)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| StorageError::Migration("state did not serialize as a string".to_owned()))
}

fn map_projection_error(error: rusqlite::Error) -> StorageError {
    let message = error.to_string();
    if message.contains("UNIQUE constraint failed: tasks.run_id, tasks.key") {
        return DomainError::new(ErrorCode::DuplicateTaskKey, message).into();
    }
    if message.contains("constraint failed") || message.contains("FOREIGN KEY") {
        return DomainError::validation(message).into();
    }
    StorageError::Sqlite(error)
}
