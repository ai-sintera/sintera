//! Durable scheduling, recovery, operator control, and independent gate composition.

use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_domain::{
    AgentSession, AgentSessionState, DomainError, DomainResult, ErrorCode, Event, Lease,
    LeaseReleaseReason, NewEvent, OffsetDateTime, Run, RunState, Task, TaskGraph, TaskState,
};
pub use sintera_evaluator::VerificationRequest;
use sintera_evaluator::{
    EvaluatorResult, EvidenceBundle, EvidenceBundleV2, IndependentEvaluator,
    RealVerificationEngine, RealVerificationRequest, VerificationEngine, prepare_evidence,
    prepare_real_evidence, replay, verify_real_evidence,
};
use sintera_storage::{ProjectionSet, RunSnapshot, StorageError, Store};

#[derive(Debug, Clone)]
pub struct ClaimRequest {
    pub run_id: String,
    pub task_id: String,
    pub lease_id: String,
    pub session_id: String,
    pub provider: String,
    pub model: String,
    pub harness: String,
    pub process_id: Option<String>,
    pub claimed_at: OffsetDateTime,
    pub lease_expires_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClaimedTask {
    pub task: Task,
    pub session: AgentSession,
    pub lease: Lease,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryDisposition {
    Requeued,
    WaitingForResume,
    Exhausted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryRecord {
    pub task_id: String,
    pub session_id: String,
    pub generation: u64,
    pub disposition: RecoveryDisposition,
    pub event_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmissionOutcome {
    Accepted,
    LateRejected { event_id: String },
}

#[derive(Debug)]
pub struct Finalization {
    pub run: Run,
    pub evidence: EvidenceBundle,
    pub evidence_path: std::path::PathBuf,
}

#[derive(Debug)]
pub struct RealFinalization {
    pub run: Run,
    pub evidence: EvidenceBundleV2,
    pub results: Vec<EvaluatorResult>,
    pub evidence_path: std::path::PathBuf,
}

#[derive(Debug)]
pub struct Coordinator {
    store: Store,
}

impl Coordinator {
    pub fn open(path: impl AsRef<Path>) -> DomainResult<Self> {
        Ok(Self {
            store: Store::open(path).map_err(map_storage)?,
        })
    }

    pub fn new(store: Store) -> Self {
        Self { store }
    }

    pub fn snapshot(&self, run_id: &str) -> DomainResult<RunSnapshot> {
        self.store.snapshot(run_id).map_err(map_storage)
    }

    pub fn replay(&self, run_id: &str) -> DomainResult<RunSnapshot> {
        self.store.replay_run(run_id).map_err(map_storage)
    }

    pub fn events(&self, run_id: &str) -> DomainResult<Vec<Event>> {
        self.store.events(run_id).map_err(map_storage)
    }

    pub fn claim_task(&mut self, request: ClaimRequest) -> DomainResult<ClaimedTask> {
        if request.lease_expires_at <= request.claimed_at {
            return Err(DomainError::validation(
                "ClaimRequest.lease_expires_at must be later than claimed_at",
            ));
        }
        let snapshot = self.snapshot(&request.run_id)?;
        let run = required_run(&snapshot, &request.run_id)?;
        if run.state != RunState::Running
            && !(run.state == RunState::Verifying
                && snapshot
                    .tasks
                    .iter()
                    .find(|task| task.id == request.task_id)
                    .is_some_and(|task| {
                        matches!(
                            task.role,
                            sintera_domain::TaskRole::Reviewer
                                | sintera_domain::TaskRole::Evaluator
                        )
                    }))
        {
            return Err(invalid_transition(
                "a paused or non-running Run cannot claim work",
            ));
        }
        let existing = snapshot
            .tasks
            .iter()
            .find(|task| task.id == request.task_id)
            .cloned()
            .ok_or_else(|| not_found("Task", &request.task_id))?;
        if existing.state == TaskState::Leased
            && existing.lease_id.as_deref() == Some(request.lease_id.as_str())
            && existing.claimed_by.as_deref() == Some(request.session_id.as_str())
        {
            let session = snapshot
                .sessions
                .iter()
                .find(|session| session.id == request.session_id)
                .cloned()
                .ok_or_else(|| lease_lost("claimed session is missing"))?;
            let lease = snapshot
                .leases
                .iter()
                .find(|lease| lease.id == request.lease_id)
                .cloned()
                .ok_or_else(|| lease_lost("claimed lease is missing"))?;
            return Ok(ClaimedTask {
                task: existing,
                session,
                lease,
            });
        }

        let active_claims = snapshot
            .tasks
            .iter()
            .filter(|task| matches!(task.state, TaskState::Leased | TaskState::Running))
            .count();
        if existing.state == TaskState::Ready && active_claims >= run.concurrency_limit as usize {
            return Err(DomainError::new(
                ErrorCode::PolicyDenied,
                "Run.concurrency_limit is exhausted by active task claims",
            ));
        }

        let mut graph = TaskGraph::restore(snapshot.tasks.clone())?;
        let generation =
            graph.claim_task(&request.task_id, &request.lease_id, &request.session_id)?;
        let mut session = AgentSession::new(
            &request.session_id,
            &request.task_id,
            generation,
            graph
                .task(&request.task_id)
                .expect("claimed task exists")
                .role,
            &request.provider,
            &request.model,
            &request.harness,
            request.claimed_at,
        )?;
        session.process_id = request.process_id;
        let lease = Lease::new(
            &request.lease_id,
            &request.task_id,
            &request.session_id,
            generation,
            request.lease_expires_at,
        )?;
        let event_id = stable_id(
            "claim",
            &[
                &run.id,
                &request.task_id,
                &request.lease_id,
                &request.session_id,
            ],
        );
        let projections = changed_graph_projections(&snapshot, &graph)
            .with_session(session.clone())
            .with_lease(lease.clone());
        self.append_for_run(
            &run,
            &event_id,
            "task.leased",
            request.claimed_at,
            json!({"task_id": request.task_id, "generation": generation}),
            projections,
        )?;
        Ok(ClaimedTask {
            task: graph
                .task(&request.task_id)
                .expect("claimed task exists")
                .clone(),
            session,
            lease,
        })
    }

    pub fn activate_task(
        &mut self,
        run_id: &str,
        task_id: &str,
        session_id: &str,
        generation: u64,
        at: OffsetDateTime,
    ) -> DomainResult<RunSnapshot> {
        let snapshot = self.snapshot(run_id)?;
        let run = required_run(&snapshot, run_id)?;
        let task = required_task(&snapshot, task_id)?;
        ensure_current_identity(&task, session_id, generation)?;
        let mut session = required_session(&snapshot, session_id)?;
        if task.state == TaskState::Running && session.state == AgentSessionState::Active {
            return Ok(snapshot);
        }
        if session.state != AgentSessionState::Starting {
            return Err(lease_lost(
                "only the current starting session can become active",
            ));
        }
        if !matches!(
            run.state,
            RunState::Running | RunState::Paused | RunState::Verifying
        ) {
            return Err(invalid_transition(
                "session activation is denied in the current Run state",
            ));
        }
        let mut graph = TaskGraph::restore(snapshot.tasks.clone())?;
        graph.transition_task(task_id, TaskState::Running)?;
        session.transition_to(AgentSessionState::Active, at)?;
        let event_id = stable_id("activate", &[run_id, task_id, session_id]);
        self.append_for_run(
            &run,
            &event_id,
            "session.active",
            at,
            json!({"task_id": task_id, "session_id": session_id, "generation": generation}),
            changed_graph_projections(&snapshot, &graph).with_session(session),
        )?;
        self.snapshot(run_id)
    }

    pub fn heartbeat(
        &mut self,
        run_id: &str,
        task_id: &str,
        session_id: &str,
        generation: u64,
        at: OffsetDateTime,
        new_expires_at: OffsetDateTime,
    ) -> DomainResult<RunSnapshot> {
        let snapshot = self.snapshot(run_id)?;
        let run = required_run(&snapshot, run_id)?;
        if !matches!(
            run.state,
            RunState::Running | RunState::Paused | RunState::Verifying
        ) {
            return Err(lease_lost(
                "heartbeat is denied after operator cancellation",
            ));
        }
        let task = required_task(&snapshot, task_id)?;
        ensure_current_identity(&task, session_id, generation)?;
        let mut session = required_session(&snapshot, session_id)?;
        let lease_id = task
            .lease_id
            .clone()
            .ok_or_else(|| lease_lost("current task has no lease"))?;
        let mut lease = snapshot
            .leases
            .iter()
            .find(|lease| lease.id == lease_id)
            .cloned()
            .ok_or_else(|| lease_lost("current lease is missing"))?;
        if session.state != AgentSessionState::Active {
            return Err(lease_lost("a stale or retired session cannot heartbeat"));
        }
        session.heartbeat(generation, at)?;
        lease.renew(&session, generation, at, new_expires_at)?;
        let event_id = stable_id(
            "heartbeat",
            &[
                run_id,
                task_id,
                session_id,
                &generation.to_string(),
                &at.unix_timestamp_nanos().to_string(),
            ],
        );
        self.append_for_run(
            &run,
            &event_id,
            "session.heartbeat",
            at,
            json!({"task_id": task_id, "session_id": session_id, "generation": generation}),
            ProjectionSet::default()
                .with_session(session)
                .with_lease(lease),
        )?;
        self.snapshot(run_id)
    }

    pub fn recover<F>(
        &mut self,
        run_id: &str,
        now: OffsetDateTime,
        mut terminate: F,
    ) -> DomainResult<Vec<RecoveryRecord>>
    where
        F: FnMut(&AgentSession) -> DomainResult<()>,
    {
        let mut records: Vec<RecoveryRecord> = Vec::new();
        loop {
            let snapshot = self.snapshot(run_id)?;
            let run = required_run(&snapshot, run_id)?;
            let exhausted_pending = snapshot.tasks.iter().any(|task| {
                task.state == TaskState::Failed && task.attempt > u64::from(run.recovery_budget)
            });
            if exhausted_pending {
                if !matches!(
                    run.state,
                    RunState::Running
                        | RunState::Paused
                        | RunState::Verifying
                        | RunState::Cancelling
                        | RunState::Failed
                ) {
                    return Err(invalid_transition(
                        "recovery exhaustion cleanup requires an active, cancelling, or failed Run",
                    ));
                }
                if run.state != RunState::Cancelling && run.state != RunState::Failed {
                    let mut projected = run.clone();
                    projected.transition_to(RunState::Cancelling, now)?;
                    self.append_for_run(
                        &run,
                        &stable_id("recovery-cleanup-started", &[run_id]),
                        "recovery.cleanup_started",
                        now,
                        json!({"reason": "recovery_budget_exhausted"}),
                        ProjectionSet::default().with_run(projected),
                    )?;
                }
                self.cancel_to(run_id, now, RunState::Failed, &mut terminate)?;
                break;
            }
            if !matches!(
                run.state,
                RunState::Running | RunState::Paused | RunState::Verifying
            ) {
                break;
            }

            if run.state != RunState::Paused
                && let Some(task) = snapshot
                    .tasks
                    .iter()
                    .find(|task| task.state == TaskState::RetryWait)
                    .cloned()
            {
                let session_id = task
                    .claimed_by
                    .clone()
                    .ok_or_else(|| lease_lost("retry-wait task has no historical session"))?;
                let generation = task.attempt;
                let event_id = self.requeue_task(&run, &task, now)?;
                if let Some(record) = records.iter_mut().find(|record| record.task_id == task.id) {
                    record.disposition = RecoveryDisposition::Requeued;
                    record.event_ids.push(event_id);
                } else {
                    records.push(RecoveryRecord {
                        task_id: task.id,
                        session_id,
                        generation,
                        disposition: RecoveryDisposition::Requeued,
                        event_ids: vec![event_id],
                    });
                }
                continue;
            }

            let mut selected = None;
            for task in snapshot
                .tasks
                .iter()
                .filter(|task| matches!(task.state, TaskState::Leased | TaskState::Running))
            {
                let session_id = task
                    .claimed_by
                    .as_deref()
                    .ok_or_else(|| lease_lost("active task has no current session"))?;
                let lease_id = task
                    .lease_id
                    .as_deref()
                    .ok_or_else(|| lease_lost("active task has no current lease"))?;
                let session = snapshot
                    .sessions
                    .iter()
                    .find(|session| session.id == session_id)
                    .cloned()
                    .ok_or_else(|| lease_lost("current session is missing"))?;
                let lease = snapshot
                    .leases
                    .iter()
                    .find(|lease| lease.id == lease_id)
                    .cloned()
                    .ok_or_else(|| lease_lost("current lease is missing"))?;
                match session.state {
                    AgentSessionState::Starting | AgentSessionState::Active
                        if !lease.is_active(now) =>
                    {
                        selected = Some((task.clone(), session, lease));
                        break;
                    }
                    AgentSessionState::Stale
                    | AgentSessionState::Failed
                    | AgentSessionState::Retired => {
                        selected = Some((task.clone(), session, lease));
                        break;
                    }
                    AgentSessionState::Completed => {
                        return Err(lease_lost(
                            "a completed session cannot still own an active task",
                        ));
                    }
                    _ => {}
                }
            }
            let Some((task, mut session, mut lease)) = selected else {
                break;
            };

            if matches!(
                session.state,
                AgentSessionState::Starting | AgentSessionState::Active
            ) {
                session.transition_to(AgentSessionState::Stale, now)?;
                let event_id = stable_id(
                    "recovery-stale",
                    &[
                        run_id,
                        &task.id,
                        &session.id,
                        &session.generation.to_string(),
                    ],
                );
                self.append_for_run(
                    &run,
                    &event_id,
                    "recovery.stale_marked",
                    now,
                    json!({
                        "task_id": task.id,
                        "session_id": session.id,
                        "generation": session.generation,
                    }),
                    ProjectionSet::default().with_session(session),
                )?;
                continue;
            }

            let generation = session.generation;
            let session_id = session.id.clone();
            if session.state == AgentSessionState::Stale {
                session.transition_to(AgentSessionState::Retired, now)?;
            }
            if lease.released_at.is_none() {
                lease.release(LeaseReleaseReason::Stale, now)?;
            }
            let mut graph = TaskGraph::restore(snapshot.tasks.clone())?;
            let retry = graph.retry_task(&task.id, run.recovery_budget);
            let (event_type, disposition) = match retry {
                Ok(()) => (
                    "recovery.retired",
                    if run.state == RunState::Paused {
                        RecoveryDisposition::WaitingForResume
                    } else {
                        RecoveryDisposition::Requeued
                    },
                ),
                Err(error) if error.code() == ErrorCode::RecoveryBudgetExhausted => {
                    ("recovery.exhausted", RecoveryDisposition::Exhausted)
                }
                Err(error) => return Err(error),
            };
            let event_id = stable_id(
                "recovery-retire",
                &[run_id, &task.id, &session_id, &generation.to_string()],
            );
            let projections = changed_graph_projections(&snapshot, &graph)
                .with_session(session)
                .with_lease(lease);
            self.append_for_run(
                &run,
                &event_id,
                event_type,
                now,
                json!({
                    "task_id": task.id,
                    "session_id": session_id,
                    "generation": generation,
                    "attempt": task.attempt,
                    "recovery_budget": run.recovery_budget,
                }),
                projections,
            )?;
            records.push(RecoveryRecord {
                task_id: task.id,
                session_id,
                generation,
                disposition,
                event_ids: vec![event_id],
            });
        }
        Ok(records)
    }

    pub fn submit_result(
        &mut self,
        run_id: &str,
        task_id: &str,
        session_id: &str,
        generation: u64,
        result_id: &str,
        now: OffsetDateTime,
    ) -> DomainResult<SubmissionOutcome> {
        if result_id.trim().is_empty() {
            return Err(DomainError::validation("result_id must be nonempty"));
        }
        let snapshot = self.snapshot(run_id)?;
        let run = required_run(&snapshot, run_id)?;
        let task = required_task(&snapshot, task_id)?;
        let session = required_session(&snapshot, session_id)?;
        if task.state == TaskState::Succeeded
            && task.result_id.as_deref() == Some(result_id)
            && task.claimed_by.as_deref() == Some(session_id)
            && task.attempt == generation
        {
            return Ok(SubmissionOutcome::Accepted);
        }
        let current_lease = task.lease_id.as_deref().and_then(|lease_id| {
            snapshot
                .leases
                .iter()
                .find(|lease| lease.id == lease_id)
                .cloned()
        });
        let valid = matches!(
            run.state,
            RunState::Running | RunState::Paused | RunState::Verifying
        ) && task.state == TaskState::Running
            && task.attempt == generation
            && task.claimed_by.as_deref() == Some(session_id)
            && session.generation == generation
            && session.task_id == task_id
            && session.state == AgentSessionState::Active
            && current_lease.as_ref().is_some_and(|lease| {
                lease.generation == generation
                    && lease.session_id == session_id
                    && lease.task_id == task_id
                    && lease.is_active(now)
            });
        if !valid {
            let event_id = stable_id(
                "late-result",
                &[
                    run_id,
                    task_id,
                    session_id,
                    &generation.to_string(),
                    result_id,
                ],
            );
            self.append_for_run(
                &run,
                &event_id,
                "result.late_rejected",
                now,
                json!({
                    "task_id": task_id,
                    "session_id": session_id,
                    "generation": generation,
                    "result_id": result_id,
                    "reason": "session_generation_or_lease_is_not_current",
                }),
                ProjectionSet::default(),
            )?;
            return Ok(SubmissionOutcome::LateRejected { event_id });
        }

        let mut lease = current_lease.expect("valid result has a current lease");
        let mut graph = TaskGraph::restore(snapshot.tasks.clone())?;
        graph.complete_task(task_id, result_id)?;
        let mut session = session;
        session.transition_to(AgentSessionState::Completed, now)?;
        lease.release(LeaseReleaseReason::Completed, now)?;
        let event_id = stable_id("result", &[run_id, task_id, session_id, result_id]);
        self.append_for_run(
            &run,
            &event_id,
            "task.succeeded",
            now,
            json!({"task_id": task_id, "session_id": session_id, "result_id": result_id}),
            changed_graph_projections(&snapshot, &graph)
                .with_session(session)
                .with_lease(lease),
        )?;
        Ok(SubmissionOutcome::Accepted)
    }

    pub fn pause(&mut self, run_id: &str, at: OffsetDateTime) -> DomainResult<RunSnapshot> {
        let snapshot = self.snapshot(run_id)?;
        let run = required_run(&snapshot, run_id)?;
        if run.state == RunState::Paused {
            return Ok(snapshot);
        }
        let mut projected = run.clone();
        projected.transition_to(RunState::Paused, at)?;
        self.append_for_run(
            &run,
            &stable_id("pause", &[run_id, &at.unix_timestamp_nanos().to_string()]),
            "run.paused",
            at,
            json!({}),
            ProjectionSet::default().with_run(projected),
        )?;
        self.snapshot(run_id)
    }

    pub fn resume(&mut self, run_id: &str, at: OffsetDateTime) -> DomainResult<RunSnapshot> {
        let snapshot = self.snapshot(run_id)?;
        let run = required_run(&snapshot, run_id)?;
        if snapshot.tasks.iter().any(|task| {
            task.state == TaskState::Failed && task.attempt > u64::from(run.recovery_budget)
        }) {
            return Err(DomainError::new(
                ErrorCode::RecoveryBudgetExhausted,
                "recovery exhaustion must be reconciled before resume",
            ));
        }
        if run.state == RunState::Paused {
            let mut projected = run.clone();
            projected.transition_to(RunState::Running, at)?;
            self.append_for_run(
                &run,
                &stable_id("resume", &[run_id, &at.unix_timestamp_nanos().to_string()]),
                "run.resumed",
                at,
                json!({}),
                ProjectionSet::default().with_run(projected),
            )?;
        } else if run.state != RunState::Running {
            return Err(invalid_transition("only a paused Run can resume"));
        }
        loop {
            let snapshot = self.snapshot(run_id)?;
            let run = required_run(&snapshot, run_id)?;
            let Some(task) = snapshot
                .tasks
                .iter()
                .find(|task| task.state == TaskState::RetryWait)
                .cloned()
            else {
                break;
            };
            self.requeue_task(&run, &task, at)?;
        }
        self.snapshot(run_id)
    }

    fn requeue_task(&mut self, run: &Run, task: &Task, at: OffsetDateTime) -> DomainResult<String> {
        let snapshot = self.snapshot(&run.id)?;
        let session_id = task
            .claimed_by
            .as_deref()
            .ok_or_else(|| lease_lost("retry-wait task has no historical session"))?;
        let event_id = stable_id(
            "recovery-ready",
            &[&run.id, &task.id, session_id, &task.attempt.to_string()],
        );
        let mut graph = TaskGraph::restore(snapshot.tasks.clone())?;
        graph.transition_task(&task.id, TaskState::Ready)?;
        self.append_for_run(
            run,
            &event_id,
            "recovery.requeued",
            at,
            json!({"task_id": task.id, "generation": task.attempt}),
            changed_graph_projections(&snapshot, &graph),
        )?;
        Ok(event_id)
    }

    pub fn cancel<F>(
        &mut self,
        run_id: &str,
        at: OffsetDateTime,
        terminate: F,
    ) -> DomainResult<RunSnapshot>
    where
        F: FnMut(&AgentSession) -> DomainResult<()>,
    {
        self.cancel_to(run_id, at, RunState::Cancelled, terminate)
    }

    fn cancel_to<F>(
        &mut self,
        run_id: &str,
        at: OffsetDateTime,
        terminal_state: RunState,
        mut terminate: F,
    ) -> DomainResult<RunSnapshot>
    where
        F: FnMut(&AgentSession) -> DomainResult<()>,
    {
        let snapshot = self.snapshot(run_id)?;
        let run = required_run(&snapshot, run_id)?;
        let cleanup_needed = snapshot
            .leases
            .iter()
            .any(|lease| lease.released_at.is_none())
            || snapshot.sessions.iter().any(|session| {
                matches!(
                    session.state,
                    AgentSessionState::Starting
                        | AgentSessionState::Active
                        | AgentSessionState::Stale
                        | AgentSessionState::Terminating
                )
            })
            || snapshot.tasks.iter().any(|task| {
                !matches!(
                    task.state,
                    TaskState::Succeeded | TaskState::Failed | TaskState::Cancelled
                )
            });
        if run.state == terminal_state && !cleanup_needed {
            return Ok(snapshot);
        }
        if run.state == RunState::Completed
            || (run.state == RunState::Failed && terminal_state != RunState::Failed)
            || (run.state == RunState::Cancelled && terminal_state != RunState::Cancelled)
        {
            return Err(invalid_transition(
                "terminal Run state is incompatible with the requested cleanup outcome",
            ));
        }
        if matches!(
            run.state,
            RunState::Running | RunState::Paused | RunState::Verifying
        ) {
            let mut projected = run.clone();
            projected.transition_to(RunState::Cancelling, at)?;
            self.append_for_run(
                &run,
                &stable_id("cancelling", &[run_id]),
                "run.cancelling",
                at,
                json!({}),
                ProjectionSet::default().with_run(projected),
            )?;
        }

        let snapshot = self.snapshot(run_id)?;
        for session in &snapshot.sessions {
            if session.state == AgentSessionState::Active {
                let mut projected = session.clone();
                projected.transition_to(AgentSessionState::Terminating, at)?;
                self.append_for_run(
                    &run,
                    &stable_id("cancel-terminating", &[run_id, &session.id]),
                    "session.terminating",
                    at,
                    json!({"session_id": session.id}),
                    ProjectionSet::default().with_session(projected),
                )?;
            }
        }
        let snapshot = self.snapshot(run_id)?;
        for session in &snapshot.sessions {
            if matches!(
                session.state,
                AgentSessionState::Starting
                    | AgentSessionState::Terminating
                    | AgentSessionState::Stale
            ) {
                terminate(session)?;
            }
        }

        let snapshot = self.snapshot(run_id)?;
        for session in &snapshot.sessions {
            let next = match session.state {
                AgentSessionState::Starting => Some(AgentSessionState::Failed),
                AgentSessionState::Terminating | AgentSessionState::Stale => {
                    Some(AgentSessionState::Retired)
                }
                _ => None,
            };
            if let Some(next) = next {
                let mut projected = session.clone();
                projected.transition_to(next, at)?;
                self.append_for_run(
                    &run,
                    &stable_id("cancel-session-final", &[run_id, &session.id]),
                    "session.retired",
                    at,
                    json!({"session_id": session.id}),
                    ProjectionSet::default().with_session(projected),
                )?;
            }
        }

        let snapshot = self.snapshot(run_id)?;
        for lease in snapshot
            .leases
            .iter()
            .filter(|lease| lease.released_at.is_none())
        {
            let mut projected = lease.clone();
            projected.release(LeaseReleaseReason::Cancelled, at)?;
            self.append_for_run(
                &run,
                &stable_id("cancel-lease", &[run_id, &lease.id]),
                "lease.cancelled",
                at,
                json!({"lease_id": lease.id, "task_id": lease.task_id}),
                ProjectionSet::default().with_lease(projected),
            )?;
        }

        let snapshot = self.snapshot(run_id)?;
        let task_ids: Vec<String> = snapshot.tasks.iter().map(|task| task.id.clone()).collect();
        for task_id in task_ids {
            let snapshot = self.snapshot(run_id)?;
            let task = required_task(&snapshot, &task_id)?;
            if matches!(
                task.state,
                TaskState::Succeeded | TaskState::Failed | TaskState::Cancelled
            ) {
                continue;
            }
            let mut graph = TaskGraph::restore(snapshot.tasks.clone())?;
            graph.transition_task(&task_id, TaskState::Cancelled)?;
            self.append_for_run(
                &run,
                &stable_id("cancel-task", &[run_id, &task_id]),
                "task.cancelled",
                at,
                json!({"task_id": task_id}),
                changed_graph_projections(&snapshot, &graph),
            )?;
        }

        let snapshot = self.snapshot(run_id)?;
        if snapshot
            .leases
            .iter()
            .any(|lease| lease.released_at.is_none())
            || snapshot.sessions.iter().any(|session| {
                matches!(
                    session.state,
                    AgentSessionState::Starting
                        | AgentSessionState::Active
                        | AgentSessionState::Stale
                        | AgentSessionState::Terminating
                )
            })
            || snapshot.tasks.iter().any(|task| {
                !matches!(
                    task.state,
                    TaskState::Succeeded | TaskState::Failed | TaskState::Cancelled
                )
            })
        {
            return Err(lease_lost(
                "cancellation cannot complete with a live session, task, or lease",
            ));
        }
        let mut projected = required_run(&snapshot, run_id)?;
        if projected.state != terminal_state {
            projected.transition_to(terminal_state, at)?;
        }
        let (event_prefix, event_type) = match terminal_state {
            RunState::Cancelled => ("cancelled", "run.cancelled"),
            RunState::Failed => ("recovery-failed", "run.failed"),
            _ => {
                return Err(invalid_transition(
                    "cleanup terminal state must be cancelled or failed",
                ));
            }
        };
        self.append_for_run(
            &run,
            &stable_id(event_prefix, &[run_id]),
            event_type,
            at,
            json!({}),
            ProjectionSet::default().with_run(projected),
        )?;
        self.snapshot(run_id)
    }

    pub fn finalize_real_with(
        &mut self,
        engine: &dyn RealVerificationEngine,
        mut request: RealVerificationRequest,
    ) -> DomainResult<RealFinalization> {
        let snapshot = self.snapshot(&request.run.id)?;
        let run = required_run(&snapshot, &request.run.id)?;
        let evidence_path = request.artifact_root.join("evidence-v2.json");
        if matches!(run.state, RunState::Completed | RunState::Failed) {
            let (evidence, results) =
                replay_real_records(&self.store, &run.id, &request.artifact_root)?;
            return Ok(RealFinalization {
                run,
                evidence,
                results,
                evidence_path,
            });
        }
        if run.state != RunState::Verifying {
            return Err(invalid_transition(
                "only a candidate-pinned verifying Run can finalize real evaluation",
            ));
        }
        request.run = run.clone();
        let report = engine.evaluate(&request)?;
        let events = self.store.events(&run.id).map_err(map_storage)?;
        let evidence = prepare_real_evidence(&report, &request, &events)?;
        let terminal_state = evidence.terminal_state;
        let mut projected = run.clone();
        projected.transition_to(terminal_state, evidence.created_at)?;
        let event_type = match terminal_state {
            RunState::Completed => "verification.completed",
            RunState::Failed => "verification.failed",
            _ => unreachable!("real evidence terminal state is constrained"),
        };
        let event_id = stable_id(
            "real-verification-final",
            &[&run.id, &run.candidate_revision.clone().unwrap_or_default()],
        );
        let event = self.append_for_run(
            &run,
            &event_id,
            event_type,
            evidence.created_at,
            json!({
                "evidence": evidence.clone(),
                "evidence_content_hash": evidence.content_hash,
            }),
            ProjectionSet::default().with_run(projected),
        )?;
        if event.event_type != event_type
            || event.data.get("evidence")
                != Some(&serde_json::to_value(&evidence).map_err(|_| {
                    DomainError::validation("real final evidence cannot be serialized")
                })?)
        {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "terminal real verification event contains different evidence",
            ));
        }
        let snapshot = self.snapshot(&run.id)?;
        if snapshot != self.replay(&run.id)? {
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "real terminal projection does not match event replay",
            ));
        }
        let (replayed, results) =
            replay_real_records(&self.store, &run.id, &request.artifact_root)?;
        if replayed != evidence {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "persisted real evidence differs from the prepared terminal decision",
            ));
        }
        Ok(RealFinalization {
            run: required_run(&snapshot, &run.id)?,
            evidence,
            results,
            evidence_path,
        })
    }

    pub fn finalize(&mut self, request: VerificationRequest) -> DomainResult<Finalization> {
        self.finalize_with(&IndependentEvaluator, request)
    }

    pub fn finalize_with(
        &mut self,
        engine: &dyn VerificationEngine,
        request: VerificationRequest,
    ) -> DomainResult<Finalization> {
        let snapshot = self.snapshot(&request.run.id)?;
        let run = required_run(&snapshot, &request.run.id)?;
        let evidence_path = request.artifact_root.join("evidence.json");
        if matches!(run.state, RunState::Completed | RunState::Failed) {
            let evidence = replay(&self.store, &run.id, &request.artifact_root)?;
            return Ok(Finalization {
                run,
                evidence,
                evidence_path,
            });
        }
        if run.state != RunState::Verifying {
            return Err(invalid_transition(
                "only a candidate-pinned verifying Run can finalize",
            ));
        }
        let mut durable_request = request.clone();
        durable_request.run = run.clone();
        durable_request.tasks = snapshot.tasks;
        durable_request.sessions = snapshot.sessions;
        let report = engine.evaluate(&self.store, &durable_request)?;
        let terminal_state = report.terminal_state();
        let evidence = prepare_evidence(&report, &durable_request, terminal_state)?;
        let mut projected = run.clone();
        projected.transition_to(terminal_state, durable_request.evaluated_at)?;
        let event_type = match terminal_state {
            RunState::Completed => "verification.completed",
            RunState::Failed => "verification.failed",
            _ => unreachable!("report terminal state is constrained"),
        };
        let event_id = stable_id(
            "verification-final",
            &[&run.id, &run.candidate_revision.clone().unwrap_or_default()],
        );
        let event = self.append_for_run(
            &run,
            &event_id,
            event_type,
            durable_request.evaluated_at,
            json!({
                "evidence": evidence.clone(),
                "evidence_content_hash": evidence.content_hash,
            }),
            ProjectionSet::default().with_run(projected),
        )?;
        if event.event_type != event_type
            || event.data.get("evidence")
                != Some(&serde_json::to_value(&evidence).map_err(|_| {
                    DomainError::validation("final evidence cannot be serialized for verification")
                })?)
        {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "terminal event returned for this request contains different evidence",
            ));
        }
        let snapshot = self.snapshot(&run.id)?;
        if snapshot != self.replay(&run.id)? {
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "terminal projection does not match verified event replay",
            ));
        }
        let evidence = replay(&self.store, &run.id, &request.artifact_root)?;
        Ok(Finalization {
            run: required_run(&snapshot, &run.id)?,
            evidence,
            evidence_path,
        })
    }

    fn append_for_run(
        &mut self,
        run: &Run,
        event_id: &str,
        event_type: &str,
        at: OffsetDateTime,
        data: Value,
        projections: ProjectionSet,
    ) -> DomainResult<Event> {
        let mut event = NewEvent::new(
            event_id,
            &run.id,
            event_type,
            at,
            "sintera-coordinator",
            &run.base_revision,
        )
        .with_request_id(format!("request-{event_id}"));
        if let Some(candidate) = &run.candidate_revision {
            event = event.with_candidate_revision(candidate);
        }
        event.data = data;
        self.store
            .append_event(event, projections)
            .map_err(map_storage)
    }
}

