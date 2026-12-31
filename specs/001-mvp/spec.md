# Feature: Sintera MVP

**Feature Branch**: `verify/t900-mvp-exit`
**Created**: 2026-12-27
**Status**: T900 acceptance passed with independent source/artifact verdicts for all 21 FR and 10 SC, clean-export and release evidence, and 4/4 required checks on PR #28 run 53000783221; final evidence-only head receives its own required run
**Source**: `docs/architecture.md`, `docs/roadmap.md`, `docs/sdd.md`, tasks T000–T003, issue #8 (T010), issue #9 (T020), issue #10 (T030), and issue #11 (T040)

## Problem

Repository changes produced by agents are difficult to trust when execution, review, recovery, and
skill improvement have no shared contracts or durable evidence. Maintainers need one local platform
that can execute a brief, recover interrupted work, verify an immutable result, and explain every
skill promotion without exposing credentials or relying on undocumented decisions.

## Goals

- Make a clean checkout self-describing and mechanically validate the required development artifacts.
- Execute one repository brief through an isolated local run with explicit task dependencies.
- Recover failed or killed workers without duplicate claims or acceptance of stale results.
- Bind review, checks, trajectories, and evidence to one immutable candidate revision.
- Optimize a versioned skill through an adapter and promote or reject it using held-out validation.
- Make every MVP acceptance result reproducible from stored artifacts and hashes.

## Non-goals

- Distributed runners, team authentication, enterprise controls, and hosted control planes.
- Editor plugins, repository-host-specific onboarding, and provider-specific control-plane APIs.
- Direct coupling to an external runtime, optimizer storage, or database schema.
- Automatic promotion without a baseline, held-out validation, and an independent decision.
- Implementing T001 and later runtime work as part of the T000 bootstrap change.
- Multi-platform release targets or presentation of the compile-only T003 CLI as a completed runtime.

## User scenarios

### User Story 1 - Deliver a verified repository change (Priority: P1)

A repository operator submits a brief for a fixture repository. The platform plans dependency-aware
tasks, executes them in an isolated worktree, runs independent checks and review, and returns one
inspectable candidate with its evidence bundle.

**Why this priority**: This is the smallest end-to-end product outcome and the basis for recovery and
skill improvement.

**Independent Test**: Run the documented fixture command with a deterministic test provider; confirm
the candidate, check results, review decision, trajectory, and evidence identify the same revision.

**Acceptance Scenarios**:

1. **Given** a valid brief and clean fixture repository, **When** the operator starts one run,
   **Then** a candidate revision and complete evidence bundle are produced.
2. **Given** an invalid plan or unsupported contract, **When** the run is admitted, **Then** it fails
   before execution with a stable error and no partial candidate is accepted.
3. **Given** a failed deterministic check or rejected review, **When** verification completes,
   **Then** the candidate is not accepted and the failure is preserved in evidence.

### User Story 2 - Recover interrupted execution (Priority: P2)

An operator restarts the coordinator or observes a killed worker. The platform retires the old
session, releases or expires its lease, and requeues eligible work within a bounded recovery budget.

**Why this priority**: Local execution is not dependable if interruption leaves dangling claims or
allows stale output to overwrite a newer attempt.

**Independent Test**: Kill a fixture worker after its lease is persisted, restart the coordinator,
and verify that a new attempt completes while the late result from the killed worker is rejected.

**Acceptance Scenarios**:

1. **Given** a stale worker lease, **When** recovery runs, **Then** the task receives a new attempt
   and no dangling active lease remains.
2. **Given** a result from a retired session, **When** it arrives after requeue, **Then** it is
   rejected and recorded without changing the accepted candidate.
3. **Given** exhausted recovery attempts, **When** another failure occurs, **Then** the run fails
   visibly instead of retrying indefinitely.

### User Story 3 - Validate and promote a skill candidate (Priority: P3)

A maintainer supplies a registered skill version and eligible redacted trajectories. An optimizer
returns a candidate through the adapter; the platform compares baseline and candidate results on the
declared splits and records a promotion or rejection decision.

**Why this priority**: Skill improvement is valuable only after execution and verification produce
trustworthy, reproducible evidence.

**Independent Test**: Run one improving and one regressing optimizer fixture against fixed baseline
and held-out data; confirm that only the improving candidate can become current and that rollback
restores the previous accepted version.

**Acceptance Scenarios**:

1. **Given** a schema-valid candidate that passes held-out gates, **When** validation finishes,
   **Then** an independent promotion decision can make that immutable version current.
