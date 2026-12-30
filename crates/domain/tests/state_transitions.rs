use sintera_domain::{
    AgentSession, AgentSessionState, DomainError, ErrorCode, Lease, LeaseReleaseReason,
    OffsetDateTime, Run, RunState, Task, TaskRole, TaskState,
};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const CANDIDATE: &str = "abcdef0123456789abcdef0123456789abcdef01";
const OTHER: &str = "1111111111111111111111111111111111111111";

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).unwrap()
}

fn run() -> Run {
    Run::new(
        "run-1",
        "Fix the fixture",
        "/fixture/repository",
        BASE,
        2,
        2,
        at(0),
    )
    .unwrap()
}

fn run_in_state(state: RunState) -> Run {
    let mut run = run();
    let steps: &[RunState] = match state {
        RunState::Pending => &[],
        RunState::Admitted => &[RunState::Admitted],
        RunState::Planning => &[RunState::Admitted, RunState::Planning],
        RunState::Running => &[RunState::Admitted, RunState::Planning, RunState::Running],
        RunState::Paused => &[
            RunState::Admitted,
            RunState::Planning,
            RunState::Running,
            RunState::Paused,
        ],
        RunState::Verifying => &[RunState::Admitted, RunState::Planning, RunState::Running],
        RunState::Cancelling => &[
            RunState::Admitted,
            RunState::Planning,
            RunState::Running,
            RunState::Cancelling,
        ],
        RunState::Completed => &[RunState::Admitted, RunState::Planning, RunState::Running],
        RunState::Failed => &[RunState::Failed],
        RunState::Cancelled => &[RunState::Cancelled],
    };
    for next in steps {
        run.transition_to(*next, at(1)).unwrap();
    }
    match state {
        RunState::Verifying => run.begin_verification(CANDIDATE, at(2)).unwrap(),
        RunState::Completed => {
            run.begin_verification(CANDIDATE, at(2)).unwrap();
            run.transition_to(RunState::Completed, at(3)).unwrap();
        }
        _ => {}
    }
    run
}

#[test]
fn run_transition_table_is_complete_and_fail_closed() {
    use RunState::{
        Admitted, Cancelled, Cancelling, Completed, Failed, Paused, Pending, Planning, Running,
        Verifying,
    };
    let states = [
        Pending, Admitted, Planning, Running, Paused, Verifying, Cancelling, Completed, Failed,
        Cancelled,
    ];
    let allowed = [
        (Pending, Admitted),
        (Pending, Cancelled),
        (Pending, Failed),
        (Admitted, Planning),
        (Admitted, Cancelled),
        (Admitted, Failed),
        (Planning, Running),
        (Planning, Cancelled),
        (Planning, Failed),
        (Running, Paused),
        (Running, Verifying),
        (Running, Cancelling),
        (Running, Failed),
        (Paused, Running),
        (Paused, Cancelling),
        (Paused, Failed),
        (Verifying, Completed),
        (Verifying, Failed),
        (Verifying, Cancelling),
        (Cancelling, Cancelled),
        (Cancelling, Failed),
    ];

    for from in states {
        for to in states {
            let mut candidate = run_in_state(from);
            let result = if to == Verifying {
                candidate.begin_verification(CANDIDATE, at(10))
            } else {
                candidate.transition_to(to, at(10))
            };
            if allowed.contains(&(from, to)) {
                assert_eq!(candidate.state, to, "{from:?} -> {to:?}");
                assert!(result.is_ok(), "{from:?} -> {to:?}: {result:?}");
            } else {
                assert_eq!(candidate.state, from, "{from:?} -> {to:?}");
                assert_eq!(
                    result.unwrap_err().code(),
                    ErrorCode::InvalidTransition,
                    "{from:?} -> {to:?}"
                );
            }
        }
    }
}

