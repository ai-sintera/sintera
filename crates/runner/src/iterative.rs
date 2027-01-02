use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_domain::{
    AgentSession, AgentSessionState, DomainError, DomainResult, ErrorCode as DomainErrorCode,
    Event, Lease, LeaseReleaseReason, NewEvent, OffsetDateTime, Run, RunState, Task, TaskGraph,
    TaskRole, TaskState,
};
use sintera_evaluator::{
    ArtifactHash, CandidateRecordV2, CandidateVerificationState, EvidenceUsageStatus,
    EvidenceUsageV2, PartialEvidenceRequest, ReviewDecision, ReviewRecordV2, TrajectoryReferenceV2,
    prepare_partial_evidence,
};
use sintera_harnesses::{
    ContentSanitizer, IterativeContext, IterativeEvent, IterativeFailure, IterativeHarness,
    IterativeRedaction, IterativeReviewDecision, IterativeRoleOutput, SanitizedContent,
};
use sintera_model_gateway::{
    DisclosureGrant, ErrorCode, ExecutionPolicy, ModelError, ModelGateway, ModelRole, ModelUsage,
    ProviderProfile, RunConfiguration, UsageStatus,
};
use sintera_storage::{ProjectionSet, StorageError, Store};
use sintera_tools::{AuditSink, CancellationToken, ToolGateway};
use sintera_worktree::{Worktree, WorktreeManager, create_contained_directory, resolve_head};

pub use sintera_harnesses::IterativeLimits;

use crate::Redactor;
use crate::redaction::merge_redactions;
use crate::trajectory::{
    CanonicalTrajectoryV2, Redaction, TrajectoryArtifact, TrajectoryMessageV2, TrajectoryRoundV2,
};

#[derive(Debug, Clone)]
pub struct IterativeExecutionConfig {
    pub repository: PathBuf,
    pub brief: String,
    pub redactor: Redactor,
    pub heartbeat_interval: Duration,
    pub lease_duration: Duration,
    pub configuration: RunConfiguration,
    pub disclosure_grant: DisclosureGrant,
    pub execution_policy: ExecutionPolicy,
    pub limits: IterativeLimits,
    pub cancellation: CancellationToken,
}