pub fn replay_real(
    store: &Store,
    run_id: &str,
    artifact_root: &Path,
) -> DomainResult<EvidenceBundleV2> {
    replay_real_records(store, run_id, artifact_root).map(|(evidence, _)| evidence)
}

fn replay_real_records(
    store: &Store,
    run_id: &str,
    artifact_root: &Path,
) -> DomainResult<(EvidenceBundleV2, Vec<EvaluatorResult>)> {
    let events = store.events(run_id).map_err(map_storage)?;
    let snapshot = store.replay_run(run_id).map_err(map_storage)?;
    let run = required_run(&snapshot, run_id)?;
    let terminal: Vec<&Event> = events
        .iter()
        .filter(|event| {
            matches!(
                event.event_type.as_str(),
                "verification.completed" | "verification.failed"
            )
        })
        .collect();
    if terminal.len() != 1 {
        return Err(invalid_transition(
            "real evidence replay requires exactly one terminal verification event",
        ));
    }
    let terminal = terminal[0];
    let expected_event = match run.state {
        RunState::Completed => "verification.completed",
        RunState::Failed => "verification.failed",
        _ => {
            return Err(DomainError::new(
                ErrorCode::EvidenceImmutable,
                "real terminal evidence does not match the Run projection",
            ));
        }
    };
    if terminal.event_type != expected_event
        || terminal.candidate_revision != run.candidate_revision
        || terminal.base_revision != run.base_revision
    {
        return Err(DomainError::new(
            ErrorCode::EvidenceImmutable,
            "real terminal event identity does not match the Run",
        ));
    }
    let embedded: EvidenceBundleV2 =
        serde_json::from_value(terminal.data.get("evidence").cloned().ok_or_else(|| {
            DomainError::new(
                ErrorCode::EvidenceImmutable,
                "terminal event has no real evidence",
            )
        })?)
        .map_err(|_| {
            DomainError::new(
                ErrorCode::EvidenceImmutable,
                "terminal event evidence is not evidence-bundle.v2",
            )
        })?;
    let results = verify_real_evidence(&run, artifact_root, &embedded, &events, terminal.sequence)?;
    Ok((embedded, results))
}