#[test]
fn run_candidate_is_required_and_immutable_and_terminal_time_is_recorded() {
    let mut run = run_in_state(RunState::Running);
    assert_eq!(
        run.transition_to(RunState::Verifying, at(1))
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );

    run.begin_verification(CANDIDATE, at(2)).unwrap();
    assert_eq!(run.candidate_revision.as_deref(), Some(CANDIDATE));
    assert_eq!(
        run.begin_verification(OTHER, at(3)).unwrap_err().code(),
        ErrorCode::CandidateRevisionMismatch
    );
    assert_eq!(run.candidate_revision.as_deref(), Some(CANDIDATE));

    run.transition_to(RunState::Completed, at(4)).unwrap();
    assert_eq!(run.finished_at, Some(at(4)));
    assert_eq!(
        run.transition_to(RunState::Running, at(5))
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );
}

#[test]
fn run_and_task_constructors_validate_contract_fields() {
    assert_eq!(
        Run::new("run", "brief", "/repo", "not-a-revision", 1, 0, at(0))
            .unwrap_err()
            .code(),
        ErrorCode::ContractValidationFailed
    );
    assert_eq!(
        Run::new("run", "brief", "/repo", BASE, 0, 0, at(0))
            .unwrap_err()
            .code(),
        ErrorCode::ContractValidationFailed
    );
    assert_eq!(
        Task::new(
            "task",
            "run",
            "INVALID KEY",
            "description",
            vec![],
            TaskRole::Worker,
        )
        .unwrap_err()
        .code(),
        ErrorCode::ContractValidationFailed
    );
}

fn task(id: &str, dependencies: &[&str]) -> Task {
    Task::new(
        id,
        "run-1",
        id,
        "deterministic task",
        dependencies
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        TaskRole::Worker,
    )
    .unwrap()
}

fn task_in_state(state: TaskState) -> Task {
    let mut task = task("task-1", &[]);
    match state {
        TaskState::Pending => {}
        TaskState::Ready => task.transition_to(TaskState::Ready).unwrap(),
        TaskState::Leased => {
            task.transition_to(TaskState::Ready).unwrap();
            task.claim("lease-1", "session-1").unwrap();
        }
        TaskState::Running => {
            task.transition_to(TaskState::Ready).unwrap();
            task.claim("lease-1", "session-1").unwrap();
            task.transition_to(TaskState::Running).unwrap();
        }
        TaskState::RetryWait => {
            task.transition_to(TaskState::Ready).unwrap();
            task.claim("lease-1", "session-1").unwrap();
            task.transition_to(TaskState::Running).unwrap();
            task.retry_or_fail(2).unwrap();
        }
        TaskState::Succeeded => {
            task.transition_to(TaskState::Ready).unwrap();
            task.claim("lease-1", "session-1").unwrap();
            task.transition_to(TaskState::Running).unwrap();
            task.complete("result-1").unwrap();
        }
        TaskState::Failed => task.transition_to(TaskState::Failed).unwrap(),
        TaskState::Blocked => task.transition_to(TaskState::Blocked).unwrap(),
        TaskState::Cancelled => task.transition_to(TaskState::Cancelled).unwrap(),
    }
    task
}

#[test]
fn task_transition_table_is_complete_and_fail_closed() {
    use TaskState::{
        Blocked, Cancelled, Failed, Leased, Pending, Ready, RetryWait, Running, Succeeded,
    };
    let states = [
        Pending, Ready, Leased, Running, RetryWait, Blocked, Succeeded, Failed, Cancelled,
    ];
    let allowed = [
        (Pending, Ready),
        (Pending, Blocked),
        (Pending, Cancelled),
        (Pending, Failed),
        (Ready, Leased),
        (Ready, Blocked),
        (Ready, Cancelled),
        (Leased, Running),
        (Leased, RetryWait),
        (Leased, Cancelled),
        (Leased, Failed),
        (Running, Succeeded),
        (Running, RetryWait),
        (Running, Blocked),
        (Running, Cancelled),
        (Running, Failed),
        (RetryWait, Ready),
        (RetryWait, Failed),
        (RetryWait, Cancelled),
        (Blocked, Ready),
        (Blocked, Failed),
        (Blocked, Cancelled),
    ];

    for from in states {
        for to in states {
            let mut candidate = task_in_state(from);
            let result = match to {
                Leased => candidate.claim("lease-2", "session-2").map(|_| ()),
                RetryWait => candidate.retry_or_fail(2),
                Succeeded => candidate.complete("result-2"),
                _ => candidate.transition_to(to),
            };
            if allowed.contains(&(from, to)) {
                assert_eq!(candidate.state, to, "{from:?} -> {to:?}");
                assert!(result.is_ok(), "{from:?} -> {to:?}: {result:?}");
            } else {
                assert_eq!(candidate.state, from, "{from:?} -> {to:?}");
                assert_eq!(
                    result.unwrap_err().code(),
                    ErrorCode::InvalidTransition,
                    "{from:?} -> {to:?}"
                );
            }
        }
    }
}

