use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::Digest;
use sintera_domain::{ErrorCode, Event, ExecutionPolicy, NewEvent, OffsetDateTime};
use sintera_providers::CancellationToken;
use sintera_worktree::Worktree;

use crate::filesystem;
use crate::path::{GuardedRoot, PathAccess, PathKind, SafePath, validate_path};
use crate::process;
use crate::{
    ApprovalDecision, ApprovalGrant, AuditSink, NativeToolRegistry, PolicyDecision, PolicyEffect,
    SideEffect, ToolArtifact, ToolCall, ToolError, ToolResult, ToolResultStatus, ToolSchema,
};

#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_attempts: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self { max_attempts: 1 }
    }
}

#[derive(Debug, Default)]
struct State {
    approvals: HashMap<String, ApprovalGrant>,
    consumed: std::collections::HashSet<String>,
    results: HashMap<String, ToolResult>,
    calls: HashMap<String, u64>,
}

pub struct ToolGateway {
    worktree: Worktree,
    root: GuardedRoot,
    policy: ExecutionPolicy,
    registry: NativeToolRegistry,
    audit: Arc<dyn AuditSink>,
    state: Mutex<State>,
    #[cfg(test)]
    test_read_failures: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    test_deadlines_expired: std::sync::atomic::AtomicBool,
}

impl std::fmt::Debug for ToolGateway {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ToolGateway")
            .field("worktree", &self.worktree.path())
            .field("policy_hash", &self.policy.content_hash)
            .finish_non_exhaustive()
    }
}

impl ToolGateway {
    pub fn new(
        worktree: Worktree,
        policy: ExecutionPolicy,
        audit: Arc<dyn AuditSink>,
    ) -> Result<Self, ToolError> {
        policy.validate()?;
        let root = GuardedRoot::new(&worktree).map_err(|reason| {
            ToolError::new(
                ErrorCode::PolicyDenied,
                format!("worktree validation failed: {reason}"),
            )
        })?;
        Ok(Self {
            worktree,
            root,
            policy,
            registry: NativeToolRegistry::new()?,
            audit,
            state: Mutex::new(State::default()),
            #[cfg(test)]
            test_read_failures: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            test_deadlines_expired: std::sync::atomic::AtomicBool::new(false),
        })
    }

    pub fn registry(&self) -> &NativeToolRegistry {
        &self.registry
    }

    #[cfg(test)]
    fn fail_next_read_for_test(&self) {
        self.test_read_failures
            .store(1, std::sync::atomic::Ordering::SeqCst);
    }