2. **Given** malformed, timed-out, or regressed optimizer output, **When** validation finishes,
   **Then** the candidate is rejected without changing the current skill.
3. **Given** a previously accepted version, **When** rollback is requested, **Then** that exact
   content hash becomes current and the decision remains auditable.

### Edge Cases

- Empty task graphs, dependency cycles, duplicate task keys, and impossible capability requirements.
- Worker death before the first heartbeat, during result upload, or after a task has been requeued.
- Pause, resume, or cancel during planning, execution, verification, and optimizer subprocesses.
- Unknown contract major versions, missing fields, oversized output, malformed JSON, and path escape.
- Repeated event delivery, repeated idempotency keys, and disagreement between stored hashes.
- Empty training data, an unchanged candidate, tied evaluation scores, and insufficient held-out data.

## Functional requirements

### Workflow and architecture

- **FR-001**: When a maintainer prepares a clean checkout, the repository MUST provide the pinned
  workflow toolchain, agent integration, constitution, project overrides, and extension configuration
  boundary; missing bootstrap metadata MUST be reported.
- **FR-002**: When a substantial feature is reviewed, its required documents, architecture manifest,
  versioned contracts, examples, checklists, decisions, and evidence file MUST be present; validation
  MUST fail with a nonzero result and name each missing or invalid item.
- **FR-003**: Every substantial feature MUST assign unique FR and SC identifiers and trace them from
  specification through architecture and tasks to verification evidence; an uncovered identifier MUST
  block implementation acceptance.
- **FR-004**: The initial implementation MUST expose separate domain, storage, coordination, runner,
  evaluation, skills, API, and CLI boundaries so external adapters cannot become authoritative state
  owners.

### Execution and control

- **FR-005**: When an operator submits a valid brief, the platform MUST create a run with a fixed base
  revision and explicit task graph before any agent executes.
- **FR-006**: When a task graph is admitted, the scheduler MUST reject cycles and duplicate keys,
  honor dependencies and concurrency limits, and expose deterministic wait or failure reasons.
- **FR-007**: When an agent executes a task, the platform MUST confine its writes to an assigned
  isolated worktree and use a versioned provider or harness adapter.
- **FR-008**: When a task is claimed, the platform MUST persist a lease and session generation,
  require heartbeats, and reject results from expired or retired generations.
- **FR-009**: When a worker becomes stale or the coordinator restarts, the platform MUST recover
  eligible tasks with bounded attempts and MUST NOT leave an active dangling claim.
- **FR-010**: When an operator pauses, resumes, or cancels a run, the platform MUST stop new claims,
  restore valid checkpoints, or terminate sessions and release leases as appropriate.

### Verification and evidence

- **FR-011**: When execution creates a candidate, all subsequent checks, review, evaluator results,
  and evidence MUST pin that exact candidate revision; results for another revision MUST be rejected.
- **FR-012**: An executor MUST NOT make the final quality or promotion decision for its own output;
  deterministic checks and independent review MUST remain mandatory.
- **FR-013**: Every completed run MUST produce an immutable evidence bundle containing executed check
  outcomes, review decisions, relevant artifact hashes, known limitations, and recovery events.
- **FR-014**: Provider output MUST be normalized into a versioned canonical trajectory with stable
  run, task, session, and candidate identity before it can be used for optimization.
- **FR-015**: Credentials and unapproved paths or environment values MUST be redacted or rejected
  before trajectory, evidence, audit, or optimizer persistence.

### Skills and evaluation

- **FR-016**: The platform MUST register immutable skill versions by content hash and retain accepted,
  rejected, and previously current versions for audit and rollback.
- **FR-017**: Skill optimization MUST run through a versioned process adapter with bounded input,
  output, path, and execution time; malformed output or unknown versions MUST fail before import.
- **FR-018**: Promotion MUST compare a recorded baseline and candidate on declared training and
  held-out splits with a fixed seed and evaluator version; missing or regressed required metrics MUST
  block promotion.
- **FR-019**: Rollback MUST restore a previously accepted immutable skill version without erasing the
  rejected or superseded candidate evidence.

### Delivery gates

- **FR-020**: A proposed change MUST pass formatting, static analysis, tests, contract validation,
  and architecture validation before it is eligible for merge or release; a failed required gate MUST
  prevent acceptance.
- **FR-021**: A release MUST identify its source revision and produce a reproducible artifact with a
  checksum; publication MUST stop when a required release check fails.

