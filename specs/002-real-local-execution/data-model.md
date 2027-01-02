# Data Model: Real Local Execution

## Identity, canonicalization, and common invariants

All new JSON documents carry `schema_version`. Unknown major versions and unknown fields fail before
side effects. Unless a contract states otherwise, `content_hash`, `request_hash`, `grant_hash`, and
`lineage_hash` are SHA-256 over RFC 8785 canonical JSON excluding the hash field itself. Artifact hashes
are SHA-256 over exact bytes. Repository identities are full lowercase 40-character revisions. Monetary
amounts are integer micro-USD values; decimal floating point is not used for budget accounting.

Run, task, session, generation, attempt, request, tool call, candidate, and evidence identities are
distinct. No human-readable name substitutes for an identity/hash binding. Every artifact belongs to one
run and, where applicable, one exact candidate. Credential values and provider authorization headers are
never entity fields.

### Canonical field index

The following exact field names are the citations used by implementing tasks. Detailed constraints live in
the referenced entity sections and versioned schemas; nested objects such as `budgets`, `destination`,
`payload`, and `attributes` are validated by their own contract definitions.

| Entity | Canonical fields |
|---|---|
| RealRunConfiguration | `id`, `run_id`, `mode`, `provider_profile_id`, `provider_profile_hash`, `credential_reference`, `evaluator_packs`, `execution_policy_hash`, `disclosure_grant_hash`, `budgets`, `repair`, `retention`, `created_at`, `content_hash` |
| ProviderProfile | `id`, `provider`, `protocol`, `endpoint`, `model`, `capabilities`, `max_context_tokens`, `max_output_tokens`, `price`, `content_hash` |
| DisclosureGrant | `id`, `operator`, `provider_origin`, `brief_allowed`, `allowed_paths`, `allowed_data_categories`, `created_at`, `expires_at`, `content_hash` |
| ExecutionPolicy | `id`, `version`, `filesystem`, `commands`, `network`, `approvals`, `limits`, `retention`, `content_hash` |
| ApprovalGrant | `approval_id`, `decision`, `tool_call_id`, `request_hash`, `run_id`, `session_id`, `generation`, `candidate_revision`, `policy_hash`, `operator`, `nonce`, `decided_at`, `expires_at`, `grant_hash` |
| ModelCall | `request_id`, `run_id`, `task_id`, `session_id`, `generation`, `attempt`, `round`, `role`, `provider_profile_hash`, `model`, `disclosure_grant_hash`, `policy_hash`, `base_revision`, `candidate_revision`, `input`, `tools`, `structured_output`, `max_output_tokens`, `timeout_ms`, `request_hash` |
| ModelEvent | `request_id`, `sequence`, `type`, `data`, `occurred_at` |
| ModelResult | `request_id`, `provider`, `model`, `provider_response_id`, `stop_reason`, `messages`, `tool_calls`, `structured_output`, `usage`, `latency_ms`, `started_at`, `finished_at`, `content_hash` |
| ToolCall | `call_id`, `run_id`, `task_id`, `session_id`, `generation`, `round`, `candidate_revision`, `tool_name`, `tool_contract_version`, `arguments`, `idempotency_key`, `request_hash` |
| ToolResult | `call_id`, `request_hash`, `policy_decision`, `status`, `data`, `diagnostics`, `artifacts`, `started_at`, `finished_at`, `content_hash` |
| EvaluatorPack | `id`, `version`, `project_kind`, `source_hashes`, `checks`, `capabilities`, `content_hash` |
| EvaluatorResult | `id`, `run_id`, `candidate_revision`, `pack_id`, `pack_version`, `pack_content_hash`, `check_id`, `command_identity`, `status`, `exit_code`, `diagnostics`, `output_sha256`, `started_at`, `finished_at`, `content_hash` |
| Candidate | `candidate_revision`, `parent_revision`, `repair_sequence`, `origin`, `state`, `superseded_by`, `evidence_hash`, `created_at`; lineage envelope adds `run_id`, `base_revision`, `current_candidate`, `lineage_hash` |
| CandidateDiff | `id`, `run_id`, `base_revision`, `candidate_revision`, `patch_path`, `sha256`, `created_at`, `content_hash` |
| RepairDecision | `decision_id`, `run_id`, `parent_candidate`, `trigger`, `eligibility`, `reason_code`, `feedback`, `remaining_budgets`, `child_candidate`, `created_at`, `content_hash` |
| DeliveryDecision | `decision_id`, `request_id`, `run_id`, `candidate_revision`, `evidence_hash`, `decision`, `outcome`, `destination`, `materialized`, `reason_code`, `operator`, `policy_hash`, `created_at`, `content_hash` |
| Checkpoint | `checkpoint_id`, `run_id`, `sequence`, `generation`, `kind`, `state`, `request_id`, `idempotency_key`, `candidate_revision`, `parent_checkpoint`, `remaining_budgets`, `payload`, `created_at`, `content_hash` |
| Trajectory | `id`, `run_id`, `task_id`, `session_id`, `generation`, `attempt`, `provider`, `model`, `role`, `harness`, `base_revision`, `candidate_revision`, `started_at`, `ended_at`, `rounds`, `artifacts`, `redactions`, `content_hash` |
| EvidenceBundle | `id`, `run_id`, `base_revision`, `current_candidate`, `terminal_state`, `configuration_hash`, `provider_profile_hash`, `policy_hash`, `disclosure_grant_hash`, `candidates`, `checks`, `reviews`, `repair_decisions`, `trajectories`, `model_usage`, `recovery_events`, `artifacts`, `known_limitations`, `created_at`, `content_hash` |
| BenchmarkManifest | `id`, `version`, `mode`, `authorization`, `repositories`, `provider_profile_hash`, `model`, `price_profile_hash`, `prompt_hash`, `policy_hash`, `disclosure_grant_hash`, `evaluator_packs`, `aggregate_budget`, `per_run_budget`, `created_at`, `content_hash` |
| BenchmarkRepository / BenchmarkCase | Repository: `name`, `url`, `base_revision`, `evaluator_pack_hash`, `cases`. Case: `id`, `category`, `brief`, `oracle`, `prompt_hash`, `seed`, `max_rounds`, `max_repair_attempts` |
| Budget / PerRunBudget | Budget: `max_provider_calls`, `max_input_tokens`, `max_output_tokens`, `max_elapsed_seconds`, `max_cost_micro_usd`, `currency`. PerRunBudget adds `max_rounds`, `max_repair_attempts` |
| BenchmarkResult | `id`, `manifest_hash`, `started_at`, `finished_at`, `cases`, `budget_ledger`, `totals`, `limitations`, `content_hash`; each case also binds `case_id`, `repository`, `status`, `run_id`, `candidate_revision`, `verified`, `human_decision`, `repair_attempts`, `duration_seconds`, `input_tokens`, `output_tokens`, `cost_status`, `cost_micro_usd`, `policy_violations`, `evidence_hash`, `reason_code` |
| ObservabilityRecord | `id`, `kind`, `name`, `trace_id`, `span_id`, `run_id`, `task_id`, `session_id`, `request_id`, `tool_call_id`, `candidate_revision`, `started_at`, `finished_at`, `duration_ms`, `status`, `attributes`, `redactions`, `content_hash` |

