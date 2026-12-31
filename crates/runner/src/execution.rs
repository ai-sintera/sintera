use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use sha2::{Digest, Sha256};
use sintera_domain::{
    AgentSession, AgentSessionState, DomainError, DomainResult, ErrorCode, Lease,
    LeaseReleaseReason, NewEvent, OffsetDateTime, Run, RunState, Task, TaskGraph, TaskRole,
    TaskState,
};
use sintera_harnesses::{HarnessContext, HarnessOutput, StructuredHarness};
use sintera_providers::{DeterministicProvider, Provider, ProviderMessageRole};
use sintera_skills::{ensure_fixture_baseline, fixture_evaluator_version_id};
use sintera_storage::{ProjectionSet, Store};
use sintera_worktree::{Worktree, WorktreeManager, create_contained_directory, resolve_head};

use crate::redaction::{Redactor, merge_redactions};
use crate::trajectory::{
    CanonicalTrajectory, Redaction, TrajectoryArtifact, TrajectoryMessage, TrajectoryRole,
};

static NEXT_RUN: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct LocalExecutionConfig {
    pub repository: PathBuf,
    pub brief: String,
    pub redactor: Redactor,
    pub heartbeat_interval: Duration,
    pub lease_duration: Duration,
    pub run_id: Option<String>,
}

impl LocalExecutionConfig {
    pub fn new(repository: impl AsRef<Path>, brief: impl Into<String>) -> Self {
        Self {
            repository: repository.as_ref().to_path_buf(),
            brief: brief.into(),
            redactor: Redactor::new(),
            heartbeat_interval: Duration::from_secs(1),
            lease_duration: Duration::from_secs(30),
            run_id: None,
        }
    }

    pub fn with_run_id(mut self, run_id: impl Into<String>) -> Self {
        self.run_id = Some(run_id.into());
        self
    }

    pub fn with_redactor(mut self, redactor: Redactor) -> Self {
        self.redactor = redactor;
        self
    }

    pub fn with_heartbeat(mut self, interval: Duration, lease_duration: Duration) -> Self {
        self.heartbeat_interval = interval;
        self.lease_duration = lease_duration;
        self
    }
}

#[derive(Debug)]
pub struct ExecutionOutcome {
    pub run: Run,
    pub tasks: Vec<Task>,
    pub sessions: Vec<AgentSession>,
    pub leases: Vec<Lease>,
    pub trajectories: Vec<CanonicalTrajectory>,
    pub artifact_paths: Vec<PathBuf>,
    pub worktree_path: PathBuf,
    pub database_path: PathBuf,
}

pub fn execute_local(
    config: LocalExecutionConfig,
    provider: &dyn Provider,
) -> DomainResult<ExecutionOutcome> {
    let redactor = config.redactor.clone();
    execute_inner(config, provider).map_err(|error| redactor.error(error))
}

pub fn execute_deterministic(config: LocalExecutionConfig) -> DomainResult<ExecutionOutcome> {
    execute_local(config, &DeterministicProvider::new())
}

