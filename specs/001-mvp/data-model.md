# Data Model: Sintera MVP

**Status**: T040 implements migration version 2 for immutable Skill, SkillVersion, Experiment, and append-only decision projections; T010–T030 run/event/evidence behavior remains unchanged

## Identity and common rules

- Entity and event IDs are nonempty strings allocated by Sintera, not by external adapters.
- Git revisions are full lowercase hexadecimal commit IDs. Artifact hashes are SHA-256 hex digests.
- Timestamps are RFC 3339 values with an explicit offset.
- Persisted JSON instances carry `schema_version`; this MVP defines version `1.0` only.
- Unknown major schema versions fail closed. A consumer may ignore additive optional fields only when
  that contract's compatibility policy explicitly permits it.
- Optimizer input contains staged, redacted artifact references rather than credentials or arbitrary
  repository access.

## Run

A run owns the brief, repository and base revision, selected skill and evaluator versions, concurrency
and recovery budgets, optional candidate revision and worktree, and terminal timestamps.

| State | Meaning | Allowed next states |
|---|---|---|
| `pending` | Request persisted but not admitted | `admitted`, `cancelled`, `failed` |
| `admitted` | Inputs and contracts accepted | `planning`, `cancelled`, `failed` |
| `planning` | Task graph is being constructed | `running`, `cancelled`, `failed` |
| `running` | Tasks may be claimed | `paused`, `verifying`, `cancelling`, `failed` |
| `paused` | No new claims are allowed | `running`, `cancelling`, `failed` |
| `verifying` | Candidate is immutable and checks are running | `completed`, `failed`, `cancelling` |
| `cancelling` | Sessions are terminating and leases are being released | `cancelled`, `failed` |
| `completed` | Candidate and evidence passed all gates | terminal |
| `failed` | Run cannot or did not satisfy its gates | terminal |
| `cancelled` | Operator cancellation completed | terminal |

A candidate may be assigned only on entry to `verifying` and cannot change afterward. Restart
reconstructs the same state from events and projections. Pause is not terminal and does not erase
active-session recovery records.

## Task

A task belongs to one run and has a unique key, description, dependency keys, role, state, attempt,
and optional lease, worker, and result identity.

| State | Allowed next states |
|---|---|
| `pending` | `ready`, `blocked`, `cancelled`, `failed` |
| `ready` | `leased`, `blocked`, `cancelled` |
| `leased` | `running`, `retry_wait`, `cancelled`, `failed` |
| `running` | `succeeded`, `retry_wait`, `blocked`, `cancelled`, `failed` |
| `retry_wait` | `ready`, `failed`, `cancelled` |
| `blocked` | `ready`, `failed`, `cancelled` |
| `succeeded`, `failed`, `cancelled` | terminal |

An empty graph, a cycle, a duplicate key, or a dependency on an unknown key rejects the whole graph
before execution. Root tasks enter `ready`; all other tasks begin in `pending`. A failed or cancelled
dependency blocks descendants unless a later contract explicitly defines another policy. `attempt`
starts at zero and increments exactly once for every claim, including the first. `retry_wait` preserves
that count and the next claim increments it. `recovery_budget` counts retries after the initial claim:
when the current attempt has exhausted that budget, the task moves to `failed` with
`recovery_budget_exhausted` instead of being requeued.

## AgentSession

A session binds one task attempt to a role, provider, model, harness, process identity, heartbeat, and
start/end timestamps.

```text
starting -> active -> completed
starting -> stale -> retired       # lease expired before activation or first heartbeat
starting -> active -> stale -> retired
starting -> active -> terminating -> retired
starting -> active -> terminating -> completed
starting -> failed
active -> failed
```

Only an `active` session with the current task generation may heartbeat or submit output. `stale`,
`terminating`, and `retired` sessions cannot mutate the candidate. A replacement attempt always uses
a new session and lease generation.

## Lease

A lease binds one task and session to a monotonically increasing generation and expiration time.
It is active while `released_at` is null and its expiration has not passed. Completion, cancellation,
failure, and stale recovery release it with a reason. A stale lease is never extended by an old
session. A new claim creates a new generation rather than mutating the old lease's ownership.

## Event and projection

An event has a unique event ID, run ID, monotonically increasing sequence, type, actor, timestamp,
optional request ID, payload, relevant revisions, previous event hash, and event hash.