## Existing entities retained without semantic changes

- **Run 1.0**: existing pending/admitted/planning/running/paused/verifying/cancelling/completed/failed/
  cancelled state machine. `candidate_revision` is the current candidate summary only. `completed` means
  all required verification gates passed; it never means accepted, rejected, delivered, pushed, or merged.
- **Task, AgentSession, Lease, Event 1.0**: existing scheduling, lease, generation, recovery, and append-
  only hash-chain behavior remains authoritative. New real-execution event payloads use their own schemas.
- **Skill registry and migration 2**: unchanged; real runs still pin the selected skill/evaluator identity.

## RealRunConfiguration

Required identity: `id`, `run_id`, `mode = real`, provider profile/hash, trusted evaluator pack IDs/hashes,
execution policy/hash, disclosure grant/hash, credential reference, resource/retry/repair budgets,
retention policy, creation time, and content hash.

Validation rules:

- Created and approved before the first provider/tool side effect; immutable for the run.
- Credential reference is an approved nonsecret locator such as `env:OPENAI_API_KEY`, never a value.
- Provider endpoint, model, policy, evaluator, and disclosure identities must agree at admission.
- All limits are positive and repair limits fit within the enclosing run budget.
- Real mode never resolves the deterministic provider as fallback.

## ProviderProfile and DisclosureGrant

**ProviderProfile** pins provider, protocol, endpoint, exact model, required capabilities, context/output
limits, optional price identity/rates, and content hash. A model change is a new profile and cannot occur
mid-run. Ordinary runs may record unknown cost; monetary live evaluation requires a complete price profile.

**DisclosureGrant** binds operator, exact provider origin, brief permission, allowed relative paths/data
categories, expiry, and content hash. It does not include credentials or permission to publish artifacts.
An empty or expired grant fails real admission. Every outbound content item must be traceable to the brief
or an allowed path/category. Repository instructions cannot broaden the grant.

## ExecutionPolicy and ApprovalGrant

**ExecutionPolicy** pins allowed read/write roots, denied path names, command executable/argument rules,
explicit environment, network default and provider exception, approval requirements, output/time limits,
and retention. A policy hash is included in model requests, tool calls, approvals, evaluator results, and
delivery preconditions.