#[test]
fn task_success_requires_a_result_through_the_guarded_operation() {
    let mut task = task_in_state(TaskState::Running);
    assert_eq!(
        task.transition_to(TaskState::Succeeded).unwrap_err().code(),
        ErrorCode::InvalidTransition
    );
    assert_eq!(task.state, TaskState::Running);
    assert_eq!(task.result_id, None);

    task.complete("result-1").unwrap();
    assert_eq!(task.state, TaskState::Succeeded);
    assert_eq!(task.result_id.as_deref(), Some("result-1"));
}

#[test]
fn claims_increment_attempt_and_recovery_budget_is_bounded() {
    let mut task = task("task-1", &[]);
    task.transition_to(TaskState::Ready).unwrap();
    assert_eq!(task.attempt, 0);

    assert_eq!(task.claim("lease-1", "session-1").unwrap(), 1);
    assert_eq!(task.lease_id.as_deref(), Some("lease-1"));
    assert_eq!(task.claimed_by.as_deref(), Some("session-1"));
    task.transition_to(TaskState::Running).unwrap();
    task.retry_or_fail(2).unwrap();
    assert_eq!(task.attempt, 1);

    task.transition_to(TaskState::Ready).unwrap();
    assert_eq!(task.claim("lease-2", "session-2").unwrap(), 2);
    task.transition_to(TaskState::Running).unwrap();
    task.retry_or_fail(2).unwrap();
    task.transition_to(TaskState::Ready).unwrap();
    assert_eq!(task.claim("lease-3", "session-3").unwrap(), 3);
    task.transition_to(TaskState::Running).unwrap();

    let error = task.retry_or_fail(2).unwrap_err();
    assert_eq!(error.code(), ErrorCode::RecoveryBudgetExhausted);
    assert_eq!(task.state, TaskState::Failed);
    assert_eq!(task.attempt, 3);
}

fn session(state: AgentSessionState) -> AgentSession {
    let mut session = AgentSession::new(
        "session-1",
        "task-1",
        1,
        TaskRole::Worker,
        "deterministic-provider",
        "fixture-model",
        "worker-harness",
        at(0),
    )
    .unwrap();
    let steps: &[AgentSessionState] = match state {
        AgentSessionState::Starting => &[],
        AgentSessionState::Active => &[AgentSessionState::Active],
        AgentSessionState::Stale => &[AgentSessionState::Active, AgentSessionState::Stale],
        AgentSessionState::Terminating => {
            &[AgentSessionState::Active, AgentSessionState::Terminating]
        }
        AgentSessionState::Completed => &[AgentSessionState::Active, AgentSessionState::Completed],
        AgentSessionState::Failed => &[AgentSessionState::Failed],
        AgentSessionState::Retired => &[
            AgentSessionState::Active,
            AgentSessionState::Stale,
            AgentSessionState::Retired,
        ],
    };
    for next in steps {
        session.transition_to(*next, at(1)).unwrap();
    }
    session
}

#[test]
fn agent_session_transition_table_is_complete_and_fail_closed() {
    use AgentSessionState::{Active, Completed, Failed, Retired, Stale, Starting, Terminating};
    let states = [
        Starting,
        Active,
        Stale,
        Terminating,
        Completed,
        Failed,
        Retired,
    ];
    let allowed = [
        (Starting, Active),
        (Starting, Failed),
        (Starting, Stale),
        (Active, Completed),
        (Active, Stale),
        (Active, Terminating),
        (Active, Failed),
        (Stale, Retired),
        (Terminating, Retired),
        (Terminating, Completed),
    ];

    for from in states {
        for to in states {
            let mut candidate = session(from);
            let result = candidate.transition_to(to, at(10));
            if allowed.contains(&(from, to)) {
                assert_eq!(candidate.state, to, "{from:?} -> {to:?}");
                assert!(result.is_ok(), "{from:?} -> {to:?}: {result:?}");
            } else {
                assert_eq!(candidate.state, from, "{from:?} -> {to:?}");
                assert_eq!(
                    result.unwrap_err().code(),
                    ErrorCode::InvalidTransition,
                    "{from:?} -> {to:?}"
                );
            }
        }
    }
}