- The event log is append-only.
- The event and all projection changes produced by it commit in one SQLite transaction.
- Repeating an event ID or accepted request idempotency key returns the original outcome without a
  second mutation.
- Hash disagreement or a sequence gap stops projection advance and requires recovery, not silent
  repair.

## Skill, SkillVersion, and Experiment

A skill has a stable ID and name and points to the current accepted version. A skill version has an
immutable content hash, optional parent, version label, exact UTF-8 content, and one of these states:

```text
candidate -> accepted
candidate -> rejected
accepted -> superseded
superseded -> accepted       # explicit rollback of immutable content
```

Only one version is current for a skill at a time. Rollback creates an auditable decision and changes
the pointer, never the stored content or hash.

An experiment binds a skill, baseline version, optional candidate version, dataset manifest hash, and
seed:

```text
draft -> baseline -> optimizing -> validating -> promoted
optimizing -> rejected          # malformed, timed-out, or unauthorized adapter output
validating -> rejected          # independent evaluation gate failed
baseline|optimizing|validating -> failed
```

`promoted` and `rejected` are terminal. A missing baseline or held-out result cannot reach
`promoted`. Experiment identity, skill, baseline, split manifests, and seed are immutable; a candidate and
independent evaluation may each be attached once. A new experiment requires its baseline to be current;
resume permits an accepted or superseded lineage baseline. Rejection never requires the original baseline
to remain current and never changes an unrelated current pointer. A crashed failed `validating` experiment
resumes into rejection rather than remaining terminal-looking without a decision. An improving evaluation
leaves the experiment `validating` until the separate promotion decision, which rechecks expected current
in one immediate transaction. Adapter rejection may have no candidate version.

`SkillBenchmark` identifies the skill and baseline, training and held-out manifest hashes and cases,
minimum held-out case count, required training trajectory count, seed, evaluator ID/version/model/content
hash, metric direction, minimum improvement, and canonical content hash. Held-out manifest hash is SHA-256
over canonical cases; training manifest and bundle hashes plus staged trajectory count bind actual inputs. `SkillEvaluation` embeds that complete benchmark, exact
baseline/candidate and training bundle hashes, optimizer name/version/model/process hash, independently
computed baseline/candidate training and held-out scores, gate failures, and creation/content hashes.
Optimizer-reported metrics never populate these scores.

`SkillDecision` is append-only evidence with a stable decision ID, optional experiment, skill, decision
(`promoted`, `rejected`, or `rolled_back`), reason code, previous/current and target identities, optional
target content hash, optional independent evaluation, creation timestamp, and canonical content hash.
Promotion requires a passing evaluation; rollback requires a previously accepted superseded target and its
exact hash. Rejection may omit evaluation when adapter admission failed. Decision replay follows insertion
order, verifies nested hashes, document/column lineage and experiment transitions, and recomputes every
version status and current pointer without running the optimizer.

## EvidenceBundle

An evidence bundle binds one run, base revision, and candidate revision to executed checks, a distinct
reviewer session and generation, evaluator identity and content hash, trajectory/artifact hashes,
recovery event identities and hashes, known limitations, creation time, and terminal state. It follows
`evidence-bundle.v1` and is immutable after the terminal decision. Every check, review, and artifact
must have the same candidate identity; mismatches are separate invalid evidence, never substitutions.
The canonical `content_hash` excludes only that field. The write-once `evidence.json` file and the
identical bundle embedded in the terminal event must agree. Replay verifies both, recomputes every
artifact and event hash, and derives the terminal state from the recorded checks and review.

Recovery and terminal finalization are resumable across process restart. Stable request identities
prevent duplicate recovery or final events. A prepared evidence file without a terminal event is not an
accepted result; retry validates and reuses it only when its candidate and gate outcome are equivalent.
A terminal event without the identical valid evidence file is incomplete and fails replay.

## Transaction and idempotency boundaries

| Operation | Atomic boundary | Idempotency rule |
|---|---|---|
| Admit run | Event, run projection, initial task graph | Request key |
| Claim task | Task state, session, lease, claim event | Current generation only |
| Heartbeat | Lease expiration and heartbeat event | Session ID plus generation |
| Submit result | Result, task transition, lease release | Session ID, generation, result ID |
| Recover stale task | Stale/retired session transitions, lease release, bounded retry, and ready requeue through stable recovery events | Recovery task ID plus generation |
| Submit late result | Candidate-pinned rejection audit event without projection mutation | Session ID, generation, and result ID |
| Pin candidate | Run transition to verification and candidate event | Run ID plus candidate revision |
| Record check/review | Candidate-pinned records embedded with the evidence and terminal event | Run ID, candidate, check/review ID |
| Promote, reject, or roll back | Skill pointer, version states, experiment, and append-only gate decision | Stable experiment/decision ID and expected current version; one immediate transaction |

