mod common;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;
use sintera_domain::{
    DomainError, DomainResult, ErrorCode, Event, ExecutionPolicy, NewEvent, OffsetDateTime,
};
use sintera_tools::{
    ApprovalDecision, ApprovalGrant, AuditSink, MemoryAudit, ToolCall, ToolGateway,
    ToolResultStatus,
};

use common::{Fixture, call, policy};

fn grant(call: &ToolCall, policy: &ExecutionPolicy, id: &str) -> ApprovalGrant {
    let now = OffsetDateTime::now_utc();
    ApprovalGrant {
        schema_version: "1.0".into(),
        approval_id: id.into(),
        decision: ApprovalDecision::Approved,
        tool_call_id: call.call_id.clone(),
        request_hash: call.request_hash.clone(),
        run_id: call.run_id.clone(),
        session_id: call.session_id.clone(),
        generation: call.generation,
        candidate_revision: call.candidate_revision.clone(),
        policy_hash: policy.content_hash.clone(),
        operator: "local-operator".into(),
        nonce: format!("nonce-{id}-0123456789"),
        decided_at: now,
        expires_at: now + Duration::from_secs(60),
        grant_hash: String::new(),
    }
    .seal()
    .unwrap()
}

fn approval_policy() -> ExecutionPolicy {
    let mut policy = policy();
    policy.approvals.required_for = vec!["write".into(), "patch".into(), "command".into()];
    policy.seal().unwrap()
}

#[test]
fn one_exact_grant_authorizes_once_and_replay_is_denied() {
    let fixture = Fixture::new();
    let policy = approval_policy();
    let (gateway, audit) = fixture.gateway(policy.clone());
    let call = call(
        "write",
        json!({"path": "src/approved.txt", "content": "approved\n"}),
    );
    let missing = gateway.dispatch(call.clone(), None).unwrap();
    assert_eq!(missing.status, ToolResultStatus::Denied);
    assert_eq!(missing.policy_decision.reason_code, "approval_required");

    let grant = grant(&call, &policy, "approval-once");
    gateway.approve(grant.clone()).unwrap();
    let allowed = gateway
        .dispatch(call.clone(), Some(&grant.approval_id))
        .unwrap();
    assert_eq!(allowed.status, ToolResultStatus::Succeeded);
    assert_eq!(
        allowed.policy_decision.approval_id,
        Some(grant.approval_id.clone())
    );
    let replay = gateway.dispatch(call, Some(&grant.approval_id)).unwrap();
    assert_eq!(replay.status, ToolResultStatus::Denied);
    assert_eq!(replay.policy_decision.reason_code, "approval_replayed");
    assert_eq!(
        fs::read_to_string(fixture.worktree.path().join("src/approved.txt")).unwrap(),
        "approved\n"
    );
    assert_eq!(
        audit
            .events()
            .iter()
            .filter(|event| event.event_type == "tool.call.intent_recorded")
            .count(),
        1
    );
}

#[test]
fn modified_expired_denied_and_cross_context_grants_never_authorize() {
    let fixture = Fixture::new();
    let policy = approval_policy();
    let (gateway, _) = fixture.gateway(policy.clone());
    let original = call(
        "write",
        json!({"path": "src/bound.txt", "content": "original"}),
    );
    let original_grant = grant(&original, &policy, "approval-original");
    gateway.approve(original_grant.clone()).unwrap();
    let mut modified = original.clone();
    modified.arguments["content"] = json!("modified");
    modified.request_hash.clear();
    let modified = modified.seal().unwrap();
    let result = gateway
        .dispatch(modified, Some(&original_grant.approval_id))
        .unwrap();
    assert_eq!(result.policy_decision.reason_code, "approval_mismatch");

    let mut expired = grant(&original, &policy, "approval-expired");
    expired.decided_at = OffsetDateTime::now_utc() - Duration::from_secs(20);
    expired.expires_at = OffsetDateTime::now_utc() - Duration::from_secs(1);
    expired.grant_hash.clear();
    let expired = expired.seal().unwrap();
    gateway.approve(expired.clone()).unwrap();
    let result = gateway
        .dispatch(original.clone(), Some(&expired.approval_id))
        .unwrap();
    assert_eq!(result.policy_decision.reason_code, "approval_expired");

    let mut denied = grant(&original, &policy, "approval-denied");
    denied.decision = ApprovalDecision::Denied;
    denied.grant_hash.clear();
    let denied = denied.seal().unwrap();
    gateway.approve(denied.clone()).unwrap();
    let result = gateway
        .dispatch(original.clone(), Some(&denied.approval_id))
        .unwrap();
    assert_eq!(result.policy_decision.reason_code, "approval_denied");

    let mut cross_context = Vec::new();
    for id in ["run", "session", "generation", "candidate", "policy"] {
        let mut changed = grant(&original, &policy, &format!("approval-cross-{id}"));
        match id {
            "run" => changed.run_id = "another-run".into(),
            "session" => changed.session_id = "another-session".into(),
            "generation" => changed.generation = 2,
            "candidate" => changed.candidate_revision = Some("ab".repeat(20)),
            "policy" => changed.policy_hash = "cd".repeat(32),
            _ => unreachable!(),
        }
        changed.grant_hash.clear();
        cross_context.push(changed.seal().unwrap());
    }
    for changed in cross_context {
        gateway.approve(changed.clone()).unwrap();
        let result = gateway
            .dispatch(original.clone(), Some(&changed.approval_id))
            .unwrap();
        assert_eq!(result.status, ToolResultStatus::Denied);
        assert_eq!(result.policy_decision.reason_code, "approval_mismatch");
    }
    assert!(!fixture.worktree.path().join("src/bound.txt").exists());
}