#[test]
fn only_current_active_session_can_heartbeat_or_submit() {
    let mut session = session(AgentSessionState::Active);
    session.heartbeat(1, at(2)).unwrap();
    assert_eq!(session.last_heartbeat, Some(at(2)));
    assert!(session.can_submit(1).is_ok());
    assert_eq!(
        session.heartbeat(0, at(3)).unwrap_err().code(),
        ErrorCode::LeaseLost
    );
    assert_eq!(
        session.can_submit(2).unwrap_err().code(),
        ErrorCode::LeaseLost
    );

    session
        .transition_to(AgentSessionState::Stale, at(4))
        .unwrap();
    assert_eq!(
        session.heartbeat(1, at(5)).unwrap_err().code(),
        ErrorCode::InvalidTransition
    );
    assert_eq!(
        session.can_submit(1).unwrap_err().code(),
        ErrorCode::InvalidTransition
    );
}

#[test]
fn lease_expiry_release_and_generation_rules_are_enforced() {
    let active = session(AgentSessionState::Active);
    let mut lease = Lease::new("lease-1", "task-1", "session-1", 1, at(10)).unwrap();
    assert!(lease.is_active(at(9)));
    assert!(!lease.is_active(at(10)));

    lease.renew(&active, 1, at(1), at(20)).unwrap();
    assert_eq!(lease.expires_at, at(20));
    assert_eq!(
        lease.renew(&active, 0, at(2), at(30)).unwrap_err().code(),
        ErrorCode::LeaseLost
    );
    assert_eq!(lease.expires_at, at(20));
    assert_eq!(
        lease.renew(&active, 1, at(21), at(30)).unwrap_err().code(),
        ErrorCode::LeaseLost
    );

    lease.release(LeaseReleaseReason::Stale, at(22)).unwrap();
    assert_eq!(lease.released_at, Some(at(22)));
    assert_eq!(lease.release_reason, Some(LeaseReleaseReason::Stale));
    assert!(!lease.is_active(at(22)));
    assert_eq!(
        lease
            .release(LeaseReleaseReason::Completed, at(23))
            .unwrap_err()
            .code(),
        ErrorCode::InvalidTransition
    );
}

#[test]
fn stable_error_codes_match_the_versioned_domain_vocabulary() {
    let cases = [
        (ErrorCode::InvalidTransition, "invalid_transition"),
        (ErrorCode::DependencyCycle, "dependency_cycle"),
        (ErrorCode::DuplicateTaskKey, "duplicate_task_key"),
        (
            ErrorCode::SchemaVersionUnsupported,
            "schema_version_unsupported",
        ),
        (
            ErrorCode::ContractValidationFailed,
            "contract_validation_failed",
        ),
        (ErrorCode::NotFound, "not_found"),
        (ErrorCode::PolicyDenied, "policy_denied"),
        (ErrorCode::LeaseLost, "lease_lost"),
        (
            ErrorCode::RecoveryBudgetExhausted,
            "recovery_budget_exhausted",
        ),
        (
            ErrorCode::CandidateRevisionMismatch,
            "candidate_revision_mismatch",
        ),
        (ErrorCode::EvidenceImmutable, "evidence_immutable"),
        (ErrorCode::ProcessTimeout, "process_timeout"),
        (ErrorCode::ExecutionFailed, "execution_failed"),
        (ErrorCode::PromotionGateFailed, "promotion_gate_failed"),
    ];
    for (code, expected) in cases {
        assert_eq!(code.as_str(), expected);
        let error = DomainError::new(code, expected);
        assert_eq!(error.code(), code);
        assert_eq!(error.to_string(), format!("{expected}: {expected}"));
    }
}