## Failure and recovery cases

- Invalid plans and contracts fail during admission with stable machine-readable errors.
- External calls and optimizer processes have explicit timeouts; timeout output is never accepted as a
  valid candidate.
- A retired worker may finish late, but its generation cannot mutate current state.
- Recovery exhaustion fails the affected run and preserves prior attempts for diagnosis.
- Cancellation terminates active child processes and releases claims before reporting completion.
- A failed publication or promotion leaves the previous accepted artifact active.
- A release tag that does not identify the declared workspace version, a non-main production revision,
  a changed source tree, or a non-reproducing build MUST stop before public release or registry upload.
- Rehearsal-only tags, including their injected failed-gate runs, MUST NOT publish a public GitHub
  release or upload a crate; a draft release MUST NOT become public when crate publication fails.
- A missing, failed, or cancelled Rust or SDD pull request job MUST leave the aggregate required check
  unsuccessful; an older revision's successful result MUST NOT satisfy the current pull request head.
- Validation reports all detected artifact errors and exits nonzero; it never repairs files silently.

## Security requirements

- Worktree paths are canonicalized and checked against traversal and symlink escape.
- Filesystem, command, network, environment, and credential access follow explicit allow or deny
  policy; network access is denied by default for untrusted executors.
- Optimizers and evaluators cannot access Rust storage, arbitrary repository paths, or credentials.
- All artifacts that participate in verification or promotion have deterministic content hashes.
- Pull request automation MUST NOT use provider credentials or privileged `pull_request_target`
  execution; repository token permissions MUST be limited to reading content and publishing the test
  check. Fork pull requests retain read-only execution.
- Release credentials MUST be unavailable to quality checks and artifact builds. Registry credentials
  MAY be exposed only to the production token-preflight and registry-publish steps after every required
  check and the reproducibility gate have passed; rehearsal runs MUST NOT receive them.
- Security tests cover denied paths, unknown schema versions, secret redaction, process timeout, and
  late-result rejection.
- T030 evaluator commands are fixed by the built-in pack and run without a shell or inherited provider
  credentials. Check output is bounded and raw stderr is not persisted. Evidence stores hashes and
  redacted decision metadata rather than arbitrary process environments or unbounded logs.

## Evaluation requirements

- The deterministic fixture provider requires no external provider credentials.
- Benchmark manifests identify data splits, seed, skill version, evaluator version, and artifact hash.
- Baseline and candidate runs use the same benchmark and policy unless an experiment ADR declares a
  controlled difference.
- Promotion evidence includes baseline, candidate, and held-out scores plus the gate decision.
- Optimizer-reported metrics MUST NOT satisfy independent evaluation. Decision evidence MUST embed the
  versioned benchmark and exact immutable content hashes so replay recomputes the gate without launching
  or trusting the optimizer.
- T000 uses validator negative fixtures as its evaluation set; runtime benchmark execution remains
  pending until the corresponding later tasks.

## Success criteria

- **SC-001**: A clean checkout can recreate the selected workflow toolchain from committed metadata,
  and 100% of required T000 artifacts pass the documented validation command.
- **SC-002**: Removing any required artifact or invalidating any tested contract example causes
  validation to fail and identify the affected path.
- **SC-003**: Every declared FR and SC has at least one task and one defined verification method,
  with no undocumented placeholder decisions in the T000 artifact set.
- **SC-004**: A single documented command completes one deterministic fixture repository task and
  emits a schema-valid trajectory and evidence bundle.
- **SC-005**: In the recovery fixture, 100% of killed workers are retired, no dangling active lease
  remains, late results are rejected, and retries never exceed the configured budget.
- **SC-006**: In verification fixtures, 100% of review, check, and evidence records reference the same
  candidate revision and every mismatched revision is rejected.
- **SC-007**: Replaying a completed fixture run from committed or stored artifacts reproduces all
  declared content hashes and the same terminal decision.
- **SC-008**: In evaluation fixtures, an improving candidate is promotable, a regressed or malformed
  candidate is rejected, and rollback restores the exact previous accepted hash in 100% of cases.
- **SC-009**: No credential canary appears in persisted trajectories, evidence, logs, or optimizer
  input in the security fixture suite.
- **SC-010**: A release rehearsal reproduces the binary checksum from the same source revision and
  blocks publication when any required check fails.

## Assumptions