fn execute_inner(
    mut config: LocalExecutionConfig,
    provider: &dyn Provider,
) -> DomainResult<ExecutionOutcome> {
    if config.heartbeat_interval.is_zero() || config.lease_duration.is_zero() {
        return Err(DomainError::validation(
            "heartbeat interval and lease duration must be nonzero",
        ));
    }
    let repository = config.repository.canonicalize().map_err(|_| {
        DomainError::new(
            ErrorCode::NotFound,
            "execution repository does not exist or cannot be canonicalized",
        )
    })?;
    let repository_text = repository
        .to_str()
        .ok_or_else(|| DomainError::validation("repository path must be valid UTF-8"))?;
    reject_secret_identity(&config.redactor, repository_text, "repository path")?;
    let run_id = config.run_id.clone().unwrap_or_else(|| {
        format!(
            "run-{}-{}-{}",
            OffsetDateTime::now_utc().unix_timestamp_nanos(),
            std::process::id(),
            NEXT_RUN.fetch_add(1, Ordering::Relaxed)
        )
    });
    reject_secret_identity(&config.redactor, &run_id, "run identity")?;
    reject_secret_identity(&config.redactor, provider.name(), "provider identity")?;
    reject_secret_identity(&config.redactor, provider.model(), "provider model")?;

    let manager = WorktreeManager::in_repository(&repository)?;
    let repository = manager.repository().to_path_buf();
    let base_revision = resolve_head(&repository)?;
    let worktree_path = manager.path_for(&run_id)?;
    let database_path = repository.join(".sintera/sintera.db");
    let artifact_root = create_contained_directory(
        &repository,
        repository.join(".sintera/artifacts").join(&run_id),
        "artifact root",
    )?;

    let (brief, base_redactions) = config.redactor.redact(&config.brief);
    config.brief = brief;
    let mut runtime = Runtime::new(
        config,
        provider,
        manager,
        base_revision,
        run_id,
        worktree_path,
        database_path,
        artifact_root,
        base_redactions,
    )?;
    runtime.admit()?;
    match runtime
        .manager
        .create(&runtime.run.id, &runtime.run.base_revision)
    {
        Ok(worktree) => runtime.worktree = Some(worktree),
        Err(error) => {
            runtime.fail_without_task()?;
            return Err(error);
        }
    }
    for key in ["plan", "implement", "review"] {
        runtime.execute_task(key)?;
    }
    runtime.outcome()
}

#[derive(Debug)]
struct PendingTrajectory {
    task_id: String,
    task_key: String,
    session_id: String,
    attempt: u64,
    role: TaskRole,
    started_at: OffsetDateTime,
    ended_at: OffsetDateTime,
    output: HarnessOutput,
    redactions: Vec<Redaction>,
}

#[derive(Debug)]
struct PatchArtifact {
    redacted_text: String,
    sha256: String,
}

struct Runtime<'a> {
    config: LocalExecutionConfig,
    provider: &'a dyn Provider,
    manager: WorktreeManager,
    run: Run,
    graph: TaskGraph,
    task_ids: BTreeMap<String, String>,
    store: Store,
    ids: IdGenerator,
    worktree: Option<Worktree>,
    worktree_path: PathBuf,
    database_path: PathBuf,
    artifact_root: PathBuf,
    artifact_paths: Vec<PathBuf>,
    base_redactions: Vec<Redaction>,
    plan_context: String,
    patch: Option<PatchArtifact>,
    pending: Vec<PendingTrajectory>,
    trajectories: Vec<CanonicalTrajectory>,
    last_now: OffsetDateTime,
}