fn changed_graph_projections(before: &RunSnapshot, graph: &TaskGraph) -> ProjectionSet {
    let mut projections = ProjectionSet::default();
    for task in graph.tasks() {
        if before.tasks.iter().find(|old| old.id == task.id) != Some(&task) {
            projections = projections.with_task(task);
        }
    }
    projections
}

fn required_run(snapshot: &RunSnapshot, run_id: &str) -> DomainResult<Run> {
    snapshot.run.clone().ok_or_else(|| not_found("Run", run_id))
}

fn required_task(snapshot: &RunSnapshot, task_id: &str) -> DomainResult<Task> {
    snapshot
        .tasks
        .iter()
        .find(|task| task.id == task_id)
        .cloned()
        .ok_or_else(|| not_found("Task", task_id))
}

fn required_session(snapshot: &RunSnapshot, session_id: &str) -> DomainResult<AgentSession> {
    snapshot
        .sessions
        .iter()
        .find(|session| session.id == session_id)
        .cloned()
        .ok_or_else(|| not_found("AgentSession", session_id))
}

fn ensure_current_identity(task: &Task, session_id: &str, generation: u64) -> DomainResult<()> {
    if task.claimed_by.as_deref() != Some(session_id) || task.attempt != generation {
        return Err(lease_lost(
            "session or generation is not current for the Task",
        ));
    }
    Ok(())
}

fn stable_id(prefix: &str, parts: &[&str]) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    format!("{prefix}-{:x}", digest.finalize())
}

fn map_storage(error: StorageError) -> DomainError {
    match error {
        StorageError::Domain(error) => error,
        other => DomainError::new(ErrorCode::ExecutionFailed, other.to_string()),
    }
}

fn not_found(entity: &str, id: &str) -> DomainError {
    DomainError::new(ErrorCode::NotFound, format!("unknown {entity}.id: {id}"))
}

fn invalid_transition(message: impl Into<String>) -> DomainError {
    DomainError::new(ErrorCode::InvalidTransition, message)
}

fn lease_lost(message: impl Into<String>) -> DomainError {
    DomainError::new(ErrorCode::LeaseLost, message)
}