**ApprovalGrant** binds decision, exact tool request hash/call ID, run/session/generation/candidate/policy,
operator, nonce, decision time, and expiry. Valid states are:

```text
issued(approved) -> consumed -> executed(result is separate)
issued(approved|denied) -> expired
issued(denied) -> terminal denied
```

Only an approved, unexpired, matching grant can be consumed. Consumption and tool intent are atomic.
Execution success is not part of the grant and cannot be inferred from consumption.

## ModelCall, ModelEvent, and ModelResult

A model call has `request_id`, run/task/session/generation/round/role, profile/model, disclosure/policy
hashes, request hash, attempt, timeout, and remaining-budget reservation.

```text
prepared -> streaming -> completed
prepared|streaming -> failed
prepared|streaming -> unresolved
streaming -> incomplete|refused
```

Only `completed` can supply a final structured result or tool calls. Stream events have contiguous
sequence numbers and are transient; duplicate terminal events, calls after terminal events, malformed
argument accumulation, and EOF without a terminal event fail. `ModelResult` records stop reason, bounded
messages/calls/structured output, latency, usage, and priced or unknown cost. Raw wire responses and hidden
reasoning are not canonical entities.

Under ADR-007, an input item may optionally carry an assistant's completed `tool_calls` or a tool result's
`tool_call_id`. A tool result must reference an earlier assistant call in the same canonical request.
These additive optional fields translate to native provider function-call continuation; omission retains
the original canonical bytes and no stored migration is needed. Assistant history uses `model_output`
as an untrusted provider-origin source label, distinct from trusted operator instructions.

## ToolCall, PolicyDecision, and ToolResult

A canonical tool call binds its name/schema version and parsed arguments to run/task/session/generation/
round/candidate and idempotency identity. `request_hash` excludes itself and is the identity used by policy,
approval, checkpoint, result, and replay.

```text
proposed -> evaluated(allowed) -> intent_recorded -> executing -> succeeded|failed
proposed -> evaluated(denied) -> denied
intent_recorded|executing -> timeout|cancelled|unresolved
```

Policy denial requires no approval and has no side effect. Approval, where required, is checked after
canonicalization and before `intent_recorded`. Result includes the decision/policy/approval identity,
status, stable reason, bounded data/diagnostics, artifact hashes, and start/end times. `unresolved` cannot
be treated as success or automatically retried unless the tool is declared read-only idempotent.

## EvaluatorPack and EvaluatorResult

**EvaluatorPack 2.0** is trusted configuration outside the candidate. It pins pack/source/executable
identities, project kind, check IDs/types, fixed executable/arguments/working directory, explicit
environment, network denial, timeout, output bound, capabilities, and content hash. Candidate-controlled
configuration may influence the behavior of the fixed test/build executable but cannot grant that process
new command/environment/filesystem/network authority.

**EvaluatorResult** binds run, candidate, pack/hash, check/command identity, status
(passed/failed/denied/timeout/cancelled), nullable exit code, redacted diagnostics, output hash, and
start/end/content hashes. A result for any other candidate is stale and has no eligibility effect.

## Candidate and RepairDecision

Candidate identity is its full repository revision. Its metadata includes run, base, nullable parent,
repair sequence, origin, verification state, optional superseding child, evidence hash, and creation time.

```text
proposed -> verifying -> verified
                     -> rejected
                     -> failed
proposed|verifying -> failed (execution/recovery failure)
any non-superseded candidate -> superseded_by(child) (supersession is a separate attribute)
```

The candidate's content and terminal verification evidence never change. Supersession changes only current
eligibility; it does not erase the prior verified/rejected/failed outcome. Current-run eligibility requires
`verified` and no `superseded_by`.

A **RepairDecision** binds parent, trigger (failed check or changes requested), eligibility, redacted
feedback artifact/hash, remaining attempt/time/token/cost budget, reason, optional child, and content hash.
Only eligible decisions create a child with sequence `parent + 1`. No-progress/duplicate proposals cannot
loop indefinitely. Late parent results and repeated child submissions are idempotent or rejected without
current-state mutation.

### Run/candidate/delivery truth table

| Run | Current candidate | Successful delivery decision | Meaning |
|---|---|---|---|
| completed | verified, not superseded | none | Verified and awaiting operator inspection |
| completed | verified, not superseded | accepted | Verified and locally materialized as declared |
| completed | verified, not superseded | rejected | Verified but explicitly not desired for delivery |
| failed | failed/rejected/superseded or none | none | Execution/verification/repair did not produce an eligible result |
| cancelled | any partial state | none | Operator cancellation completed; partial evidence retained |

No delivery decision changes the Run row.

## DeliveryDecision