#[test]
fn self_issued_tampered_and_overlong_grants_are_rejected() {
    let fixture = Fixture::new();
    let policy = approval_policy();
    let (gateway, _) = fixture.gateway(policy.clone());
    let call = call("write", json!({"path": "src/self.txt", "content": "no"}));
    let mut self_issued = grant(&call, &policy, "approval-self");
    self_issued.operator = "worker".into();
    self_issued.grant_hash.clear();
    assert!(self_issued.seal().is_err());

    let mut tampered = grant(&call, &policy, "approval-tampered");
    tampered.request_hash = "00".repeat(32);
    let error = gateway.approve(tampered).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContractValidationFailed);

    let mut overlong = grant(&call, &policy, "approval-overlong");
    overlong.expires_at = overlong.decided_at + Duration::from_secs(301);
    overlong.grant_hash.clear();
    let overlong = overlong.seal().unwrap();
    assert_eq!(
        gateway.approve(overlong).unwrap_err().code(),
        ErrorCode::PolicyDenied
    );
    assert!(!fixture.worktree.path().join("src/self.txt").exists());
}

#[test]
fn concurrent_consumption_has_exactly_one_execution_intent() {
    let fixture = Fixture::new();
    let policy = approval_policy();
    let (gateway, audit) = fixture.gateway(policy.clone());
    let gateway = Arc::new(gateway);
    let call = call(
        "write",
        json!({"path": "src/concurrent.txt", "content": "one"}),
    );
    let grant = grant(&call, &policy, "approval-concurrent");
    gateway.approve(grant.clone()).unwrap();
    let mut workers = Vec::new();
    for _ in 0..2 {
        let gateway = Arc::clone(&gateway);
        let call = call.clone();
        let approval_id = grant.approval_id.clone();
        workers.push(std::thread::spawn(move || {
            gateway.dispatch(call, Some(&approval_id)).unwrap()
        }));
    }
    let outcomes = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        outcomes
            .iter()
            .filter(|result| result.status == ToolResultStatus::Succeeded)
            .count(),
        1
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|result| result.policy_decision.reason_code == "approval_replayed")
            .count(),
        1
    );
    assert_eq!(
        audit
            .events()
            .iter()
            .filter(|event| event.event_type == "tool.call.intent_recorded")
            .count(),
        1
    );
}

#[derive(Clone)]
struct FailingIntentAudit {
    inner: Arc<MemoryAudit>,
    fail: Arc<AtomicBool>,
}

impl AuditSink for FailingIntentAudit {
    fn record(&self, event: NewEvent) -> DomainResult<Event> {
        if event.event_type == "tool.call.intent_recorded"
            && self.fail.swap(false, Ordering::SeqCst)
        {
            return Err(DomainError::new(
                ErrorCode::ExecutionFailed,
                "simulated consumption/intent crash",
            ));
        }
        self.inner.record(event)
    }
}

#[test]
fn intent_failure_consumes_fail_closed_without_a_write_or_replay() {
    let fixture = Fixture::new();
    let policy = approval_policy();
    let inner = Arc::new(MemoryAudit::new());
    let fail = Arc::new(AtomicBool::new(true));
    let audit = Arc::new(FailingIntentAudit { inner, fail });
    let gateway = ToolGateway::new(fixture.worktree.clone(), policy.clone(), audit).unwrap();
    let call = call(
        "write",
        json!({"path": "src/crash.txt", "content": "must-not-write"}),
    );
    let grant = grant(&call, &policy, "approval-crash");
    gateway.approve(grant.clone()).unwrap();
    gateway
        .dispatch(call.clone(), Some(&grant.approval_id))
        .unwrap_err();
    assert!(!fixture.worktree.path().join("src/crash.txt").exists());
    let replay = gateway.dispatch(call, Some(&grant.approval_id)).unwrap();
    assert_eq!(replay.status, ToolResultStatus::Denied);
    assert_eq!(replay.policy_decision.reason_code, "approval_replayed");
}