impl IterativeExecutionConfig {
    pub fn new(
        repository: impl AsRef<Path>,
        brief: impl Into<String>,
        configuration: RunConfiguration,
        disclosure_grant: DisclosureGrant,
        execution_policy: ExecutionPolicy,
    ) -> Self {
        Self {
            repository: repository.as_ref().to_path_buf(),
            brief: brief.into(),
            redactor: Redactor::new(),
            heartbeat_interval: Duration::from_secs(1),
            lease_duration: Duration::from_secs(30),
            configuration,
            disclosure_grant,
            execution_policy,
            limits: IterativeLimits::default(),
            cancellation: CancellationToken::new(),
        }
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

    pub fn with_limits(mut self, limits: IterativeLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn with_cancellation(mut self, cancellation: CancellationToken) -> Self {
        self.cancellation = cancellation;
        self
    }
}

#[derive(Debug)]
pub struct IterativeExecutionOutcome {
    pub run: Run,
    pub tasks: Vec<Task>,
    pub sessions: Vec<AgentSession>,
    pub leases: Vec<Lease>,
    pub trajectories: Vec<CanonicalTrajectoryV2>,
    pub artifact_paths: Vec<PathBuf>,
    pub worktree_path: PathBuf,
    pub database_path: PathBuf,
    pub candidate: CandidateRecordV2,
    pub review: ReviewRecordV2,
    pub model_usage: EvidenceUsageV2,
    pub artifacts: Vec<ArtifactHash>,
}

impl sintera_evaluator::DiagnosticSanitizer for Redactor {
    fn sanitize(&self, input: &str) -> String {
        self.redact(input).0
    }
}

impl ContentSanitizer for Redactor {
    fn sanitize(&self, content: &str) -> SanitizedContent {
        let (content, redactions) = self.redact(content);
        SanitizedContent {
            content,
            redactions: redactions
                .into_iter()
                .map(|record| IterativeRedaction {
                    rule: record.rule,
                    count: record.count,
                })
                .collect(),
        }
    }
}

pub fn execute_iterative(
    config: IterativeExecutionConfig,
    gateway: &mut ModelGateway,
) -> Result<IterativeExecutionOutcome, ModelError> {
    let redactor = config.redactor.clone();
    execute_inner(config, gateway).map_err(|error| {
        let (message, _) = redactor.redact(error.message());
        ModelError::new(error.code(), message)
    })
}

fn execute_inner(
    mut config: IterativeExecutionConfig,
    gateway: &mut ModelGateway,
) -> Result<IterativeExecutionOutcome, ModelError> {
    config.limits.validate()?;
    validate_documents(&config, gateway.profile())?;
    if config.heartbeat_interval.is_zero() || config.lease_duration.is_zero() {
        return Err(ModelError::validation(
            "heartbeat interval and lease duration must be nonzero",
        ));
    }
    if config.brief.trim().is_empty() {
        return Err(ModelError::validation("iterative brief must be nonempty"));
    }
    let repository = config.repository.canonicalize().map_err(|_| {
        ModelError::new(
            ErrorCode::ExecutionFailed,
            "execution repository does not exist or cannot be canonicalized",
        )
    })?;
    let repository_text = repository
        .to_str()
        .ok_or_else(|| ModelError::validation("repository path must be valid UTF-8"))?;
    reject_secret_identity(&config.redactor, repository_text, "repository path")?;
    reject_secret_identity(
        &config.redactor,
        &config.configuration.run_id,
        "run identity",
    )?;
    reject_secret_identity(
        &config.redactor,
        &gateway.profile().provider,
        "provider identity",
    )?;
    reject_secret_identity(&config.redactor, &gateway.profile().model, "provider model")?;
    let manager = WorktreeManager::in_repository(&repository).map_err(map_domain_error)?;
    let repository = manager.repository().to_path_buf();
    let base_revision = resolve_head(&repository).map_err(map_domain_error)?;
    let run_id = config.configuration.run_id.clone();
    let worktree_path = manager.path_for(&run_id).map_err(map_domain_error)?;
    let database_path = repository.join(".sintera/sintera.db");
    let artifact_root = create_contained_directory(
        &repository,
        repository.join(".sintera/artifacts").join(&run_id),
        "artifact root",
    )
    .map_err(map_domain_error)?;
    let (brief, base_redactions) = config.redactor.redact(&config.brief);
    config.brief = brief;
    config.limits.max_elapsed = config.limits.max_elapsed.min(Duration::from_secs(
        config.configuration.budgets.max_elapsed_seconds,
    ));
    config.limits.max_output_tokens_per_call = config
        .limits
        .max_output_tokens_per_call
        .min(gateway.profile().max_output_tokens)
        .min(config.configuration.budgets.max_output_tokens);

    let provider = gateway.profile().provider.clone();
    let model = gateway.profile().model.clone();
    let redactor = config.redactor.clone();
    let cancellation = config.cancellation.clone();
    let limits = config.limits.clone();
    let mut runtime = RealRuntime::new(
        config,
        manager,
        base_revision,
        worktree_path,
        database_path,
        artifact_root,
        base_redactions,
        provider,
        model,
    )?;
    runtime.admit()?;
    let worktree = match runtime
        .manager
        .create(&runtime.run.id, &runtime.run.base_revision)
    {
        Ok(worktree) => worktree,
        Err(error) => {
            runtime.fail_without_task()?;
            return Err(map_domain_error(error));
        }
    };
    runtime.worktree = Some(worktree.clone());
    let audit = Arc::new(
        DurableAudit::open(&runtime.database_path, redactor.clone()).inspect_err(|_| {
            let _ = runtime.fail_without_task();
        })?,
    );
    let tools = match ToolGateway::new(worktree, runtime.config.execution_policy.clone(), audit) {
        Ok(tools) => tools,
        Err(error) => {
            runtime.fail_without_task()?;
            return Err(map_tool_error(error));
        }
    };
    let mut harness = match IterativeHarness::new(gateway, &tools, &redactor, &cancellation, limits)
    {
        Ok(harness) => harness,
        Err(error) => {
            runtime.fail_without_task()?;
            return Err(error);
        }
    };
    for key in ["plan", "implement", "review"] {
        runtime.execute_task(key, &mut harness)?;
    }
    runtime.outcome()
}

fn validate_documents(
    config: &IterativeExecutionConfig,
    profile: &ProviderProfile,
) -> Result<(), ModelError> {
    config.configuration.validate()?;
    config.disclosure_grant.validate()?;
    config
        .execution_policy
        .validate()
        .map_err(map_domain_error)?;
    if config.configuration.provider_profile_id != profile.id
        || config.configuration.provider_profile_hash != profile.content_hash
        || config.configuration.execution_policy_hash != config.execution_policy.content_hash
        || config.configuration.disclosure_grant_hash != config.disclosure_grant.content_hash
        || config.configuration.retention != config.execution_policy.retention
    {
        return Err(ModelError::validation(
            "iterative execution documents do not match their admitted identities",
        ));
    }
    Ok(())
}

struct DurableAudit {
    store: Mutex<Store>,
    redactor: Redactor,
}

impl DurableAudit {
    fn open(path: &Path, redactor: Redactor) -> Result<Self, ModelError> {
        Ok(Self {
            store: Mutex::new(Store::open(path).map_err(map_storage_error)?),
            redactor,
        })
    }

    fn sanitize_value(&self, value: &Value) -> Value {
        match value {
            Value::String(content) => Value::String(self.redactor.redact(content).0),
            Value::Array(values) => Value::Array(
                values
                    .iter()
                    .map(|value| self.sanitize_value(value))
                    .collect(),
            ),
            Value::Object(values) => Value::Object(
                values
                    .iter()
                    .map(|(key, value)| (key.clone(), self.sanitize_value(value)))
                    .collect(),
            ),
            _ => value.clone(),
        }
    }
}

impl AuditSink for DurableAudit {
    fn record(&self, mut event: NewEvent) -> DomainResult<Event> {
        // Tool call IDs are not unique across evaluated/intent/completed events. Use the unique event
        // identity for storage idempotency while retaining the canonical call ID in redacted data.
        event.request_id = Some(event.event_id.clone());
        event.data = self.sanitize_value(&event.data);
        let mut store = self.store.lock().map_err(|_| {
            DomainError::new(
                DomainErrorCode::ExecutionFailed,
                "durable tool audit lock is poisoned",
            )
        })?;
        store
            .append_event(event, ProjectionSet::default())
            .map_err(|error| match error {
                StorageError::Domain(error) => error,
                _ => DomainError::new(
                    DomainErrorCode::ExecutionFailed,
                    "durable native tool audit transaction failed",
                ),
            })
    }
}

struct PatchArtifact {
    sha256: String,
}

struct RealRuntime {
    config: IterativeExecutionConfig,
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
    plan_context: Option<String>,
    patch: Option<PatchArtifact>,
    trajectories: Vec<CanonicalTrajectoryV2>,
    candidate: Option<CandidateRecordV2>,
    review: Option<ReviewRecordV2>,
    usage: Vec<ModelUsage>,
    provider: String,
    model: String,
    last_now: OffsetDateTime,
}

impl RealRuntime {
    #[allow(clippy::too_many_arguments)]
    fn new(
        config: IterativeExecutionConfig,
        manager: WorktreeManager,
        base_revision: String,
        worktree_path: PathBuf,
        database_path: PathBuf,
        artifact_root: PathBuf,
        base_redactions: Vec<Redaction>,
        provider: String,
        model: String,
    ) -> Result<Self, ModelError> {
        let now = OffsetDateTime::now_utc();
        let run_id = config.configuration.run_id.clone();
        let repository_path = manager
            .repository()
            .to_str()
            .ok_or_else(|| ModelError::validation("repository path must be UTF-8"))?
            .to_owned();
        let mut run = Run::new(
            &run_id,
            &config.brief,
            repository_path,
            &base_revision,
            1,
            0,
            now,
        )
        .map_err(map_domain_error)?;
        run.worktree_path = Some(
            worktree_path
                .to_str()
                .ok_or_else(|| ModelError::validation("worktree path must be UTF-8"))?
                .to_owned(),
        );
        if config.configuration.evaluator_packs.is_empty() {
            return Err(ModelError::validation(
                "at least one trusted evaluator pack must be pinned",
            ));
        }
        run.evaluator_version_id = Some(
            config
                .configuration
                .evaluator_packs
                .iter()
                .map(|pack| format!("{}@{}:{}", pack.id, pack.version, pack.content_hash))
                .collect::<Vec<_>>()
                .join(","),
        );
        let tasks = vec![
            Task::new(
                format!("task-{run_id}-plan"),
                &run_id,
                "plan",
                "Build a repository-grounded implementation plan",
                vec![],
                TaskRole::Planner,
            ),
            Task::new(
                format!("task-{run_id}-implement"),
                &run_id,
                "implement",
                "Implement the operator brief through native tools",
                vec!["plan".to_owned()],
                TaskRole::Worker,
            ),
            Task::new(
                format!("task-{run_id}-review"),
                &run_id,
                "review",
                "Independently review the exact pinned candidate",
                vec!["implement".to_owned()],
                TaskRole::Reviewer,
            ),
        ];
        let tasks = tasks
            .into_iter()
            .collect::<DomainResult<Vec<_>>>()
            .map_err(map_domain_error)?;
        let task_ids = tasks
            .iter()
            .map(|task| (task.key.clone(), task.id.clone()))
            .collect();
        let graph = TaskGraph::new(tasks).map_err(map_domain_error)?;
        let store = Store::open(&database_path).map_err(map_storage_error)?;
        Ok(Self {
            config,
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
            plan_context: None,
            patch: None,
            trajectories: Vec::new(),
            candidate: None,
            review: None,
            usage: Vec::new(),
            provider,
            model,
            last_now: now,
        })
    }

    fn admit(&mut self) -> Result<(), ModelError> {
        let now = self.now();
        self.run
            .transition_to(RunState::Admitted, now)
            .map_err(map_domain_error)?;
        let mut projections = ProjectionSet::default().with_run(self.run.clone());
        for task_id in self.task_ids.values() {
            projections = projections.with_task(self.graph.task(task_id).unwrap().clone());
        }
        self.append("run.admitted", now, json!({}), projections)?;
        let now = self.now();
        self.run
            .transition_to(RunState::Planning, now)
            .map_err(map_domain_error)?;
        self.append(
            "run.planning",
            now,
            json!({}),
            ProjectionSet::default().with_run(self.run.clone()),
        )?;
        let now = self.now();
        self.run
            .transition_to(RunState::Running, now)
            .map_err(map_domain_error)?;
        self.append(
            "run.running",
            now,
            json!({}),
            ProjectionSet::default().with_run(self.run.clone()),
        )
    }

    fn execute_task(
        &mut self,
        key: &str,
        harness: &mut IterativeHarness<'_>,
    ) -> Result<(), ModelError> {
        let task_id = self.task_ids[key].clone();
        let task_role = self.graph.task(&task_id).unwrap().role;
        let role = model_role(task_role)?;
        let started = self.now();
        let lease_id = self.next_id("lease");
        let session_id = self.next_id("session");
        let generation = self
            .graph
            .claim_task(&task_id, &lease_id, &session_id)
            .map_err(map_domain_error)?;
        let mut session = AgentSession::new(
            &session_id,
            &task_id,
            generation,
            task_role,
            &self.provider,
            &self.model,
            "structured",
            started,
        )
        .map_err(map_domain_error)?;
        session.process_id = Some(format!(
            "model-gateway:{}:{}",
            std::process::id(),
            session_id
        ));
        let mut lease = Lease::new(
            &lease_id,
            &task_id,
            &session_id,
            generation,
            started + time::Duration::try_from(self.config.lease_duration).unwrap(),
        )
        .map_err(map_domain_error)?;
        self.append(
            "task.leased",
            started,
            json!({"task_id": task_id, "generation": generation}),
            self.all_task_projections()
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )?;
        let active_at = self.now();
        self.graph
            .transition_task(&task_id, TaskState::Running)
            .map_err(map_domain_error)?;
        session
            .transition_to(AgentSessionState::Active, active_at)
            .map_err(map_domain_error)?;
        self.append(
            "session.active",
            active_at,
            json!({"task_id": task_id, "generation": generation}),
            self.all_task_projections().with_session(session.clone()),
        )?;
        self.persist_heartbeat(&mut session, &mut lease)?;

        let candidate_at_start = self.run.candidate_revision.clone();
        let context = IterativeContext {
            run_id: self.run.id.clone(),
            task_id: task_id.clone(),
            session_id: session_id.clone(),
            generation,
            attempt: generation,
            brief: self.run.brief.clone(),
            base_revision: self.run.base_revision.clone(),
            candidate_revision: candidate_at_start.clone(),
            plan: if role == ModelRole::Planner {
                None
            } else {
                self.plan_context.clone()
            },
            provider_profile_hash: self.config.configuration.provider_profile_hash.clone(),
            model: self.model.clone(),
            disclosure_grant_hash: self.config.configuration.disclosure_grant_hash.clone(),
            policy_hash: self.config.execution_policy.content_hash.clone(),
        };
        let heartbeat = self.config.heartbeat_interval;
        let (joined, main_error) = thread::scope(|scope| {
            let (sender, receiver) = sync_channel::<ProgressMessage>(0);
            let handle = scope.spawn(move || {
                let mut observer = |event: IterativeEvent| {
                    let (acknowledge, response) = sync_channel(1);
                    sender.send((event, acknowledge)).map_err(|_| {
                        ModelError::new(
                            ErrorCode::ExecutionFailed,
                            "iterative progress receiver stopped before new work",
                        )
                    })?;
                    response.recv().map_err(|_| {
                        ModelError::new(
                            ErrorCode::ExecutionFailed,
                            "iterative progress acknowledgement failed",
                        )
                    })?
                };
                harness.execute_role(role, context, &mut observer)
            });
            let main_error = self
                .progress_loop(
                    &receiver,
                    &handle,
                    role,
                    heartbeat,
                    &mut session,
                    &mut lease,
                )
                .err();
            drop(receiver);
            let joined = handle.join();
            (joined, main_error)
        });
        let result = match joined {
            Ok(result) => result,
            Err(_) => {
                let error = ModelError::new(
                    ErrorCode::ExecutionFailed,
                    "iterative execution thread panicked",
                );
                self.finish_failure(
                    key,
                    &task_id,
                    session,
                    lease,
                    candidate_at_start,
                    None,
                    &error,
                )?;
                return Err(error);
            }
        };
        match result {
            Ok(output) => {
                if let Some(error) = main_error {
                    self.finish_failure(
                        key,
                        &task_id,
                        session,
                        lease,
                        candidate_at_start,
                        Some(output),
                        &error,
                    )?;
                    return Err(error);
                }
                let partial = output.clone();
                if let Err(error) = self.finish_success(
                    key,
                    &task_id,
                    &mut session,
                    &mut lease,
                    candidate_at_start.clone(),
                    output,
                ) {
                    if !matches!(self.run.state, RunState::Failed | RunState::Cancelled) {
                        self.finish_failure(
                            key,
                            &task_id,
                            session,
                            lease,
                            candidate_at_start,
                            Some(partial),
                            &error,
                        )?;
                    }
                    return Err(error);
                }
                Ok(())
            }
            Err(IterativeFailure { error, partial }) => {
                let error = main_error.unwrap_or(error);
                self.finish_failure(
                    key,
                    &task_id,
                    session,
                    lease,
                    candidate_at_start,
                    Some(*partial),
                    &error,
                )?;
                Err(error)
            }
        }
    }

    fn progress_loop(
        &mut self,
        receiver: &Receiver<ProgressMessage>,
        handle: &thread::ScopedJoinHandle<'_, Result<IterativeRoleOutput, IterativeFailure>>,
        expected_role: ModelRole,
        heartbeat: Duration,
        session: &mut AgentSession,
        lease: &mut Lease,
    ) -> Result<(), ModelError> {
        loop {
            match receiver.recv_timeout(heartbeat) {
                Ok((event, acknowledge)) => {
                    let result = self.record_progress(expected_role, event);
                    let failed = result.is_err();
                    let _ = acknowledge.send(result);
                    if failed {
                        return Err(ModelError::new(
                            ErrorCode::ExecutionFailed,
                            "durable iterative progress recording failed",
                        ));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !handle.is_finished() {
                        self.persist_heartbeat(session, lease)?;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    fn record_progress(
        &mut self,
        expected_role: ModelRole,
        event: IterativeEvent,
    ) -> Result<(), ModelError> {
        let now = self.now();
        match event {
            IterativeEvent::ModelPrepared {
                role,
                round,
                request_id,
                request_hash,
            } => {
                if role != expected_role {
                    return Err(ModelError::validation("iterative progress role drift"));
                }
                self.append(
                    "model.call.prepared",
                    now,
                    json!({
                        "request_id": request_id,
                        "request_hash": request_hash,
                        "role": role,
                        "round": round,
                    }),
                    ProjectionSet::default(),
                )?;
            }
            IterativeEvent::ModelFailed {
                role,
                round,
                request_id,
                code,
            } => {
                if role != expected_role {
                    return Err(ModelError::validation("iterative progress role drift"));
                }
                self.append(
                    "model.call.failed",
                    now,
                    json!({
                        "request_id": request_id,
                        "role": role,
                        "round": round,
                        "reason_code": code.as_str(),
                    }),
                    ProjectionSet::default(),
                )?;
            }
            IterativeEvent::RoundCompleted {
                role,
                round,
                stop_reason,
                usage,
                latency_ms,
            } => {
                if role != expected_role {
                    return Err(ModelError::validation("iterative progress role drift"));
                }
                self.usage.push(usage.clone());
                self.append(
                    "model.call.completed",
                    now,
                    json!({
                        "request_id": round.model_request_id,
                        "model_result_hash": round.model_result_hash,
                        "role": role,
                        "round": round.round,
                        "stop_reason": stop_reason,
                        "tool_call_ids": round.tool_call_ids,
                        "latency_ms": latency_ms,
                        "input_tokens": usage.input_tokens,
                        "output_tokens": usage.output_tokens,
                        "cost_micro_usd": usage.cost_micro_usd,
                    }),
                    ProjectionSet::default(),
                )?;
            }
        }
        Ok(())
    }

    fn finish_success(
        &mut self,
        key: &str,
        task_id: &str,
        session: &mut AgentSession,
        lease: &mut Lease,
        candidate_at_start: Option<String>,
        mut output: IterativeRoleOutput,
    ) -> Result<(), ModelError> {
        let ended_at = self.now();
        match output.role {
            ModelRole::Planner => self.plan_context = Some(output.summary.clone()),
            ModelRole::Worker => {
                if output.mutated_paths.is_empty() {
                    return Err(ModelError::new(
                        ErrorCode::ExecutionFailed,
                        "worker completed without a successful native repository mutation",
                    ));
                }
                let worktree = self.worktree.as_ref().unwrap();
                if worktree.head_revision().map_err(map_domain_error)? != self.run.base_revision {
                    return Err(ModelError::new(
                        ErrorCode::ExecutionFailed,
                        "worker base revision changed before candidate creation",
                    ));
                }
                let paths = output
                    .mutated_paths
                    .iter()
                    .map(PathBuf::from)
                    .collect::<Vec<_>>();
                let candidate = worktree
                    .commit(
                        &paths,
                        &format!("Sintera iterative execution {}", self.run.id),
                    )
                    .map_err(map_domain_error)?;
                let patch = worktree.patch_from_base().map_err(map_domain_error)?;
                if patch.trim().is_empty() {
                    return Err(ModelError::new(
                        ErrorCode::ExecutionFailed,
                        "native worker mutations produced an empty candidate diff",
                    ));
                }
                let (redacted_text, records) = self.config.redactor.redact(&patch);
                let mut converted_redactions = output_redactions(&mut output);
                merge_redactions(&mut converted_redactions, records);
                restore_output_redactions(&mut output, converted_redactions);
                let sha256 = encode_hex(&Sha256::digest(redacted_text.as_bytes()));
                self.write_artifact("patch.diff", redacted_text.as_bytes())?;
                self.patch = Some(PatchArtifact { sha256 });
                self.run
                    .begin_verification(&candidate, ended_at)
                    .map_err(map_domain_error)?;
                self.candidate = Some(CandidateRecordV2 {
                    candidate_revision: candidate.clone(),
                    parent_revision: None,
                    repair_sequence: 0,
                    verification_state: CandidateVerificationState::Verifying,
                    candidate_evidence_hash: None,
                });
                self.append(
                    "candidate.created",
                    ended_at,
                    json!({
                        "candidate_revision": candidate,
                        "parent_revision": Value::Null,
                        "repair_sequence": 0,
                    }),
                    ProjectionSet::default().with_run(self.run.clone()),
                )?;
            }
            ModelRole::Reviewer => {
                let candidate = self.run.candidate_revision.clone().ok_or_else(|| {
                    ModelError::new(ErrorCode::ExecutionFailed, "reviewer candidate is missing")
                })?;
                if candidate_at_start.as_deref() != Some(candidate.as_str()) {
                    return Err(ModelError::new(
                        ErrorCode::ExecutionFailed,
                        "candidate_mismatch: reviewer candidate changed during review",
                    ));
                }
                let review = output.review.clone().ok_or_else(|| {
                    ModelError::validation("reviewer did not return an independent decision")
                })?;
                self.review = Some(
                    ReviewRecordV2 {
                        review_id: format!("review-{}-{}", self.run.id, session.id),
                        candidate_revision: candidate,
                        reviewer_session_id: session.id.clone(),
                        decision: match review.decision {
                            IterativeReviewDecision::Approved => ReviewDecision::Approved,
                            IterativeReviewDecision::ChangesRequested => {
                                ReviewDecision::ChangesRequested
                            }
                        },
                        review_hash: String::new(),
                    }
                    .seal()
                    .map_err(map_domain_error)?,
                );
            }
        }
        self.persist_trajectory(key, task_id, session, candidate_at_start, &output)?;
        let result_id = self.next_id("result");
        self.graph
            .complete_task(task_id, &result_id)
            .map_err(map_domain_error)?;
        session
            .transition_to(AgentSessionState::Completed, ended_at)
            .map_err(map_domain_error)?;
        lease
            .release(LeaseReleaseReason::Completed, ended_at)
            .map_err(map_domain_error)?;
        self.append(
            "task.succeeded",
            ended_at,
            json!({"task_id": task_id, "result_id": result_id}),
            self.all_task_projections()
                .with_run(self.run.clone())
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_failure(
        &mut self,
        key: &str,
        task_id: &str,
        mut session: AgentSession,
        mut lease: Lease,
        candidate_at_start: Option<String>,
        partial: Option<IterativeRoleOutput>,
        error: &ModelError,
    ) -> Result<(), ModelError> {
        if let Some(output) = partial
            && !output.rounds.is_empty()
            && !self
                .trajectories
                .iter()
                .any(|trajectory| trajectory.task_id == task_id)
        {
            self.persist_trajectory(key, task_id, &session, candidate_at_start, &output)?;
        }
        let now = self.now();
        let cancelled = error.code() == ErrorCode::Cancelled;
        if cancelled {
            self.graph
                .transition_task(task_id, TaskState::Cancelled)
                .map_err(map_domain_error)?;
            session
                .transition_to(AgentSessionState::Terminating, now)
                .map_err(map_domain_error)?;
            self.append(
                "session.terminating",
                now,
                json!({"task_id": task_id, "generation": session.generation}),
                ProjectionSet::default().with_session(session.clone()),
            )?;
            session
                .transition_to(AgentSessionState::Retired, now)
                .map_err(map_domain_error)?;
            lease
                .release(LeaseReleaseReason::Cancelled, now)
                .map_err(map_domain_error)?;
            self.run
                .transition_to(RunState::Cancelling, now)
                .map_err(map_domain_error)?;
            self.append(
                "run.cancelling",
                now,
                json!({"reason_code": "cancelled"}),
                ProjectionSet::default().with_run(self.run.clone()),
            )?;
            self.run
                .transition_to(RunState::Cancelled, now)
                .map_err(map_domain_error)?;
        } else {
            self.graph
                .transition_task(task_id, TaskState::Failed)
                .map_err(map_domain_error)?;
            session
                .transition_to(AgentSessionState::Failed, now)
                .map_err(map_domain_error)?;
            lease
                .release(LeaseReleaseReason::Failed, now)
                .map_err(map_domain_error)?;
            self.run
                .transition_to(RunState::Failed, now)
                .map_err(map_domain_error)?;
        }
        if let Some(candidate) = self.candidate.as_mut()
            && !cancelled
        {
            candidate.verification_state = CandidateVerificationState::Failed;
        }
        let mut candidates = self.candidate.clone().into_iter().collect::<Vec<_>>();
        if candidates.is_empty()
            && let Some(candidate) = self.run.candidate_revision.clone()
        {
            candidates.push(CandidateRecordV2 {
                candidate_revision: candidate,
                parent_revision: None,
                repair_sequence: 0,
                verification_state: CandidateVerificationState::Failed,
                candidate_evidence_hash: None,
            });
        }
        let mut artifacts = self.artifact_hashes()?;
        artifacts.sort_by(|left, right| left.path.cmp(&right.path));
        let trajectories = self
            .trajectories
            .iter()
            .map(|trajectory| TrajectoryReferenceV2 {
                id: trajectory.id.clone(),
                candidate_revision: trajectory.candidate_revision.clone(),
                content_hash: trajectory.content_hash.clone(),
            })
            .collect();
        let reason = format!("execution stopped with {}", error.code().as_str());
        let evidence = prepare_partial_evidence(PartialEvidenceRequest {
            run: self.run.clone(),
            artifact_root: self.artifact_root.clone(),
            configuration_hash: self.config.configuration.content_hash.clone(),
            provider_profile_hash: self.config.configuration.provider_profile_hash.clone(),
            policy_hash: self.config.execution_policy.content_hash.clone(),
            disclosure_grant_hash: self.config.disclosure_grant.content_hash.clone(),
            candidates,
            reviews: self.review.clone().into_iter().collect(),
            trajectories,
            model_usage: normalized_usage(&self.usage),
            artifacts,
            known_limitations: vec![
                reason,
                "trusted verification did not run because execution stopped before its gate; restart checkpoints remain pending issue #14".into(),
            ],
            created_at: now,
        })
        .map_err(map_domain_error)?;
        self.artifact_paths
            .push(self.artifact_root.join("partial-evidence.json"));
        let event_type = if cancelled {
            "run.cancelled"
        } else {
            "run.execution_failed"
        };
        self.append(
            event_type,
            now,
            json!({
                "reason_code": error.code().as_str(),
                "partial_evidence": evidence,
                "partial_evidence_hash": evidence.content_hash,
            }),
            self.all_task_projections()
                .with_run(self.run.clone())
                .with_session(session)
                .with_lease(lease),
        )?;
        Ok(())
    }

    fn persist_trajectory(
        &mut self,
        key: &str,
        task_id: &str,
        session: &AgentSession,
        candidate_revision: Option<String>,
        output: &IterativeRoleOutput,
    ) -> Result<(), ModelError> {
        if output.rounds.is_empty() {
            return Ok(());
        }
        let mut redactions = self.base_redactions.clone();
        for record in &output.redactions {
            merge_redactions(
                &mut redactions,
                vec![Redaction {
                    rule: record.rule.clone(),
                    count: record.count,
                }],
            );
        }
        let artifacts = if candidate_revision.is_some() {
            self.patch
                .as_ref()
                .map(|patch| {
                    vec![TrajectoryArtifact {
                        path: "patch.diff".into(),
                        sha256: patch.sha256.clone(),
                    }]
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let trajectory = CanonicalTrajectoryV2 {
            schema_version: "2.0".into(),
            id: format!("trajectory-{}-{}", self.run.id, key),
            run_id: self.run.id.clone(),
            task_id: task_id.to_owned(),
            session_id: session.id.clone(),
            generation: session.generation,
            attempt: session.generation,
            provider: output.provider.clone(),
            model: output.model.clone(),
            role: output.role,
            harness: "structured".into(),
            base_revision: self.run.base_revision.clone(),
            candidate_revision,
            started_at: output.started_at,
            ended_at: output.ended_at,
            rounds: output
                .rounds
                .iter()
                .map(|round| TrajectoryRoundV2 {
                    round: round.round,
                    model_request_id: round.model_request_id.clone(),
                    model_result_hash: round.model_result_hash.clone(),
                    messages: round
                        .messages
                        .iter()
                        .map(|message| TrajectoryMessageV2 {
                            role: message.role,
                            content: message.content.clone(),
                            timestamp: message.timestamp,
                            tool_call_id: message.tool_call_id.clone(),
                        })
                        .collect(),
                    tool_call_ids: round.tool_call_ids.clone(),
                })
                .collect(),
            artifacts,
            redactions,
            content_hash: String::new(),
        }
        .normalize(&self.config.redactor)
        .map_err(map_domain_error)?;
        let bytes = serde_json::to_vec_pretty(&trajectory)
            .map_err(|_| ModelError::validation("trajectory v2 JSON serialization failed"))?;
        self.write_artifact(&format!("trajectory-{key}.json"), &bytes)?;
        self.trajectories.push(trajectory);
        Ok(())
    }

    fn persist_heartbeat(
        &mut self,
        session: &mut AgentSession,
        lease: &mut Lease,
    ) -> Result<(), ModelError> {
        let now = self.now();
        session
            .heartbeat(session.generation, now)
            .map_err(map_domain_error)?;
        lease
            .renew(
                session,
                session.generation,
                now,
                now + time::Duration::try_from(self.config.lease_duration).unwrap(),
            )
            .map_err(map_domain_error)?;
        self.append(
            "session.heartbeat",
            now,
            json!({"task_id": session.task_id, "generation": session.generation}),
            ProjectionSet::default()
                .with_session(session.clone())
                .with_lease(lease.clone()),
        )
    }

    fn fail_without_task(&mut self) -> Result<(), ModelError> {
        let now = self.now();
        self.run
            .transition_to(RunState::Failed, now)
            .map_err(map_domain_error)?;
        self.append(
            "run.execution_failed",
            now,
            json!({"reason_code": "execution_failed"}),
            ProjectionSet::default().with_run(self.run.clone()),
        )
    }

    fn write_artifact(&mut self, name: &str, bytes: &[u8]) -> Result<(), ModelError> {
        if name.is_empty()
            || !name.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'-' | b'.' | b'_')
            })
        {
            return Err(ModelError::new(
                ErrorCode::ExecutionFailed,
                "policy_denied: artifact name contains an unapproved character",
            ));
        }
        let path = self.artifact_root.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&path).map_err(|_| {
            ModelError::new(
                ErrorCode::ExecutionFailed,
                "artifact target already exists or cannot be opened safely",
            )
        })?;
        file.write_all(bytes).map_err(|_| {
            ModelError::new(
                ErrorCode::ExecutionFailed,
                "artifact write did not complete",
            )
        })?;
        file.sync_all().map_err(|_| {
            ModelError::new(
                ErrorCode::ExecutionFailed,
                "artifact could not be synchronized",
            )
        })?;
        self.artifact_paths.push(path);
        Ok(())
    }

    fn artifact_hashes(&self) -> Result<Vec<ArtifactHash>, ModelError> {
        self.artifact_paths
            .iter()
            .map(|path| {
                let bytes = fs::read(path).map_err(|_| {
                    ModelError::new(ErrorCode::ExecutionFailed, "artifact bytes are unavailable")
                })?;
                Ok(ArtifactHash {
                    path: path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or_else(|| {
                            ModelError::validation("artifact filename must be valid UTF-8")
                        })?
                        .to_owned(),
                    sha256: encode_hex(&Sha256::digest(bytes)),
                })
            })
            .collect()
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
        data: Value,
        projections: ProjectionSet,
    ) -> Result<(), ModelError> {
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
        event.data = data;
        self.store
            .append_event(event, projections)
            .map_err(map_storage_error)?;
        Ok(())
    }

    fn outcome(self) -> Result<IterativeExecutionOutcome, ModelError> {
        let model_usage = normalized_usage(&self.usage);
        let artifacts = self.artifact_hashes()?;
        let snapshot = self
            .store
            .snapshot(&self.run.id)
            .map_err(map_storage_error)?;
        Ok(IterativeExecutionOutcome {
            run: snapshot.run.unwrap(),
            tasks: snapshot.tasks,
            sessions: snapshot.sessions,
            leases: snapshot.leases,
            trajectories: self.trajectories,
            artifact_paths: self.artifact_paths,
            worktree_path: self.worktree_path,
            database_path: self.database_path,
            candidate: self.candidate.ok_or_else(|| {
                ModelError::new(ErrorCode::ExecutionFailed, "candidate record is missing")
            })?,
            review: self.review.ok_or_else(|| {
                ModelError::new(ErrorCode::ExecutionFailed, "review record is missing")
            })?,
            model_usage,
            artifacts,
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

type ProgressMessage = (IterativeEvent, SyncSender<Result<(), ModelError>>);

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

fn model_role(role: TaskRole) -> Result<ModelRole, ModelError> {
    match role {
        TaskRole::Planner => Ok(ModelRole::Planner),
        TaskRole::Worker => Ok(ModelRole::Worker),
        TaskRole::Reviewer => Ok(ModelRole::Reviewer),
        TaskRole::Evaluator => Err(ModelError::new(
            ErrorCode::ExecutionFailed,
            "policy_denied: evaluator role is outside iterative model execution",
        )),
    }
}

fn normalized_usage(records: &[ModelUsage]) -> EvidenceUsageV2 {
    if records.is_empty() {
        return EvidenceUsageV2 {
            status: EvidenceUsageStatus::Unknown,
            input_tokens: None,
            output_tokens: None,
            cost_micro_usd: None,
            currency: None,
        };
    }
    let complete = records
        .iter()
        .all(|record| record.status == UsageStatus::Complete);
    let input_tokens = records.iter().try_fold(0_u64, |total, record| {
        record
            .input_tokens
            .and_then(|value| total.checked_add(value))
    });
    let output_tokens = records.iter().try_fold(0_u64, |total, record| {
        record
            .output_tokens
            .and_then(|value| total.checked_add(value))
    });
    let cost_micro_usd = records.iter().try_fold(0_u64, |total, record| {
        record
            .cost_micro_usd
            .and_then(|value| total.checked_add(value))
    });
    EvidenceUsageV2 {
        status: if complete && input_tokens.is_some() && output_tokens.is_some() {
            EvidenceUsageStatus::Complete
        } else if input_tokens.is_some() || output_tokens.is_some() {
            EvidenceUsageStatus::Partial
        } else {
            EvidenceUsageStatus::Unknown
        },
        input_tokens,
        output_tokens,
        cost_micro_usd,
        currency: records
            .iter()
            .any(|record| record.currency.is_some())
            .then(|| "USD".to_owned()),
    }
}

fn output_redactions(output: &mut IterativeRoleOutput) -> Vec<Redaction> {
    // The merge helper only needs an owned target. Convert back immediately after merging patch records.
    output
        .redactions
        .drain(..)
        .map(|record| Redaction {
            rule: record.rule,
            count: record.count,
        })
        .collect()
}

fn restore_output_redactions(output: &mut IterativeRoleOutput, redactions: Vec<Redaction>) {
    output.redactions = redactions
        .into_iter()
        .map(|record| IterativeRedaction {
            rule: record.rule,
            count: record.count,
        })
        .collect();
}

fn reject_secret_identity(redactor: &Redactor, value: &str, field: &str) -> Result<(), ModelError> {
    if redactor.redact(value).0 != value {
        return Err(ModelError::new(
            ErrorCode::ExecutionFailed,
            format!("policy_denied: {field} contains credential material"),
        ));
    }
    Ok(())
}

fn map_domain_error(error: DomainError) -> ModelError {
    let code = match error.code() {
        DomainErrorCode::SchemaVersionUnsupported => ErrorCode::ContractVersionUnsupported,
        DomainErrorCode::ContractValidationFailed => ErrorCode::ContractValidationFailed,
        DomainErrorCode::ProcessTimeout => ErrorCode::Timeout,
        DomainErrorCode::Cancelled => ErrorCode::Cancelled,
        _ => ErrorCode::ExecutionFailed,
    };
    ModelError::new(code, error.message())
}

fn map_tool_error(error: sintera_tools::ToolError) -> ModelError {
    map_domain_error(DomainError::new(error.code(), error.message()))
}

fn map_storage_error(error: StorageError) -> ModelError {
    match error {
        StorageError::Domain(error) => map_domain_error(error),
        _ => ModelError::new(
            ErrorCode::ExecutionFailed,
            "durable iterative execution transaction failed",
        ),
    }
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