T020 computes `Run.worktree_path` before the initial Run projection and never changes it afterward.
`AgentSession.process_id` is likewise fixed before its initial projection. Each claim persists the Task,
AgentSession, and Lease with the same generation; heartbeat and lease renewal share one event transaction;
successful output persists Task completion and lease release together. A new `Ready -> Leased` claim also
checks the run's active leased/running task count against `Run.concurrency_limit` inside the same immediate
SQLite transaction. An over-limit claim returns `policy_denied` and rolls back its event and projections;
an idempotent repeated claim returns the existing claim without consuming additional capacity. After the
worker's Git commit,
`Run.begin_verification` pins `Run.candidate_revision`; planner and worker trajectory finalization uses
that same value. `Run.finished_at` remains null in T020's `verifying` outcome. Provider timeouts are
execution failures and no late process output is accepted. Canonical trajectories are filesystem artifacts,
not additional SQLite projections, so migration version 1 remains unchanged.

T030 retains `Task.lease_id` and `Task.claimed_by` on retry/ready/cancel as historical last-claim
metadata. A new claim overwrites both with a new generation only after every earlier task lease is
released. Successful completion requires the current active session and lease in addition to task state,
and the same transaction completes the session and releases the lease. Pause forbids new claims but does
not invalidate an active current attempt. Cancellation can terminate active child processes only through
the coordinator's caller-supplied process boundary; durable `cancelled` requires no active lease or live
session.

T030 verification events embed the complete `evidence-bundle.v1` value in existing `Event.data` and add
only a terminal Run projection. `Store.events` exposes the verified hash chain for evidence replay. No
new projection table or migration is introduced. The built-in fixture evaluator uses the existing
bounded provider process implementation for fixed local Git commands; arbitrary evaluator commands are
not admitted.

T040 leaves the run-scoped event envelope unchanged and adds migration 2 with `skills`, `skill_versions`,
`experiments`, and `skill_decisions`. Skill decisions use their own immutable content-hashed documents
rather than pretending that a skill experiment is a Git run. SQLite columns mirror identity/state and
JSON document guards plus read-time checks cross-check content, parent, status, and creation metadata for
tampering; parent chains must remain within one skill, acyclic, and nondecreasing in time. Current-version
compare and transition updates commit atomically with decision insertion. Migration-version-2 readers are required
for rollback after registry data exists; old code must not delete or rewrite these records.

## Initial error codes

| Code | Trigger | Recovery |
|---|---|---|
| `invalid_transition` | Requested state edge is not allowed | Inspect state; do not retry same mutation blindly |
| `dependency_cycle` | Task graph contains a cycle | Correct and resubmit plan |
| `duplicate_task_key` | Task keys are not unique | Correct and resubmit plan |
| `schema_version_unsupported` | Major or exact supported schema is unknown | Use a supported adapter or contract |
| `contract_validation_failed` | Instance fails its schema | Reject before side effects |
| `not_found` | Requested run, skill, or other entity does not exist | Correct the identifier; do not create an implicit entity |
| `policy_denied` | Path, command, network, or credential policy denies action | Keep denied; require authorized policy change |
| `lease_lost` | Session generation is no longer current | Discard late output and use current attempt |
| `recovery_budget_exhausted` | Another retry would exceed budget | Fail and inspect prior attempts |
| `candidate_revision_mismatch` | Evidence belongs to another candidate | Recompute against the pinned candidate |
| `evidence_immutable` | An existing evidence bundle differs from the requested terminal value | Preserve the original; replay and investigate the mismatch |
| `process_timeout` | Provider, evaluator, or optimizer exceeds its limit | Terminate and apply task-specific retry policy |
| `execution_failed` | Provider exits unsuccessfully or local execution cannot finish | Preserve the failed run and released lease; inspect diagnostics |
| `promotion_gate_failed` | Baseline, held-out, security, or quality gate fails | Reject candidate; retain current version |
