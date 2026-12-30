use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::{DomainError, DomainResult, ErrorCode, require_nonempty, validate_revision};

pub const SCHEMA_VERSION: &str = "1.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Pending,
    Admitted,
    Planning,
    Running,
    Paused,
    Verifying,
    Cancelling,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub schema_version: String,
    pub id: String,
    pub brief: String,
    pub repository_path: String,
    pub base_revision: String,
    pub candidate_revision: Option<String>,
    pub worktree_path: Option<String>,
    pub skill_version_id: Option<String>,
    pub evaluator_version_id: Option<String>,
    pub state: RunState,
    pub concurrency_limit: u32,
    pub recovery_budget: u32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
}

impl Run {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        brief: impl Into<String>,
        repository_path: impl Into<String>,
        base_revision: impl Into<String>,
        concurrency_limit: u32,
        recovery_budget: u32,
        created_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let id = id.into();
        let brief = brief.into();
        let repository_path = repository_path.into();
        let base_revision = base_revision.into();
        require_nonempty(&id, "Run.id")?;
        require_nonempty(&brief, "Run.brief")?;
        require_nonempty(&repository_path, "Run.repository_path")?;
        validate_revision(&base_revision, "Run.base_revision")?;
        if concurrency_limit == 0 {
            return Err(DomainError::validation(
                "Run.concurrency_limit must be at least one",
            ));
        }
        Ok(Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            id,
            brief,
            repository_path,
            base_revision,
            candidate_revision: None,
            worktree_path: None,
            skill_version_id: None,
            evaluator_version_id: None,
            state: RunState::Pending,
            concurrency_limit,
            recovery_budget,
            created_at,
            finished_at: None,
        })
    }

    pub fn transition_to(&mut self, next: RunState, at: OffsetDateTime) -> DomainResult<()> {
        if next == RunState::Verifying {
            return Err(DomainError::invalid_transition(
                "entering verifying requires Run.begin_verification with a candidate revision",
            ));
        }
        if !run_edge_allowed(self.state, next) {
            return Err(DomainError::invalid_transition(format!(
                "Run.state cannot change from {:?} to {next:?}",
                self.state
            )));
        }
        self.state = next;
        if matches!(
            next,
            RunState::Completed | RunState::Failed | RunState::Cancelled
        ) {
            self.finished_at = Some(at);
        }
        Ok(())
    }

    pub fn begin_verification(
        &mut self,
        candidate_revision: &str,
        at: OffsetDateTime,
    ) -> DomainResult<()> {
        validate_revision(candidate_revision, "Run.candidate_revision")?;
        if self
            .candidate_revision
            .as_deref()
            .is_some_and(|existing| existing != candidate_revision)
        {
            return Err(DomainError::new(
                ErrorCode::CandidateRevisionMismatch,
                "Run.candidate_revision is immutable after it is pinned",
            ));
        }
        if self.state != RunState::Running {
            return Err(DomainError::invalid_transition(format!(
                "Run.state cannot change from {:?} to Verifying",
                self.state
            )));
        }
        if at < self.created_at {
            return Err(DomainError::validation(
                "verification cannot begin before Run.created_at",
            ));
        }
        self.candidate_revision = Some(candidate_revision.to_owned());
        self.state = RunState::Verifying;
        Ok(())
    }
}