    #[cfg(test)]
    fn expire_deadlines_for_test(&self) {
        self.test_deadlines_expired
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn approve(&self, grant: ApprovalGrant) -> Result<(), ToolError> {
        grant.validate()?;
        let lifetime = grant.expires_at - grant.decided_at;
        if lifetime > time::Duration::seconds(self.policy.approvals.max_lifetime_seconds as i64) {
            return Err(ToolError::new(
                ErrorCode::PolicyDenied,
                "approval exceeds the execution-policy lifetime",
            ));
        }
        let mut state = self.lock_state()?;
        if state.approvals.contains_key(&grant.approval_id)
            || state
                .approvals
                .values()
                .any(|existing| existing.grant_hash == grant.grant_hash)
        {
            return Err(ToolError::new(
                ErrorCode::PolicyDenied,
                "approval identity or grant hash is already registered",
            ));
        }
        let event = self.event(
            &grant.run_id,
            "approval.granted",
            "local-operator",
            Some(&grant.tool_call_id),
            grant.candidate_revision.as_deref(),
            json!({
                "approval_id": grant.approval_id,
                "request_hash": grant.request_hash,
                "grant_hash": grant.grant_hash,
                "decision": grant.decision,
            }),
        )?;
        self.audit.record(event)?;
        state.approvals.insert(grant.approval_id.clone(), grant);
        Ok(())
    }

    pub fn dispatch(
        &self,
        call: ToolCall,
        approval_id: Option<&str>,
    ) -> Result<ToolResult, ToolError> {
        self.dispatch_with_retry(
            call,
            approval_id,
            &CancellationToken::new(),
            RetryPolicy::default(),
        )
    }

    pub fn dispatch_cancellable(
        &self,
        call: ToolCall,
        approval_id: Option<&str>,
        cancellation: &CancellationToken,
    ) -> Result<ToolResult, ToolError> {
        self.dispatch_with_retry(call, approval_id, cancellation, RetryPolicy::default())
    }

    pub fn dispatch_with_retry(
        &self,
        call: ToolCall,
        approval_id: Option<&str>,
        cancellation: &CancellationToken,
        retry: RetryPolicy,
    ) -> Result<ToolResult, ToolError> {
        call.validate()?;
        let schema = self
            .registry
            .get(&call.tool_name, &call.tool_contract_version)?
            .clone();
        let mut state = self.lock_state()?;
        let count = state.calls.entry(call.run_id.clone()).or_insert(0);
        if *count >= self.policy.limits.max_tool_calls {
            return self.denied_result(&call, None, "budget_exhausted", 1, false);
        }
        *count += 1;
        let attempts = if schema.side_effect == SideEffect::ReadOnlyIdempotent {
            retry.max_attempts.clamp(1, 8)
        } else {
            1
        };
        let mut attempt = 1_u64;
        loop {
            let evaluated = self.evaluate(&call, approval_id, &state);
            let (decision, checked) = match evaluated {
                Ok(checked) => (
                    PolicyDecision {
                        effect: PolicyEffect::Allow,
                        reason_code: "allowed".into(),
                        policy_hash: self.policy.content_hash.clone(),
                        approval_id: checked
                            .approval
                            .as_ref()
                            .map(|grant| grant.approval_id.clone()),
                        decided_at: OffsetDateTime::now_utc(),
                    },
                    checked,
                ),
                Err(denial) => {
                    let decision = PolicyDecision {
                        effect: PolicyEffect::Deny,
                        reason_code: denial.reason.into(),
                        policy_hash: self.policy.content_hash.clone(),
                        approval_id: denial.approval_id,
                        decided_at: OffsetDateTime::now_utc(),
                    };
                    self.record_evaluated(&call, &decision, attempt, attempt > 1, None)?;
                    let result = self.make_result(
                        &call,
                        decision,
                        ToolResultStatus::Denied,
                        json!({"reason_code": denial.reason}),
                        denial.reason,
                        Vec::new(),
                        OffsetDateTime::now_utc(),
                    )?;
                    self.record_completed(&call, &result, attempt, attempt > 1, false)?;
                    return Ok(result);
                }
            };
            let key = format!("{}:{}", call.run_id, call.idempotency_key);
            if let Some(previous) = state.results.get(&key).cloned() {
                if previous.request_hash != call.request_hash {
                    let conflict_decision = PolicyDecision {
                        effect: PolicyEffect::Deny,
                        reason_code: "idempotency_conflict".into(),
                        policy_hash: self.policy.content_hash.clone(),
                        approval_id: None,
                        decided_at: OffsetDateTime::now_utc(),
                    };
                    self.record_evaluated(&call, &conflict_decision, attempt, attempt > 1, None)?;
                    let result = self.make_result(
                        &call,
                        conflict_decision,
                        ToolResultStatus::Denied,
                        json!({"reason_code": "idempotency_conflict"}),
                        "idempotency_conflict",
                        Vec::new(),
                        OffsetDateTime::now_utc(),
                    )?;
                    self.record_completed(&call, &result, attempt, attempt > 1, false)?;
                    return Ok(result);
                }
                self.record_evaluated(&call, &decision, attempt, attempt > 1, None)?;
                self.record_completed(&call, &previous, attempt, attempt > 1, true)?;
                return Ok(previous);
            }
            self.record_evaluated(&call, &decision, attempt, attempt > 1, None)?;
            if cancellation.is_cancelled() {
                let result = self.make_result(
                    &call,
                    decision,
                    ToolResultStatus::Cancelled,
                    json!({"reason_code": "cancelled"}),
                    "cancelled",
                    Vec::new(),
                    OffsetDateTime::now_utc(),
                )?;
                self.record_completed(&call, &result, attempt, attempt > 1, false)?;
                return Ok(result);
            }
            if let Some(grant) = &checked.approval {
                state.consumed.insert(grant.approval_id.clone());
            }
            self.record_intent(&call, checked.approval.as_ref(), attempt)?;
            let started = OffsetDateTime::now_utc();
            let outcome = self.execute(&call, &schema, &checked, cancellation);
            let retryable = outcome.retryable && attempt < attempts;
            let result = self.make_result(
                &call,
                decision,
                outcome.status,
                outcome.data,
                outcome.reason.unwrap_or(""),
                outcome.artifacts,
                started,
            )?;
            if retryable {
                self.record_retry(&call, attempt + 1, outcome.reason.unwrap_or("io_failed"))?;
                attempt += 1;
                continue;
            }
            state.results.insert(key, result.clone());
            self.record_completed(&call, &result, attempt, attempt > 1, false)?;
            return Ok(result);
        }
    }

    fn denied_result(
        &self,
        call: &ToolCall,
        approval_id: Option<&str>,
        reason: &'static str,
        attempt: u64,
        retried: bool,
    ) -> Result<ToolResult, ToolError> {
        let decision = PolicyDecision {
            effect: PolicyEffect::Deny,
            reason_code: reason.into(),
            policy_hash: self.policy.content_hash.clone(),
            approval_id: approval_id.map(str::to_owned),
            decided_at: OffsetDateTime::now_utc(),
        };
        self.record_evaluated(call, &decision, attempt, retried, None)?;
        let result = self.make_result(
            call,
            decision,
            ToolResultStatus::Denied,
            json!({"reason_code": reason}),
            reason,
            Vec::new(),
            OffsetDateTime::now_utc(),
        )?;
        self.record_completed(call, &result, attempt, retried, false)?;
        Ok(result)
    }

    fn evaluate(
        &self,
        call: &ToolCall,
        approval_id: Option<&str>,
        state: &State,
    ) -> Result<Checked, Denial> {
        self.registry
            .validate_arguments(&call.tool_name, &call.arguments)
            .map_err(|reason| Denial::new(reason, approval_id))?;
        self.root
            .check()
            .map_err(|reason| Denial::new(reason, approval_id))?;
        let args = call
            .arguments
            .as_object()
            .ok_or_else(|| Denial::new("invalid_arguments", approval_id))?;
        let path = match call.tool_name.as_str() {
            "read" | "list" | "search" => {
                let raw = args["path"]
                    .as_str()
                    .ok_or_else(|| Denial::new("invalid_arguments", approval_id))?;
                let kind = if call.tool_name == "read" {
                    PathKind::File
                } else {
                    PathKind::FileOrDirectory
                };
                let path = validate_path(raw, &self.policy, PathAccess::Read, kind)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                self.root
                    .precheck(&path, kind)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                Some(path)
            }
            "write" => {
                let raw = args["path"]
                    .as_str()
                    .ok_or_else(|| Denial::new("invalid_arguments", approval_id))?;
                let path = validate_path(raw, &self.policy, PathAccess::Write, PathKind::File)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                self.root
                    .precheck(&path, PathKind::File)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                Some(path)
            }
            "patch" => {
                let raw = args["path"]
                    .as_str()
                    .ok_or_else(|| Denial::new("invalid_arguments", approval_id))?;
                validate_path(raw, &self.policy, PathAccess::Read, PathKind::File)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                let path = validate_path(raw, &self.policy, PathAccess::Write, PathKind::File)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                self.root
                    .precheck(&path, PathKind::File)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                Some(path)
            }
            "git_diff" => {
                let raw = args["path"]
                    .as_str()
                    .ok_or_else(|| Denial::new("invalid_arguments", approval_id))?;
                let path = validate_path(
                    raw,
                    &self.policy,
                    PathAccess::Read,
                    PathKind::FileOrDirectory,
                )
                .map_err(|reason| Denial::new(reason, approval_id))?;
                self.root
                    .precheck(&path, PathKind::FileOrDirectory)
                    .map_err(|reason| Denial::new(reason, approval_id))?;
                if args["base_revision"].as_str() != Some(self.worktree.base_revision()) {
                    return Err(Denial::new("candidate_mismatch", approval_id));
                }
                Some(path)
            }
            _ => None,
        };
        let command = if call.tool_name == "command" {
            let id = args["id"]
                .as_str()
                .ok_or_else(|| Denial::new("invalid_arguments", approval_id))?;
            let command = self
                .policy
                .commands
                .iter()
                .find(|command| command.id == id)
                .cloned()
                .ok_or_else(|| Denial::new("command_denied", approval_id))?;
            if !fixed_argument_schema(&command.argument_schema) {
                return Err(Denial::new("command_denied", approval_id));
            }
            process::verify_command_filesystem(&self.root, &self.policy)
                .map_err(|reason| Denial::new(reason, approval_id))?;
            process::verify_executable_identity(&command)
                .map_err(|reason| Denial::new(reason, approval_id))?;
            Some(command)
        } else {
            None
        };
        let approval = if self
            .policy
            .approvals
            .required_for
            .iter()
            .any(|tool| tool == &call.tool_name)
        {
            let id = approval_id.ok_or_else(|| Denial::new("approval_required", None))?;
            if state.consumed.contains(id) {
                return Err(Denial::new("approval_replayed", Some(id)));
            }
            let grant = state
                .approvals
                .get(id)
                .cloned()
                .ok_or_else(|| Denial::new("approval_mismatch", Some(id)))?;
            if grant.decision == ApprovalDecision::Denied {
                return Err(Denial::new("approval_denied", Some(id)));
            }
            let now = OffsetDateTime::now_utc();
            if now >= grant.expires_at {
                return Err(Denial::new("approval_expired", Some(id)));
            }
            if grant.decided_at > now
                || grant.tool_call_id != call.call_id
                || grant.request_hash != call.request_hash
                || grant.run_id != call.run_id
                || grant.session_id != call.session_id
                || grant.generation != call.generation
                || grant.candidate_revision != call.candidate_revision
                || grant.policy_hash != self.policy.content_hash
            {
                return Err(Denial::new("approval_mismatch", Some(id)));
            }
            Some(grant)
        } else {
            None
        };
        Ok(Checked {
            path,
            command,
            approval,
        })
    }

    fn execute(
        &self,
        call: &ToolCall,
        schema: &ToolSchema,
        checked: &Checked,
        cancellation: &CancellationToken,
    ) -> ExecutionOutcome {
        let args = call.arguments.as_object().expect("validated arguments");
        let result = match call.tool_name.as_str() {
            "read" => {
                #[cfg(test)]
                if self
                    .test_read_failures
                    .try_update(
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                        |remaining| remaining.checked_sub(1),
                    )
                    .is_ok()
                {
                    Err("io_failed")
                } else {
                    filesystem::read(
                        &self.root,
                        checked.path.as_ref().expect("read path"),
                        &self.policy,
                        cancellation,
                    )
                    .map(|data| ExecutionOutcome::success(data, Vec::new()))
                }
                #[cfg(not(test))]
                {
                    filesystem::read(
                        &self.root,
                        checked.path.as_ref().expect("read path"),
                        &self.policy,
                        cancellation,
                    )
                    .map(|data| ExecutionOutcome::success(data, Vec::new()))
                }
            }
            "list" => filesystem::list(
                &self.root,
                checked.path.as_ref().expect("list path"),
                &self.policy,
                args["max_entries"].as_u64().unwrap_or(1),
                cancellation,
                self.deadline(schema),
            )
            .map(|data| ExecutionOutcome::success(data, Vec::new())),
            "search" => filesystem::search(
                &self.root,
                checked.path.as_ref().expect("search path"),
                args["pattern"].as_str().unwrap_or_default(),
                args["max_results"].as_u64().unwrap_or(1),
                &self.policy,
                cancellation,
                self.deadline(schema),
            )
            .map(|data| ExecutionOutcome::success(data, Vec::new())),
            "write" => filesystem::write(
                &self.root,
                checked.path.as_ref().expect("write path"),
                args["content"].as_str().unwrap_or_default(),
                &self.policy,
                cancellation,
            )
            .map(|(data, artifacts)| ExecutionOutcome::success(data, artifacts)),
            "patch" => filesystem::patch(
                &self.root,
                checked.path.as_ref().expect("patch path"),
                args["old_string"].as_str().unwrap_or_default(),
                args["new_string"].as_str().unwrap_or_default(),
                &self.policy,
                cancellation,
            )
            .map(|(data, artifacts)| ExecutionOutcome::success(data, artifacts)),
            "git_inspect" => process::git_inspect(
                &self.worktree,
                args["operation"].as_str().unwrap_or_default(),
                args["max_entries"].as_u64().unwrap_or(1),
                &self.policy,
                cancellation,
            )
            .map(|data| ExecutionOutcome::success(data, Vec::new())),
            "git_diff" => process::git_diff(
                &self.worktree,
                args["base_revision"].as_str().unwrap_or_default(),
                checked.path.as_ref().expect("diff path"),
                &self.policy,
                cancellation,
            )
            .map(|data| ExecutionOutcome::success(data, Vec::new())),
            "command" => process::command(
                &self.root,
                checked.command.as_ref().expect("command policy"),
                &self.policy,
                cancellation,
            )
            .map(|output| ExecutionOutcome {
                status: if output.succeeded {
                    ToolResultStatus::Succeeded
                } else {
                    ToolResultStatus::Failed
                },
                data: output.data,
                artifacts: Vec::new(),
                reason: if output.succeeded {
                    None
                } else {
                    Some("command_failed")
                },
                retryable: false,
            }),
            _ => Err("unknown_tool"),
        };
        result.unwrap_or_else(|reason| {
            ExecutionOutcome::failure(
                reason,
                schema.side_effect == SideEffect::ReadOnlyIdempotent && reason == "io_failed",
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn make_result(
        &self,
        call: &ToolCall,
        decision: PolicyDecision,
        mut status: ToolResultStatus,
        mut data: Value,
        reason: &str,
        mut artifacts: Vec<ToolArtifact>,
        started_at: OffsetDateTime,
    ) -> Result<ToolResult, ToolError> {
        let mut diagnostics = reason.to_owned();
        let output_bytes = serde_json::to_vec(&data)
            .map_err(|_| {
                ToolError::new(
                    ErrorCode::ContractValidationFailed,
                    "tool output is not JSON",
                )
            })?
            .len()
            + diagnostics.len();
        if output_bytes > self.policy.limits.max_tool_output_bytes as usize {
            status = ToolResultStatus::Failed;
            data = json!({"reason_code": "output_limit_exceeded"});
            diagnostics = "output_limit_exceeded".into();
            artifacts.clear();
        }
        Ok(ToolResult {
            schema_version: "1.0".into(),
            call_id: call.call_id.clone(),
            request_hash: call.request_hash.clone(),
            policy_decision: decision,
            status,
            data,
            diagnostics,
            artifacts,
            started_at,
            finished_at: OffsetDateTime::now_utc(),
            content_hash: String::new(),
        }
        .seal()?)
    }

    fn record_evaluated(
        &self,
        call: &ToolCall,
        decision: &PolicyDecision,
        attempt: u64,
        retried: bool,
        previous_reason: Option<&str>,
    ) -> Result<Event, ToolError> {
        Ok(self.audit.record(self.event(
            &call.run_id,
            "tool.call.evaluated",
            "tool-gateway",
            Some(&call.call_id),
            call.candidate_revision.as_deref(),
            json!({
                "call_id": call.call_id,
                "request_hash": call.request_hash,
                "tool_name": call.tool_name,
                "tool_contract_version": call.tool_contract_version,
                "policy_decision": decision,
                "attempt": attempt,
                "retry": retried,
                "previous_reason": previous_reason,
            }),
        )?)?)
    }

    fn record_retry(
        &self,
        call: &ToolCall,
        next_attempt: u64,
        previous_reason: &str,
    ) -> Result<(), ToolError> {
        self.record_evaluated(
            call,
            &PolicyDecision {
                effect: PolicyEffect::Allow,
                reason_code: "retry_scheduled".into(),
                policy_hash: self.policy.content_hash.clone(),
                approval_id: None,
                decided_at: OffsetDateTime::now_utc(),
            },
            next_attempt,
            true,
            Some(previous_reason),
        )?;
        Ok(())
    }

    fn record_intent(
        &self,
        call: &ToolCall,
        approval: Option<&ApprovalGrant>,
        attempt: u64,
    ) -> Result<(), ToolError> {
        self.audit.record(self.event(
            &call.run_id,
            "tool.call.intent_recorded",
            "tool-gateway",
            Some(&call.call_id),
            call.candidate_revision.as_deref(),
            json!({
                "call_id": call.call_id,
                "request_hash": call.request_hash,
                "idempotency_key": call.idempotency_key,
                "approval_id": approval.map(|grant| grant.approval_id.clone()),
                "grant_hash": approval.map(|grant| grant.grant_hash.clone()),
                "consumption_identity": approval.map(|grant| format!("{}:{}", grant.approval_id, grant.request_hash)),
                "attempt": attempt,
            }),
        )?)?;
        Ok(())
    }

    fn record_completed(
        &self,
        call: &ToolCall,
        result: &ToolResult,
        attempt: u64,
        retried: bool,
        replayed: bool,
    ) -> Result<(), ToolError> {
        self.audit.record(self.event(
            &call.run_id,
            "tool.call.completed",
            "tool-gateway",
            Some(&call.call_id),
            call.candidate_revision.as_deref(),
            json!({
                "call_id": call.call_id,
                "request_hash": call.request_hash,
                "result_hash": result.content_hash,
                "status": result.status,
                "reason_code": result.data.get("reason_code"),
                "attempt": attempt,
                "retry": retried,
                "replayed": replayed,
            }),
        )?)?;
        Ok(())
    }

    fn event(
        &self,
        run_id: &str,
        event_type: &str,
        actor: &str,
        request_id: Option<&str>,
        candidate: Option<&str>,
        data: Value,
    ) -> Result<NewEvent, ToolError> {
        let mut event = NewEvent::new(
            format!("{}:{}:{}", run_id, event_type, uuidish(request_id, &data)),
            run_id,
            event_type,
            OffsetDateTime::now_utc(),
            actor,
            self.worktree.base_revision(),
        );
        event.request_id = request_id.map(str::to_owned);
        event.candidate_revision = candidate.map(str::to_owned);
        event.data = data;
        Ok(event)
    }

    fn deadline(&self, schema: &ToolSchema) -> Instant {
        #[cfg(test)]
        if self
            .test_deadlines_expired
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Instant::now();
        }
        Instant::now() + Duration::from_secs(schema.timeout_seconds)
    }

    fn lock_state(&self) -> Result<std::sync::MutexGuard<'_, State>, ToolError> {
        self.state.lock().map_err(|_| {
            ToolError::new(
                ErrorCode::ExecutionFailed,
                "tool gateway state lock is poisoned",
            )
        })
    }
}

#[derive(Debug)]
struct Checked {
    path: Option<SafePath>,
    command: Option<sintera_domain::CommandPolicy>,
    approval: Option<ApprovalGrant>,
}

#[derive(Debug)]
struct Denial {
    reason: &'static str,
    approval_id: Option<String>,
}

impl Denial {
    fn new(reason: &'static str, approval_id: Option<&str>) -> Self {
        Self {
            reason,
            approval_id: approval_id.map(str::to_owned),
        }
    }
}

#[derive(Debug)]
struct ExecutionOutcome {
    status: ToolResultStatus,
    data: Value,
    artifacts: Vec<ToolArtifact>,
    reason: Option<&'static str>,
    retryable: bool,
}

impl ExecutionOutcome {
    fn success(data: Value, artifacts: Vec<ToolArtifact>) -> Self {
        Self {
            status: ToolResultStatus::Succeeded,
            data,
            artifacts,
            reason: None,
            retryable: false,
        }
    }

    fn failure(reason: &'static str, retryable: bool) -> Self {
        Self {
            status: match reason {
                "timeout" => ToolResultStatus::Timeout,
                "cancelled" => ToolResultStatus::Cancelled,
                _ => ToolResultStatus::Failed,
            },
            data: json!({"reason_code": reason}),
            artifacts: Vec::new(),
            reason: Some(reason),
            retryable,
        }
    }
}

fn fixed_argument_schema(schema: &Value) -> bool {
    let Some(object) = schema.as_object() else {
        return false;
    };
    object.get("type").and_then(Value::as_str) == Some("object")
        && object.get("additionalProperties") == Some(&Value::Bool(false))
        && object
            .get("properties")
            .and_then(Value::as_object)
            .is_none_or(|properties| properties.is_empty())
        && object
            .get("required")
            .and_then(Value::as_array)
            .is_none_or(|required| required.is_empty())
}

fn uuidish(request_id: Option<&str>, data: &Value) -> String {
    let digest = sintera_domain::hex(&sha2::Sha256::digest(
        serde_json::to_vec(&(request_id, data)).unwrap_or_default(),
    ));
    format!(
        "{}-{}",
        OffsetDateTime::now_utc().unix_timestamp_nanos(),
        &digest[..16]
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Arc;

    use serde_json::json;
    use sintera_domain::{
        ApprovalPolicy, ExecutionPolicy, FilesystemPolicy, NetworkDefault, NetworkPolicy,
        ResourceLimits, RetentionPolicy,
    };
    use sintera_worktree::{Worktree, WorktreeManager, resolve_head};

    use super::{RetryPolicy, ToolGateway, fixed_argument_schema};
    use crate::{CancellationToken, MemoryAudit, ToolCall, ToolResultStatus};

    #[test]
    fn dynamic_argument_schemas_are_not_treated_as_fixed_commands() {
        assert!(fixed_argument_schema(&json!({
            "type": "object", "additionalProperties": false
        })));
        assert!(!fixed_argument_schema(&json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {"shell": {"type": "string"}},
            "required": ["shell"]
        })));
    }

    #[test]
    fn read_only_retry_is_bounded_and_recorded_with_attempt_identity() {
        let (root, worktree, base) = fixture("retry");
        let audit = Arc::new(MemoryAudit::new());
        let gateway = ToolGateway::new(worktree, policy(), audit.clone()).unwrap();
        gateway.fail_next_read_for_test();
        let call = ToolCall {
            schema_version: "1.0".into(),
            call_id: "retry-call".into(),
            run_id: "run-1".into(),
            task_id: "task-1".into(),
            session_id: "session-1".into(),
            generation: 1,
            round: 1,
            candidate_revision: None,
            tool_name: "read".into(),
            tool_contract_version: "1.0".into(),
            arguments: json!({"path": "README.md"}),
            idempotency_key: "run-1:retry-call".into(),
            request_hash: String::new(),
        }
        .seal()
        .unwrap();
        let result = gateway
            .dispatch_with_retry(
                call,
                None,
                &CancellationToken::new(),
                RetryPolicy { max_attempts: 2 },
            )
            .unwrap();
        assert_eq!(result.status, ToolResultStatus::Succeeded);
        let events = audit.events();
        assert!(events.iter().any(|event| {
            event.event_type == "tool.call.evaluated" && event.data["retry"] == true
        }));
        let completed = events
            .iter()
            .rfind(|event| event.event_type == "tool.call.completed")
            .unwrap();
        assert_eq!(completed.data["attempt"], 2);
        assert_eq!(events.last().unwrap().candidate_revision, None);
        assert_eq!(base.len(), 40);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn list_deadline_returns_timeout_before_unbounded_directory_work() {
        let (root, worktree, _) = fixture("deadline");
        let audit = Arc::new(MemoryAudit::new());
        let gateway = ToolGateway::new(worktree, policy(), audit).unwrap();
        gateway.expire_deadlines_for_test();
        let call = ToolCall {
            schema_version: "1.0".into(),
            call_id: "deadline-call".into(),
            run_id: "run-1".into(),
            task_id: "task-1".into(),
            session_id: "session-1".into(),
            generation: 1,
            round: 1,
            candidate_revision: None,
            tool_name: "list".into(),
            tool_contract_version: "1.0".into(),
            arguments: json!({"path": ".", "max_entries": 2}),
            idempotency_key: "run-1:deadline-call".into(),
            request_hash: String::new(),
        }
        .seal()
        .unwrap();
        let result = gateway.dispatch(call, None).unwrap();
        assert_eq!(result.status, ToolResultStatus::Timeout);
        assert_eq!(result.data["reason_code"], "timeout");
        fs::remove_dir_all(root).unwrap();
    }

    fn fixture(name: &str) -> (PathBuf, Worktree, String) {
        let root = std::env::temp_dir().join(format!("sintera-tool-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let repository = root.join("repository");
        fs::create_dir_all(&repository).unwrap();
        git(&repository, &["init", "--quiet"]);
        git(&repository, &["config", "user.name", "Fixture"]);
        git(
            &repository,
            &["config", "user.email", "fixture@example.invalid"],
        );
        fs::write(repository.join("README.md"), "retry\n").unwrap();
        git(&repository, &["add", "README.md"]);
        git(&repository, &["commit", "--quiet", "-m", "base"]);
        let base = resolve_head(&repository).unwrap();
        let worktree = WorktreeManager::new(&repository, repository.join(".sintera/worktrees"))
            .unwrap()
            .create("run-1", &base)
            .unwrap();
        (root, worktree, base)
    }

    fn git(repository: &Path, arguments: &[&str]) {
        let status = Command::new("git")
            .args(arguments)
            .current_dir(repository)
            .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn policy() -> ExecutionPolicy {
        ExecutionPolicy {
            schema_version: "1.0".into(),
            id: "retry-policy".into(),
            version: "1.0.0".into(),
            filesystem: FilesystemPolicy {
                read_roots: vec![".".into()],
                write_roots: vec![],
                denied_names: vec![".git".into(), ".env".into()],
            },
            commands: Vec::new(),
            network: NetworkPolicy {
                default: NetworkDefault::Deny,
                provider_origins: vec!["https://api.openai.com".into()],
                allow_tools: false,
                allow_evaluators: false,
            },
            approvals: ApprovalPolicy {
                required_for: vec![],
                max_lifetime_seconds: 300,
            },
            limits: ResourceLimits {
                max_file_bytes: 1024,
                max_tool_output_bytes: 4096,
                max_tool_calls: 8,
                max_command_seconds: 1,
            },
            retention: RetentionPolicy {
                preserve_candidates: true,
                preserve_evidence: true,
                disposable_worktree: true,
            },
            content_hash: String::new(),
        }
        .seal()
        .unwrap()
    }
}