- The MVP targets a single local coordinator and local execution, not a distributed deployment.
- Rust owns runtime behavior; Python or other external projects participate only through adapters.
- SQLite WAL and an artifact filesystem are the planned local persistence boundaries.
- Tests use deterministic providers and fixtures where possible so credentials are not required.
- T000 selects Spec Kit and its agent integration; later runtime dependencies require their own
  research and contract updates.
- T001 establishes compilable crate boundaries only. It does not implement a fixture run and therefore
  does not satisfy SC-004 without the later T010/T020 execution and trajectory evidence.
- T003 supports one release artifact: the compile-only `sintera` CLI for Linux x86_64 with GNU libc.
  Production tags identify an accepted `main` revision; rehearsal tags may identify a review branch.
  Other target platforms and runtime capabilities remain later work.
- No behavioral requirement remains marked as needing clarification. Technical selections and their
  consequences are recorded in `research.md`, `plan.md`, and `decisions/ADR-001.md`.
- T020 adds the additive execution-only command `sintera execute --repository <path> --brief <text>
  --wait`. It synchronously executes the deterministic structured fixture, pins a candidate, persists
  redacted canonical trajectories, and leaves the run in `verifying`. The existing `sintera run` success
  semantics are unchanged: final independent verification and the immutable evidence bundle remain
  assigned to T030.2. This boundary and its compatibility rationale are recorded in ADR-002.
- T020's real provider boundary is the deterministic fixture plus a trusted, versioned process adapter
  used for protocol/lifetime coverage. Production network providers and the freehand harness are not
  introduced by this task. Provider responses are untrusted; only Rust applies validated relative writes.
- T030.1 performs explicit, idempotent recovery over persisted leases after their expiration or after a
  prior stale marker. It never retires an unexpired healthy lease merely because the coordinator
  restarted. Attempt counts increment on claims, not requeues. A starting session with an expired lease
  may enter `stale` directly; only an active current generation can heartbeat or submit output.
- T030.2 uses a content-pinned built-in fixture evaluator with fixed local Git commands, bounded process
  lifetime, cleared credentials, and no network. Arbitrary evaluator-pack installation remains outside
  the MVP. The reviewer session supplies an independent review record, while the coordinator alone owns
  the terminal run decision. `sintera execute` remains execution-only; `sintera run` completes only when
  deterministic checks and review pass.
- T030 evidence is a write-once `evidence.json` document under the run artifact root. Its identical JSON
  value is embedded in the terminal event. Create-new/read-only permissions prevent accidental replacement
  but are not treated as protection against a filesystem owner; replay recomputes all hashes, compares the
  event and file, and rejects any mutation. Existing migration-version-1 databases require no migration.

## Requirement and evidence map

| ID | Verification artifact or method | Evidence reference |
|---|---|---|
| FR-001–FR-003 / SC-001–SC-003 | Clean bootstrap, template resolution, required-artifact and negative validator tests | `evidence.md` T000 sections |
| FR-004 / SC-004 | Architecture import validation, T001 workspace compilation/smoke tests, and the T020/T030 deterministic fixture | Passed locally; T030 completed run, evidence bundle, and replay executed |
| FR-005–FR-007 / SC-004 | T010 domain/graph tests followed by T020 deterministic execution and worktree fixtures | Passed locally through T030 final evidence and T938 over-limit rejection; required remote CI passed on PR #26 |
| FR-008–FR-010 / SC-005 | T010 lease/session generation tests followed by T030 restart, late-result, bounded retry, and operator-control fixtures | Passed locally; real killed-child/restart, no dangling lease, stale rejection, and bounded attempts executed |
| FR-011–FR-013 / SC-006–SC-007 | Candidate mismatch, independent review, immutable evidence, and hash replay | Passed locally in Rust and independent Python schema/event/artifact replay; required remote CI passed on PR #26 |
| FR-014–FR-015 / SC-009 | Canonical trajectory and credential-canary security tests | T020/T030 trajectory, evidence, redaction, path, CLI, and event checks plus T040 optimizer-input and decoded-secret checks passed locally |
| FR-016–FR-019 / SC-008 | Immutable registry, adapter rejection, held-out evaluation, and rollback fixtures | Passed locally and in the independent runtime oracle; all eight modes and nine decisions passed |
| FR-020–FR-021 / SC-010 | Required pull request checks and repeated release build with failed-gate rehearsal | Passed; see `evidence.md` T002/T003 sections and linked runs |

The task-level mapping, including combined success criteria, is maintained in `tasks.md`; this table
summarizes the user-facing acceptance path without replacing it.