fn run_edge_allowed(from: RunState, to: RunState) -> bool {
    use RunState::{
        Admitted, Cancelled, Cancelling, Completed, Failed, Paused, Pending, Planning, Running,
        Verifying,
    };
    matches!(
        (from, to),
        (Pending, Admitted | Cancelled | Failed)
            | (Admitted, Planning | Cancelled | Failed)
            | (Planning, Running | Cancelled | Failed)
            | (Running, Paused | Cancelling | Failed)
            | (Paused, Running | Cancelling | Failed)
            | (Verifying, Completed | Failed | Cancelling)
            | (Cancelling, Cancelled | Failed)
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskRole {
    Planner,
    Worker,
    Reviewer,
    Evaluator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Pending,
    Ready,
    Leased,
    Running,
    RetryWait,
    Succeeded,
    Failed,
    Blocked,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub schema_version: String,
    pub id: String,
    pub run_id: String,
    pub key: String,
    pub description: String,
    pub depends_on: Vec<String>,
    pub role: TaskRole,
    pub state: TaskState,
    pub attempt: u64,
    pub lease_id: Option<String>,
    pub claimed_by: Option<String>,
    pub result_id: Option<String>,
}

impl Task {
    pub fn new(
        id: impl Into<String>,
        run_id: impl Into<String>,
        key: impl Into<String>,
        description: impl Into<String>,
        mut depends_on: Vec<String>,
        role: TaskRole,
    ) -> DomainResult<Self> {
        let id = id.into();
        let run_id = run_id.into();
        let key = key.into();
        let description = description.into();
        require_nonempty(&id, "Task.id")?;
        require_nonempty(&run_id, "Task.run_id")?;
        require_nonempty(&description, "Task.description")?;
        validate_task_key(&key, "Task.key")?;
        for dependency in &depends_on {
            validate_task_key(dependency, "Task.depends_on")?;
        }
        let mut unique = depends_on.clone();
        unique.sort();
        unique.dedup();
        if unique.len() != depends_on.len() {
            return Err(DomainError::validation(
                "Task.depends_on must contain unique dependency keys",
            ));
        }
        depends_on.sort();
        Ok(Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            id,
            run_id,
            key,
            description,
            depends_on,
            role,
            state: TaskState::Pending,
            attempt: 0,
            lease_id: None,
            claimed_by: None,
            result_id: None,
        })
    }

    pub fn transition_to(&mut self, next: TaskState) -> DomainResult<()> {
        if matches!(
            next,
            TaskState::Leased | TaskState::RetryWait | TaskState::Succeeded
        ) {
            return Err(DomainError::invalid_transition(
                "Task leased, retry_wait, and succeeded states require their guarded operations",
            ));
        }
        if !task_edge_allowed(self.state, next) {
            return Err(DomainError::invalid_transition(format!(
                "Task.state cannot change from {:?} to {next:?}",
                self.state
            )));
        }
        self.state = next;
        Ok(())
    }

    pub fn claim(&mut self, lease_id: &str, session_id: &str) -> DomainResult<u64> {
        if self.state != TaskState::Ready {
            return Err(DomainError::invalid_transition(format!(
                "Task.state cannot change from {:?} to Leased",
                self.state
            )));
        }
        require_nonempty(lease_id, "Task.lease_id")?;
        require_nonempty(session_id, "Task.claimed_by")?;
        self.attempt = self.attempt.checked_add(1).ok_or_else(|| {
            DomainError::new(
                ErrorCode::RecoveryBudgetExhausted,
                "Task.attempt overflowed",
            )
        })?;
        self.lease_id = Some(lease_id.to_owned());
        self.claimed_by = Some(session_id.to_owned());
        self.state = TaskState::Leased;
        Ok(self.attempt)
    }

    pub fn retry_or_fail(&mut self, recovery_budget: u32) -> DomainResult<()> {
        if !matches!(self.state, TaskState::Leased | TaskState::Running) {
            return Err(DomainError::invalid_transition(format!(
                "Task.state cannot change from {:?} to RetryWait",
                self.state
            )));
        }
        if self.attempt > u64::from(recovery_budget) {
            self.state = TaskState::Failed;
            return Err(DomainError::new(
                ErrorCode::RecoveryBudgetExhausted,
                "another Task retry would exceed the Run recovery budget",
            ));
        }
        self.state = TaskState::RetryWait;
        Ok(())
    }

    pub fn complete(&mut self, result_id: &str) -> DomainResult<()> {
        if self.state != TaskState::Running {
            return Err(DomainError::invalid_transition(format!(
                "Task.state cannot change from {:?} to Succeeded",
                self.state
            )));
        }
        require_nonempty(result_id, "Task.result_id")?;
        self.result_id = Some(result_id.to_owned());
        self.state = TaskState::Succeeded;
        Ok(())
    }
}

fn validate_task_key(value: &str, field: &str) -> DomainResult<()> {
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return Err(DomainError::validation(format!(
            "{field} must not be empty"
        )));
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit())
        || !bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-')
        })
    {
        return Err(DomainError::validation(format!(
            "{field} does not match the versioned task-key pattern"
        )));
    }
    Ok(())
}