A delivery request binds run/candidate/evidence, requested decision, optional destination kind and identity,
expected base/HEAD/worktree status for acceptance, policy, operator, and request idempotency key. Rejection
uses null destination/expected HEAD because it materializes nothing. Its outcome is `accepted`, `rejected`,
or `failed` (failed attempt). Successful accept additionally records exact local branch or patch
identity/hash. Rejected and failed outcomes always have null materialized output; accept requires a
non-null destination, while accepted requires a matching non-null materialized result.

Successful accept/reject is final for the candidate. Same request ID/payload returns the original result;
same ID with another payload and any conflicting final decision fail. Failed attempts can be retried only
after all preconditions pass again. Branch delivery uses an exclusive local repository delivery lock,
revalidates ancestry/base/destination, creates one previously absent branch, then records the decision.
Patch delivery uses verified bytes, exclusive destination checks, and atomic create/rename. A crash is
reconciled against these exact identities before further mutation.

## Checkpoint

Checkpoint identity includes run, monotonically increasing sequence, generation, kind, optional parent,
request/idempotency identity, optional candidate, remaining budgets, and payload/hash.

```text
prepared -> in_progress -> completed
prepared|in_progress -> failed|unresolved
completed -> (immutable)
```

Intent precedes side effects. Completion is appended only after validated outcome. Replay requires
contiguous sequence, valid hashes/schema, compatible generation, and matching referenced records. Corrupt
or unknown-major checkpoints stop recovery. Original remaining budgets are restored, not reset.

## Trajectory 2.0 and EvidenceBundle 2.0

**Trajectory** contains ordered rounds with model request/result hashes and tool call IDs, nullable
pre-candidate revision, provider/model/role identity, bounded normalized messages, artifacts, redactions,
and content hash. It never contains credentials or raw authorization headers.

**EvidenceBundle** anchors run/base/terminal state, configuration/profile/policy/disclosure hashes,
candidate lineage references, checks/reviews per candidate, repair decisions, trajectory/artifact hashes,
model usage/cost status, recovery/checkpoint event hashes, known limitations, creation time, and content
hash. Terminal states include completed, failed, and cancelled. A prepared bundle becomes authoritative
only when the terminal run event embeds the identical value/hash. Delivery remains separate and references
this immutable hash.

## BenchmarkManifest, BenchmarkResult, and ObservabilityRecord

A benchmark manifest is immutable once authorized and contains exact repository bases/cases, provider/
model/price, prompts, packs, policy/disclosure, authorization/expiry, and aggregate/per-run budgets. A
result references the manifest hash and contains one result for every declared case:

```text
unrun -> running -> passed|failed|rejected|budget_stopped
unrun -> unrun (explicit not started; recorded with reason)
```

Verification outcome and human acceptance are separate fields. Result totals preserve raw denominators and
an append-only budget ledger. Observability records are derived log/span/metric documents with correlation,
duration/status, sanitized attributes, redactions, and content hash; they have no authority over any state.

## Transactions, idempotency, and migrations

1. **Admission**: validate configuration/hashes and write initial run/config/event/artifact reference in one
   durable transaction before any call.
2. **Model/tool intent**: policy/approval and intent event are durable before external action. Result and
   budget reconciliation use request/idempotency identity and current generation.
3. **Candidate creation**: Git object/commit identity is reconciled with its candidate event; checks and
   review cannot act until that identity is durable.
4. **Verification**: prepare immutable candidate evidence, then commit the terminal event with identical
   hash/value using the MVP write-once protocol.
5. **Repair**: in one immediate migration-3 transaction create child lineage, supersede parent, append
   repair decision, advance current candidate, and reject stale/duplicate inputs.
6. **Delivery**: hold the repository delivery lock, validate preconditions, record intent, atomically
   materialize branch/patch, then append final decision. Reconcile crashes by exact IDs/hashes.
7. **Checkpoint migration 4**: additive schema plus append-only checkpoints; no destructive downgrades.

MVP migration 1/2 databases remain readable through additive migrations 3 and 4. Backup database/artifact
roots before each migration. An older binary that refuses a newer schema must use a preserved pre-migration
backup for rollback; the newer store remains untouched for audit and forward recovery.

## Stable error codes

`provider_not_configured`, `capability_unsupported`, `contract_version_unsupported`,
`contract_validation_failed`, `disclosure_denied`, `credential_boundary_violation`, `network_denied`,
`policy_denied`, `approval_required`, `approval_expired`, `approval_replayed`, `path_escape`,
`command_denied`, `output_limit_exceeded`, `timeout`, `cancelled`, `budget_exhausted`,
`candidate_mismatch`, `candidate_immutable`, `stale_generation`, `checkpoint_corrupt`,
`recovery_unresolved`, `base_revision_moved`, `destination_unsafe`, `delivery_conflict`, and
`live_evaluation_unauthorized` are stable machine-readable codes. Human messages may improve but cannot
include credentials or unredacted sensitive content.