impl<'a> Runtime<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        config: LocalExecutionConfig,
        provider: &'a dyn Provider,
        manager: WorktreeManager,
        base_revision: String,
        run_id: String,
        worktree_path: PathBuf,
        database_path: PathBuf,
        artifact_root: PathBuf,
        base_redactions: Vec<Redaction>,
    ) -> DomainResult<Self> {
        let now = OffsetDateTime::now_utc();
        let repository_path = manager
            .repository()
            .to_str()
            .ok_or_else(|| DomainError::validation("repository path must be UTF-8"))?
            .to_owned();
        let mut run = Run::new(
            &run_id,
            &config.brief,
            repository_path,
            &base_revision,
            1,
            0,
            now,
        )?;
        run.worktree_path = Some(
            worktree_path
                .to_str()
                .ok_or_else(|| DomainError::validation("worktree path must be UTF-8"))?
                .to_owned(),
        );
        let tasks = vec![
            Task::new(
                format!("task-{run_id}-plan"),
                &run_id,
                "plan",
                "Plan the deterministic fixture change",
                vec![],
                TaskRole::Planner,
            )?,
            Task::new(
                format!("task-{run_id}-implement"),
                &run_id,
                "implement",
                "Implement the fixture change in the assigned worktree",
                vec!["plan".to_owned()],
                TaskRole::Worker,
            )?,
            Task::new(
                format!("task-{run_id}-review"),
                &run_id,
                "review",
                "Record reviewer harness output for the pinned candidate",
                vec!["implement".to_owned()],
                TaskRole::Reviewer,
            )?,
        ];
        let task_ids = tasks
            .iter()
            .map(|task| (task.key.clone(), task.id.clone()))
            .collect();
        let graph = TaskGraph::new(tasks)?;
        let mut store = Store::open(&database_path)
            .map_err(|_| execution_error("unable to open the durable local execution store"))?;
        let skill_version = ensure_fixture_baseline(&mut store)
            .map_err(|_| execution_error("unable to register the deterministic skill baseline"))?;
        run.skill_version_id = Some(skill_version.version_id);
        run.evaluator_version_id =
            Some(fixture_evaluator_version_id().map_err(|_| {
                execution_error("unable to pin the deterministic evaluator identity")
            })?);
        Ok(Self {
            config,
            provider,
            manager,
            run,
            graph,
            task_ids,
            store,
            ids: IdGenerator::new(run_id),
            worktree: None,
            worktree_path,
            database_path,
            artifact_root,
            artifact_paths: Vec::new(),
            base_redactions,
            plan_context: String::new(),
            patch: None,
            pending: Vec::new(),
            trajectories: Vec::new(),
            last_now: now,
        })
    }

    fn admit(&mut self) -> DomainResult<()> {
        let now = self.now();
        self.run.transition_to(RunState::Admitted, now)?;
        let mut projections = ProjectionSet::default().with_run(self.run.clone());
        for task_id in self.task_ids.values() {
            projections = projections.with_task(self.graph.task(task_id).unwrap().clone());
        }
        self.append("run.admitted", now, projections)?;
        let now = self.now();
        self.run.transition_to(RunState::Planning, now)?;
        self.append(
            "run.planning",
            now,
            ProjectionSet::default().with_run(self.run.clone()),
        )?;
        let now = self.now();
        self.run.transition_to(RunState::Running, now)?;
        self.append(
            "run.running",
            now,
            ProjectionSet::default().with_run(self.run.clone()),
        )
    }

    fn execute_task(&mut self, key: &str) -> DomainResult<()> {
        let task_id = self.task_ids[key].clone();
        let role = self.graph.task(&task_id).unwrap().role;
        let started = self.now();
        let lease_id = self.next_id("lease");
        let session_id = self.next_id("session");
        let attempt = self.graph.claim_task(&task_id, &lease_id, &session_id)?;
        let mut session = AgentSession::new(
            &session_id,
            &task_id,
            attempt,
            role,
            self.provider.name(),
            self.provider.model(),
            "structured",
            started,
        )?;
        session.process_id = Some(format!(
            "provider:{}:{}:{}",
            self.provider.name(),
            std::process::id(),
            session_id
        ));
        let mut lease = Lease::new(
            &lease_id,
            &task_id,
            &session_id,
            attempt,
            started + time::Duration::try_from(self.config.lease_duration).unwrap(),
        )?;
        self.append(
            "task.leased",
            started,
            self.all_task_projections()
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )?;

        let active_at = self.now();
        self.graph.transition_task(&task_id, TaskState::Running)?;
        session.transition_to(AgentSessionState::Active, active_at)?;
        self.append(
            "session.active",
            active_at,
            self.all_task_projections().with_session(session.clone()),
        )?;
        self.persist_heartbeat(&mut session, &mut lease)?;

        let context = match role {
            TaskRole::Planner => String::new(),
            TaskRole::Worker => self.plan_context.clone(),
            TaskRole::Reviewer => self
                .patch
                .as_ref()
                .map(|patch| patch.redacted_text.clone())
                .unwrap_or_default(),
            TaskRole::Evaluator => {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    "evaluator role is not admitted in T020",
                ));
            }
        };
        let harness_context = HarnessContext {
            run_id: self.run.id.clone(),
            task_id: task_id.clone(),
            session_id: session_id.clone(),
            attempt,
            brief: self.run.brief.clone(),
            base_revision: self.run.base_revision.clone(),
            candidate_revision: self.run.candidate_revision.clone(),
            context,
        };
        let provider = self.provider;
        let worktree_path = self.worktree_path.clone();
        let output = thread::scope(|scope| {
            let handle = scope.spawn(move || {
                StructuredHarness::new(provider).execute(role, harness_context, &worktree_path)
            });
            loop {
                if handle.is_finished() {
                    break;
                }
                thread::sleep(self.config.heartbeat_interval);
                self.persist_heartbeat(&mut session, &mut lease)?;
            }
            handle
                .join()
                .map_err(|_| execution_error("provider execution thread panicked"))?
        });

        let output = match output {
            Ok(output) => output,
            Err(error) => {
                self.fail_task(&task_id, session, lease)?;
                return Err(error);
            }
        };
        if let Err(error) = self.finish_success(key, &task_id, &mut session, &mut lease, output) {
            self.fail_task(&task_id, session, lease)?;
            return Err(error);
        }
        Ok(())
    }

    fn finish_success(
        &mut self,
        key: &str,
        task_id: &str,
        session: &mut AgentSession,
        lease: &mut Lease,
        output: HarnessOutput,
    ) -> DomainResult<()> {
        let ended_at = self.now();
        let mut redactions = Vec::new();
        match session.role {
            TaskRole::Planner => {
                let mut contexts = Vec::new();
                for message in &output.response.messages {
                    let (redacted, _) = self.config.redactor.redact(&message.content);
                    contexts.push(redacted);
                }
                self.plan_context = contexts.join("\n");
            }
            TaskRole::Worker => {
                let worktree = self.worktree.as_ref().unwrap();
                let mut paths = Vec::new();
                for write in &output.response.writes {
                    let (content, records) = self.config.redactor.redact(&write.content);
                    merge_redactions(&mut redactions, records);
                    worktree.write(Path::new(&write.path), &content)?;
                    paths.push(PathBuf::from(&write.path));
                }
                let candidate = worktree.commit(
                    &paths,
                    &format!("Sintera deterministic execution {}", self.run.id),
                )?;
                let patch = worktree.patch_from_base()?;
                let (redacted_text, records) = self.config.redactor.redact(&patch);
                merge_redactions(&mut redactions, records);
                let sha256 = encode_hex(&Sha256::digest(redacted_text.as_bytes()));
                self.write_artifact("patch.diff", redacted_text.as_bytes())?;
                self.patch = Some(PatchArtifact {
                    redacted_text,
                    sha256,
                });
                self.run.begin_verification(&candidate, ended_at)?;
            }
            TaskRole::Reviewer => {}
            TaskRole::Evaluator => {
                return Err(DomainError::new(
                    ErrorCode::PolicyDenied,
                    "evaluator output is not accepted by T020",
                ));
            }
        }
        self.pending.push(PendingTrajectory {
            task_id: task_id.to_owned(),
            task_key: key.to_owned(),
            session_id: session.id.clone(),
            attempt: session.generation,
            role: session.role,
            started_at: session.started_at,
            ended_at,
            output,
            redactions,
        });
        self.persist_ready_trajectories()?;

        let result_id = self.next_id("result");
        self.graph.complete_task(task_id, &result_id)?;
        session.transition_to(AgentSessionState::Completed, ended_at)?;
        lease.release(LeaseReleaseReason::Completed, ended_at)?;
        self.append(
            "task.succeeded",
            ended_at,
            self.all_task_projections()
                .with_run(self.run.clone())
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )?;
        Ok(())
    }

    fn persist_ready_trajectories(&mut self) -> DomainResult<()> {
        if self.run.candidate_revision.is_none() {
            return Ok(());
        }
        let pending = std::mem::take(&mut self.pending);
        for draft in pending {
            let trajectory = self.normalize(draft)?;
            let bytes = serde_json::to_vec_pretty(&trajectory)
                .map_err(|_| DomainError::validation("trajectory JSON serialization failed"))?;
            self.write_artifact(
                &format!(
                    "trajectory-{}.json",
                    trajectory_task_key(&trajectory, &self.task_ids)?
                ),
                &bytes,
            )?;
            self.trajectories.push(trajectory);
        }
        Ok(())
    }

    fn normalize(&self, draft: PendingTrajectory) -> DomainResult<CanonicalTrajectory> {
        let candidate = self.run.candidate_revision.clone().unwrap();
        let patch = self.patch.as_ref().unwrap();
        let mut messages = vec![
            TrajectoryMessage {
                role: TrajectoryRole::System,
                content: format!(
                    "Structured {:?} execution is confined to the assigned worktree.",
                    draft.role
                )
                .to_lowercase(),
                timestamp: draft.started_at,
                tool_call_id: None,
            },
            TrajectoryMessage {
                role: TrajectoryRole::User,
                content: match draft.role {
                    TaskRole::Planner => self.run.brief.clone(),
                    _ => format!(
                        "{}\n\nContext:\n{}",
                        self.run.brief,
                        match draft.role {
                            TaskRole::Worker => &self.plan_context,
                            TaskRole::Reviewer => &patch.redacted_text,
                            _ => unreachable!(),
                        }
                    ),
                },
                timestamp: draft.started_at,
                tool_call_id: None,
            },
        ];
        for message in draft.output.response.messages {
            messages.push(TrajectoryMessage {
                role: match message.role {
                    ProviderMessageRole::Assistant => TrajectoryRole::Assistant,
                    ProviderMessageRole::Tool => TrajectoryRole::Tool,
                },
                content: message.content,
                timestamp: draft.ended_at,
                tool_call_id: message.tool_call_id,
            });
        }
        if let Some(review) = draft.output.response.review {
            messages.push(TrajectoryMessage {
                role: TrajectoryRole::Tool,
                content: format!("{}: {}", review.decision.as_str(), review.summary),
                timestamp: draft.ended_at,
                tool_call_id: Some("review".to_owned()),
            });
        }
        let mut redactions = self.base_redactions.clone();
        merge_redactions(&mut redactions, draft.redactions);
        CanonicalTrajectory {
            schema_version: "1.0".to_owned(),
            id: format!("trajectory-{}-{}", self.run.id, draft.task_key),
            run_id: self.run.id.clone(),
            task_id: draft.task_id,
            session_id: draft.session_id,
            attempt: draft.attempt,
            provider: draft.output.provider,
            model: draft.output.model,
            harness: "structured".to_owned(),
            candidate_revision: candidate,
            started_at: draft.started_at,
            ended_at: draft.ended_at,
            messages,
            artifacts: vec![TrajectoryArtifact {
                path: "patch.diff".to_owned(),
                sha256: patch.sha256.clone(),
            }],
            redactions,
            content_hash: String::new(),
        }
        .normalize(&self.config.redactor)
    }

    fn persist_heartbeat(
        &mut self,
        session: &mut AgentSession,
        lease: &mut Lease,
    ) -> DomainResult<()> {
        let now = self.now();
        session.heartbeat(session.generation, now)?;
        lease.renew(
            session,
            session.generation,
            now,
            now + time::Duration::try_from(self.config.lease_duration).unwrap(),
        )?;
        self.append(
            "session.heartbeat",
            now,
            ProjectionSet::default()
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
    }

    fn fail_without_task(&mut self) -> DomainResult<()> {
        let now = self.now();
        self.run.transition_to(RunState::Failed, now)?;
        self.append(
            "run.execution_failed",
            now,
            ProjectionSet::default().with_run(self.run.clone()),
        )
    }

    fn fail_task(
        &mut self,
        task_id: &str,
        mut session: AgentSession,
        mut lease: Lease,
    ) -> DomainResult<()> {
        let now = self.now();
        self.graph.transition_task(task_id, TaskState::Failed)?;
        session.transition_to(AgentSessionState::Failed, now)?;
        lease.release(LeaseReleaseReason::Failed, now)?;
        self.run.transition_to(RunState::Failed, now)?;
        self.append(
            "run.execution_failed",
            now,
            self.all_task_projections()
                .with_run(self.run.clone())
                .with_session(session)
                .with_lease(lease),
        )
    }

    fn write_artifact(&mut self, name: &str, bytes: &[u8]) -> DomainResult<()> {
        if name.is_empty()
            || !name.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'-' | b'.' | b'_')
            })
        {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "artifact name contains an unapproved character",
            ));
        }
        let path = self.artifact_root.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&path).map_err(|_| {
            DomainError::new(
                ErrorCode::PolicyDenied,
                "artifact target already exists or cannot be opened safely",
            )
        })?;
        file.write_all(bytes)
            .map_err(|_| execution_error("artifact write did not complete"))?;
        self.artifact_paths.push(path);
        Ok(())
    }

    fn all_task_projections(&self) -> ProjectionSet {
        let mut projections = ProjectionSet::default();
        for task_id in self.task_ids.values() {
            projections = projections.with_task(self.graph.task(task_id).unwrap().clone());
        }
        projections
    }

    fn append(
        &mut self,
        event_type: &str,
        occurred_at: OffsetDateTime,
        projections: ProjectionSet,
    ) -> DomainResult<()> {
        let event_id = self.next_id("event");
        let mut event = NewEvent::new(
            &event_id,
            &self.run.id,
            event_type,
            occurred_at,
            "sintera-runner",
            &self.run.base_revision,
        )
        .with_request_id(format!("request-{event_id}"));
        if let Some(candidate) = &self.run.candidate_revision {
            event = event.with_candidate_revision(candidate);
        }
        self.store
            .append_event(event, projections)
            .map_err(|error| {
                if let Some(code) = error.domain_code() {
                    DomainError::new(
                        code,
                        "durable state rejected the local execution transition",
                    )
                } else {
                    execution_error("durable local execution transaction failed")
                }
            })?;
        Ok(())
    }

    fn outcome(self) -> DomainResult<ExecutionOutcome> {
        let snapshot = self
            .store
            .snapshot(&self.run.id)
            .map_err(|_| execution_error("unable to load the completed execution projection"))?;
        Ok(ExecutionOutcome {
            run: snapshot.run.unwrap(),
            tasks: snapshot.tasks,
            sessions: snapshot.sessions,
            leases: snapshot.leases,
            trajectories: self.trajectories,
            artifact_paths: self.artifact_paths,
            worktree_path: self.worktree_path,
            database_path: self.database_path,
        })
    }

    fn now(&mut self) -> OffsetDateTime {
        let now = OffsetDateTime::now_utc();
        if now > self.last_now {
            self.last_now = now;
        }
        self.last_now
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.ids.next(prefix)
    }
}

#[derive(Debug)]
struct IdGenerator {
    run_id: String,
    next: u64,
}

impl IdGenerator {
    fn new(run_id: String) -> Self {
        Self { run_id, next: 0 }
    }

    fn next(&mut self, prefix: &str) -> String {
        self.next += 1;
        format!("{prefix}-{}-{}", self.run_id, self.next)
    }
}

fn trajectory_task_key(
    trajectory: &CanonicalTrajectory,
    task_ids: &BTreeMap<String, String>,
) -> DomainResult<String> {
    task_ids
        .iter()
        .find(|(_, task_id)| **task_id == trajectory.task_id)
        .map(|(key, _)| key.clone())
        .ok_or_else(|| execution_error("trajectory task identity is not in the admitted graph"))
}

fn reject_secret_identity(redactor: &Redactor, value: &str, field: &str) -> DomainResult<()> {
    let (redacted, _) = redactor.redact(value);
    if redacted != value {
        return Err(DomainError::new(
            ErrorCode::PolicyDenied,
            format!("{field} contains credential material and cannot be persisted or logged"),
        ));
    }
    Ok(())
}

fn execution_error(message: &str) -> DomainError {
    DomainError::new(ErrorCode::ExecutionFailed, message)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}