fn task_edge_allowed(from: TaskState, to: TaskState) -> bool {
    use TaskState::{Blocked, Cancelled, Failed, Pending, Ready, Running};
    matches!(
        (from, to),
        (Pending, Ready | Blocked | Cancelled | Failed)
            | (Ready, Blocked | Cancelled)
            | (Running, Blocked | Cancelled | Failed)
            | (TaskState::RetryWait, Ready | Failed | Cancelled)
            | (Blocked, Ready | Failed | Cancelled)
            | (TaskState::Leased, Running | Cancelled | Failed)
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSessionState {
    Starting,
    Active,
    Stale,
    Terminating,
    Completed,
    Failed,
    Retired,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSession {
    pub schema_version: String,
    pub id: String,
    pub task_id: String,
    pub generation: u64,
    pub role: TaskRole,
    pub provider: String,
    pub model: String,
    pub harness: String,
    pub process_id: Option<String>,
    pub state: AgentSessionState,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_heartbeat: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub ended_at: Option<OffsetDateTime>,
}

impl AgentSession {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        task_id: impl Into<String>,
        generation: u64,
        role: TaskRole,
        provider: impl Into<String>,
        model: impl Into<String>,
        harness: impl Into<String>,
        started_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let id = id.into();
        let task_id = task_id.into();
        let provider = provider.into();
        let model = model.into();
        let harness = harness.into();
        require_nonempty(&id, "AgentSession.id")?;
        require_nonempty(&task_id, "AgentSession.task_id")?;
        require_nonempty(&provider, "AgentSession.provider")?;
        require_nonempty(&model, "AgentSession.model")?;
        require_nonempty(&harness, "AgentSession.harness")?;
        if generation == 0 {
            return Err(DomainError::validation(
                "AgentSession.generation must be at least one",
            ));
        }
        Ok(Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            id,
            task_id,
            generation,
            role,
            provider,
            model,
            harness,
            process_id: None,
            state: AgentSessionState::Starting,
            started_at,
            last_heartbeat: None,
            ended_at: None,
        })
    }

    pub fn transition_to(
        &mut self,
        next: AgentSessionState,
        at: OffsetDateTime,
    ) -> DomainResult<()> {
        if !session_edge_allowed(self.state, next) {
            return Err(DomainError::invalid_transition(format!(
                "AgentSession.state cannot change from {:?} to {next:?}",
                self.state
            )));
        }
        self.state = next;
        if matches!(
            next,
            AgentSessionState::Completed | AgentSessionState::Failed | AgentSessionState::Retired
        ) {
            self.ended_at = Some(at);
        }
        Ok(())
    }

    pub fn heartbeat(&mut self, generation: u64, at: OffsetDateTime) -> DomainResult<()> {
        self.can_submit(generation)?;
        if self.last_heartbeat.is_some_and(|previous| at < previous) {
            return Err(DomainError::validation(
                "AgentSession.last_heartbeat cannot move backwards",
            ));
        }
        self.last_heartbeat = Some(at);
        Ok(())
    }

    pub fn can_submit(&self, generation: u64) -> DomainResult<()> {
        if generation != self.generation {
            return Err(DomainError::new(
                ErrorCode::LeaseLost,
                "AgentSession.generation is no longer current",
            ));
        }
        if self.state != AgentSessionState::Active {
            return Err(DomainError::invalid_transition(
                "only an active AgentSession can heartbeat or submit output",
            ));
        }
        Ok(())
    }
}

fn session_edge_allowed(from: AgentSessionState, to: AgentSessionState) -> bool {
    use AgentSessionState::{Active, Completed, Failed, Retired, Stale, Starting, Terminating};
    matches!(
        (from, to),
        (Starting, Active | Failed | Stale)
            | (Active, Completed | Stale | Terminating | Failed)
            | (Stale, Retired)
            | (Terminating, Retired | Completed)
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaseReleaseReason {
    Completed,
    Cancelled,
    Stale,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lease {
    pub schema_version: String,
    pub id: String,
    pub task_id: String,
    pub session_id: String,
    pub generation: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub released_at: Option<OffsetDateTime>,
    pub release_reason: Option<LeaseReleaseReason>,
}

impl Lease {
    pub fn new(
        id: impl Into<String>,
        task_id: impl Into<String>,
        session_id: impl Into<String>,
        generation: u64,
        expires_at: OffsetDateTime,
    ) -> DomainResult<Self> {
        let id = id.into();
        let task_id = task_id.into();
        let session_id = session_id.into();
        require_nonempty(&id, "Lease.id")?;
        require_nonempty(&task_id, "Lease.task_id")?;
        require_nonempty(&session_id, "Lease.session_id")?;
        if generation == 0 {
            return Err(DomainError::validation(
                "Lease.generation must be at least one",
            ));
        }
        Ok(Self {
            schema_version: SCHEMA_VERSION.to_owned(),
            id,
            task_id,
            session_id,
            generation,
            expires_at,
            released_at: None,
            release_reason: None,
        })
    }

    pub fn is_active(&self, now: OffsetDateTime) -> bool {
        self.released_at.is_none() && self.expires_at > now
    }

    pub fn renew(
        &mut self,
        session: &AgentSession,
        generation: u64,
        now: OffsetDateTime,
        new_expires_at: OffsetDateTime,
    ) -> DomainResult<()> {
        if generation != self.generation
            || session.id != self.session_id
            || session.task_id != self.task_id
        {
            return Err(DomainError::new(
                ErrorCode::LeaseLost,
                "Lease.generation or session identity is no longer current",
            ));
        }
        session.can_submit(generation)?;
        if !self.is_active(now) {
            return Err(DomainError::new(
                ErrorCode::LeaseLost,
                "an expired or released Lease cannot be renewed",
            ));
        }
        if new_expires_at <= now {
            return Err(DomainError::validation(
                "Lease.expires_at must be later than the heartbeat time",
            ));
        }
        self.expires_at = new_expires_at;
        Ok(())
    }

    pub fn release(
        &mut self,
        reason: LeaseReleaseReason,
        released_at: OffsetDateTime,
    ) -> DomainResult<()> {
        if self.released_at.is_some() {
            return Err(DomainError::invalid_transition(
                "Lease has already been released",
            ));
        }
        self.released_at = Some(released_at);
        self.release_reason = Some(reason);
        Ok(())
    }
}
