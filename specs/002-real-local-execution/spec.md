# Feature: Real Local Execution

**Feature Branch**: `spec/002-real-local-execution`
**Created**: 2027-01-02
**Status**: Issue #29 design and issues #12/#13/#30/#31 offline implementation evidence passed; separately authorized G1 execution is tracked as T604 in issue #38 under ADR-008; repair, delivery, checkpoints, observability, assembled security, and dogfooding remain downstream
**Input**: GitHub issue #29 and downstream issues #12, #13, #30–#35, #14, and #15

## Problem

The verified MVP proves deterministic fixture execution, recovery, candidate-pinned verification, and
immutable evidence, but it does not turn a real brief into a repository change through a production
model and native coding tools. A local operator needs to use real repositories without silently
falling back to fixture output, disclosing code or credentials unintentionally, executing unrestricted
model-selected actions, reusing stale verification, or confusing a verified candidate with an accepted
or merged change.

## Goals

- Execute a real repository brief through one explicitly selected production model provider and an
  iterative planner/worker/reviewer workflow.
- Route every repository mutation and command through one policy-controlled native tool boundary.
- Run trusted project checks, perform bounded repair, and preserve immutable candidate lineage.
- Let the operator inspect, accept, or reject a verified candidate without changing the established
  meaning of `Run.completed`.
- Make code disclosure, credential ownership, network access, approvals, recovery, and live spending
  explicit and auditable.
- Define offline adversarial acceptance and reproducible dogfooding before implementation begins.

## Non-goals

- Multiple production providers, automatic provider fallback, local-model hosting, or a hosted
  multi-user control plane.
- MCP connectors in the critical path; they are deferred to issue #36 behind the same future tool
  policy boundary.
- Context intelligence, A2A, AgentOps, editor plugins, and repository-host-specific onboarding.
- Implicit push, merge into a protected or default branch, hosted pull-request creation, or deployment.
- Arbitrary evaluator commands supplied by a model or by untrusted repository content.
- Automatic acceptance of a candidate because checks or model review passed.
- Production runtime implementation in specification issue #29.
- Rewriting or weakening the completed `specs/001-mvp/` contracts and evidence.

## User scenarios

### User Story 1 - Produce a verified change in a real repository (Priority: P1)

A local operator selects a real provider, trusted evaluator configuration, disclosure scope, and
budgets, then submits a brief against a pinned repository revision. Planner, worker, and reviewer
roles use multiple model/tool rounds to produce an immutable candidate whose real checks and
independent review are bound to that exact revision.

**Why this priority**: This is the core product outcome; every later repair, delivery, and evaluation
flow depends on a genuine verified candidate rather than fixture output.

**Independent Test**: Execute a non-fixture provider scenario requiring several tool rounds against a
temporary real-project fixture. Confirm a repository diff, real check results, candidate-pinned review,
and complete evidence, with no deterministic-provider fallback.

**Acceptance Scenarios**:

1. **Given** a valid real-provider configuration and authorized disclosure scope, **When** the operator
   starts a run, **Then** the system iterates through native tools and produces a candidate verified
   against its exact repository revision.
2. **Given** missing provider configuration or an unsupported required capability, **When** the run is
   admitted, **Then** it fails before repository mutation with a stable reason and no fixture fallback.
3. **Given** malformed, oversized, incompatible, or incomplete provider/tool output, **When** the
   output is received, **Then** it is rejected before any proposed action executes and the failure is
   auditable.

### User Story 2 - Contain untrusted repository and model behavior (Priority: P1)

A repository file, tool result, or reviewer message asks the worker to reveal a credential, escape the
worktree, run an unapproved command, contact another host, or change evaluator policy. The operator
receives a denied, bounded, auditable outcome rather than an attempted escape.

**Why this priority**: Real execution is unsafe to deploy without a default-deny boundary around
external code disclosure, credentials, tools, processes, and network access.

**Independent Test**: Run the deterministic offline adversarial suite with credential canaries,
malicious paths, injected instructions, output floods, and descendant processes. Confirm containment
without contacting a real provider or spending money.

**Acceptance Scenarios**:

1. **Given** an action outside the canonical worktree or explicit command policy, **When** a tool call
   requests it, **Then** policy denies it before side effects and records a stable reason.
2. **Given** provider credentials in the host environment, **When** tools, evaluators, logs,
   trajectories, or evidence are inspected, **Then** none contains the credential canary.
3. **Given** a sensitive action with an approval, **When** the request bytes, action scope, candidate,
   or expiry changes or the same approval is replayed, **Then** execution is denied.

### User Story 3 - Repair a failing candidate within fixed limits (Priority: P2)

A real check or independent review identifies a correctable failure. The worker receives bounded,
redacted feedback and creates a new candidate linked to its parent. Every new candidate repeats checks
and review until one passes or the configured repair budget is exhausted.

**Why this priority**: Repair makes the assistant useful on real projects, but unbounded retries or
reused verification would destroy both cost control and provenance.

**Independent Test**: Use a deliberately failing project check that one repair can fix. Confirm distinct
parent/child revisions, fresh checks and review for each, immutable superseded evidence, and a separate
exhaustion case that fails without further calls.

**Acceptance Scenarios**:

1. **Given** an eligible failed candidate and remaining repair budget, **When** repair is requested,
   **Then** a new child candidate is created and independently verified.
2. **Given** a result for a superseded candidate, **When** it arrives late or is submitted again,
   **Then** it cannot alter the current candidate, terminal run, or earlier evidence.
3. **Given** exhausted attempts, time, tokens, or cost, **When** another repair would be needed,
   **Then** the run fails with complete diagnostic evidence and no additional repair starts.

### User Story 4 - Inspect and explicitly deliver or reject a candidate (Priority: P2)

The operator inspects the exact candidate diff and evidence, then records an accept or reject decision.
Acceptance materializes only a local branch or patch after repository safety checks. Rejection leaves
verification history intact. Neither decision changes what `Run.completed` means.

**Why this priority**: Human delivery intent is separate from machine verification and must remain
explicit, reversible where possible, and auditable.

**Independent Test**: Inspect and accept one verified candidate as a local branch, inspect and reject
another, and repeat both requests. Also test a moved base branch, dirty destination, existing delivery
branch, and conflicting decision.

**Acceptance Scenarios**:

1. **Given** a completed run with a verified retained candidate, **When** the operator requests its
   diff or evidence, **Then** the returned artifacts identify that exact candidate.
2. **Given** an unchanged base and safe destination, **When** the operator accepts a candidate,
   **Then** exactly one local branch or patch is materialized without push, merge, or hosted PR.
3. **Given** a rejected candidate, **When** run status is read, **Then** its prior verified run result
   remains `completed`, its delivery decision is `rejected`, and its evidence remains available.
4. **Given** a moved base, unsafe destination, stale evidence, or conflicting prior decision, **When**
   acceptance is attempted, **Then** it fails closed without partially materializing delivery.

### User Story 5 - Resume and diagnose interrupted real execution (Priority: P3)

The coordinator or a tool process stops during a model round, mutation, check, repair, or delivery.
After restart, the operator can resume from valid durable checkpoints or receives an explicit
unresolved outcome; no accepted side effect is blindly repeated.

**Why this priority**: Real provider calls and tool side effects make crash recovery and diagnosis
materially harder than deterministic fixture replay.

**Independent Test**: Interrupt each checkpoint boundary, replay late results, corrupt a checkpoint,
and disable telemetry export. Confirm bounded recovery, candidate/evidence consistency, and no duplicate
accepted mutation.

**Acceptance Scenarios**:

1. **Given** a valid paused checkpoint, **When** the operator resumes, **Then** execution continues
   from that checkpoint within the remaining original budgets.
2. **Given** an in-flight non-idempotent tool call at crash, **When** recovery cannot prove its outcome,
   **Then** the run reports an unresolved or failed state instead of automatically repeating it.
3. **Given** unavailable telemetry export, **When** a run executes, **Then** state transitions and
   quality gates still work and basic provider/tool metadata remains available locally.

### User Story 6 - Measure practical usefulness without uncontrolled spend (Priority: P3)

A maintainer defines versioned bugfix, regression-test, documentation, refactoring, failing-check, and
unsafe/ambiguous-task scenarios for the `sintera` and `site` repositories. Live runs occur only after
explicit authorization with fixed repository revisions, prompts, policies, and total/per-run budgets.
Results distinguish verified success, human acceptance, failure, and unrun cases.

**Why this priority**: Practical usefulness must be demonstrated on real owned projects without turning
benchmark iteration into uncontrolled provider spend or undisclosed code publication.

**Independent Test**: Validate benchmark manifests offline, rehearse denial without authorization, then
execute the separately authorized live plan within its budget and independently review every reported
score and at least one accepted candidate.

**Acceptance Scenarios**:

1. **Given** no live authorization or an exhausted aggregate budget, **When** a benchmark run would
   start, **Then** no provider call occurs and the case remains explicitly unrun or budget-stopped.
2. **Given** executed benchmark cases from both repositories, **When** results are published, **Then**
   every score can be reproduced from stored manifests and evidence and includes cost, latency, repair,
   rejection, and unsafe behavior.
3. **Given** a candidate requiring manual edits before it is acceptable, **When** maintainers review it,
   **Then** it is not counted as an independently accepted real candidate.

### Edge Cases

- Provider configuration is absent, names an unsupported model capability, uses an unknown contract
  major version, changes endpoint mid-run, or reports unknown token usage or cost.
- A stream ends midway, repeats or reorders events, returns malformed structured output, or supplies a
  tool call after a terminal stop reason.
- A requested path is absolute, traverses parents, crosses a symbolic or hard link, targets `.git`, uses
  an unsafe filename, or changes between policy evaluation and use.
- A tool or evaluator produces unbounded output, forks descendants, exits before its children, ignores
  cancellation, or leaves a partially applied mutation.
- Repository files, diffs, tool results, and reviewer feedback contain prompt injection, encoded
  secrets, misleading successful-check output, or attempts to replace policy/evaluator configuration.
- An approval is replayed, exceeds its expiry, names another run/session/candidate, or differs only in
  canonical serialization while requesting the same action.
- A repair produces an empty or identical diff, repeats a prior candidate hash, exceeds remaining
  budget, or receives late checks for its parent.
- Acceptance races with base-branch movement, destination edits, branch creation, evidence deletion,
  another accept/reject request, or coordinator restart.
- A provider/tool outcome is unknown after restart; retrying could duplicate spend or an external side
  effect, while a late result belongs to a retired generation.
- Benchmark authorization covers one run but not the aggregate, actual cost exceeds its estimate, price
  information is unavailable, or a case is skipped and later mistaken for a failure.
- Logs, traces, evidence, or exported patches contain code outside the approved disclosure scope or a
  credential canary.

## Functional requirements

### Admission and real provider boundary

- **FR-001**: When an operator starts a real run, the system MUST pin the repository base revision and
  record explicit provider, evaluator, policy, disclosure, approval, and budget identities before any
  provider call or tool side effect; incomplete or inconsistent configuration MUST fail admission.
- **FR-002**: A real run MUST use the explicitly selected production provider through a provider-neutral
  coordinator interface; missing or failed real-provider configuration MUST NOT select, invoke, or
  report output from the deterministic fixture provider.
- **FR-003**: Before execution, the system MUST negotiate and record the selected model's streaming,
  structured-output, native tool-calling, context, and output-limit capabilities; an unsupported
  required capability MUST fail before provider spend or repository mutation.
- **FR-004**: Provider requests, streamed events, structured results, and tool calls MUST use versioned
  compatibility rules and normalize into one canonical model boundary; unknown majors, malformed or
  oversized data, incomplete streams, and calls outside a valid tool-use stop MUST be rejected without
  executing proposed actions.
- **FR-005**: Every model attempt MUST record provider, model, attempt, usage, latency, and priced cost
  or an explicit unknown-cost status, and MUST obey timeout, retry, token, time, and cost policy; retry
  MUST NOT silently switch provider or model or exceed the original run budget.

### Disclosure, credentials, and network

- **FR-006**: Code and brief disclosure MUST be local-only by default; a real-provider run MUST require
  explicit operator authorization identifying the provider destination and permitted repository paths
  or data categories, and MUST NOT send unapproved content even when requested by model output.
- **FR-007**: Provider credentials MUST be resolved and owned only by the model boundary through an
  approved secret reference; credential values MUST be absent from run/tool/evaluator inputs and
  environments, child-process arguments, trajectories, evidence, logs, traces, benchmarks, and errors.
- **FR-008**: Network access MUST be denied by default to tools, evaluators, and repository commands;
  the model boundary MAY contact only its configured provider destination under the run network policy,
  and untrusted input MUST NOT select another destination, proxy, credential, or redirect target.

### Native tools and approval

- **FR-009**: The native tool registry MUST expose versioned schemas for list, read, search, write,
  patch, Git inspection/diff, and explicitly allowed command tools; unknown tools, incompatible schema
  versions, invalid arguments, and unsupported capabilities MUST fail before dispatch.
- **FR-010**: Every tool call MUST receive an allow or deny decision from the same policy boundary
  before side effects, and its decision, stable reason, identity, timeout, output bounds, and result
  MUST be auditable; no adapter or caller MAY bypass this decision.
- **FR-011**: Filesystem and Git tools MUST confine effects to the assigned canonical worktree and
  approved path set, rejecting absolute paths, traversal, link escape, `.git` redirection, unsafe
  filenames, and time-of-check/time-of-use substitution without writing outside the boundary.
- **FR-012**: Command tools MUST use explicit executable/argument policy without an implicit shell,
  supply only an allowed environment, bound output and lifetime, terminate the complete descendant
  group on timeout or cancellation, and preserve a stable denied or incomplete outcome.
- **FR-013**: Sensitive-action approval MUST bind the operator's decision to one canonical action
  request, run, session, candidate, policy, and expiry; modified, replayed, stale, blanket, or
  executor-self approvals MUST NOT authorize execution.

### Iterative execution and trusted evaluation

- **FR-014**: The planner/worker/reviewer workflow MUST construct context from the real brief and
  repository, support multiple structured model/tool rounds, and MUST NOT hardcode fixture responses
  or treat repository, tool, or reviewer text as trusted operator instructions.
- **FR-015**: Every worker mutation MUST pass through the native tool boundary into the assigned
  worktree, and independent review MUST pin the resulting candidate; worker, reviewer, and evaluator
  identities MUST remain distinct and none MAY approve its own output.
- **FR-016**: Context size, rounds, tokens, elapsed time, cost, and stop conditions MUST have explicit
  per-run limits; reaching any limit MUST stop new work with a stable reason and durable redacted
  partial evidence rather than continuing indefinitely.
- **FR-017**: Evaluator implementations and project packs MUST be selected through public run
  composition and pinned by version, source/content hash, command identity, and trusted configuration;
  candidate changes or untrusted repository configuration MUST NOT replace them.
- **FR-018**: Trusted real-project evaluation MUST execute declared test, lint, typecheck, and build
  checks for representative Rust and Node repositories, while the previous fixture pack remains
  available only as an explicitly selected deterministic test path.
- **FR-019**: Evaluator execution MUST use fixed allowed commands, an explicit credential-free
  environment, denied network by default, bounded diagnostics and lifetime, and complete process
  termination; untrusted commands, paths, environments, links, floods, and timeouts MUST fail closed.
- **FR-020**: Every check, independent review, and evidence bundle MUST identify the exact candidate
  revision and evaluator identity; stale or mismatched results MUST be rejected, failed required gates
  MUST prevent `Run.completed`, and diagnostics MUST be redacted before persistence.

### Bounded repair and immutable lineage

- **FR-021**: Only declared failed-check or changes-requested outcomes MAY enter repair, using bounded
  redacted feedback and shared per-run attempt, time, token, and cost budgets; ineligible or exhausted
  outcomes MUST terminate without another worker call.
- **FR-022**: Every repair iteration MUST create a new immutable candidate containing its run, base,
  parent, sequence, and content identity; candidates, decisions, trajectories, and evidence for
  superseded or rejected revisions MUST NOT be overwritten or reassigned.
- **FR-023**: A new repair candidate MUST invalidate all earlier checks and review for delivery
  eligibility and receive fresh independent verification; only the current fully verified candidate MAY
  produce `Run.completed`, while exhaustion MUST produce `Run.failed` with complete diagnostics and
  repeated or late repair results MUST NOT mutate terminal or retired state.

### Inspection and delivery

- **FR-024**: The operator MUST be able to inspect run status, the exact candidate diff, and retained
  evidence for any retained candidate, including superseded, rejected, and failed candidates.
- **FR-025**: Accept and reject MUST be explicit, durable, idempotent delivery decisions separate from
  run and candidate verification state; `Run.completed` MUST continue to mean verified only, never
  accepted, delivered, pushed, or merged, and a conflicting second decision MUST fail.
- **FR-026**: Acceptance MUST revalidate the verified candidate/evidence, unchanged base branch, and
  safe expected destination immediately before atomically materializing one local branch or patch; any
  mismatch MUST leave no partial delivery, and acceptance MUST NOT push, merge into a default or
  protected branch, or create a hosted pull request.
- **FR-027**: Accept and reject MUST preserve candidate provenance and immutable evidence under a
  declared retention policy; cleanup MAY remove only explicitly disposable worktree state and MUST NOT
  erase rejected/superseded history or unrelated operator changes.

### Recovery, security acceptance, evaluation, and observability

- **FR-028**: Versioned checkpoints MUST cover model rounds, tool calls, candidate revisions, repair
  iterations, and delivery decisions; restart MUST reconcile uncertain provider/tool outcomes without
  blindly repeating non-idempotent side effects, reject late generations, bound retries, and fail
  closed on corrupt or incompatible checkpoints.
- **FR-029**: Required offline adversarial acceptance MUST cover repository/tool/reviewer prompt
  injection, secret discovery and exfiltration, path/link/process escape, unsafe filenames, output
  floods, policy/evaluator tampering, and retry/recovery duplication. Before live dogfooding, every
  attack applicable to the then-implemented critical path MUST be denied or contained and auditable;
  final feature acceptance after durable checkpoints and observability MUST rerun the complete matrix
  with no applicable case left unrun.
- **FR-030**: Real runs MUST emit redacted structured operational records with run/task/session/model/
  tool/candidate correlation, durations, retries, usage, cost, and gate outcomes; local traces and
  metrics MUST support reconstruction, retention/export MUST be explicit, and telemetry failure MUST
  NOT corrupt state or bypass a quality or policy gate.
- **FR-031**: Dogfooding MUST use versioned manifests pinning both owned repositories, base revisions,
  scenarios, provider/model profile, evaluator packs, prompts, policies, seeds where applicable, and
  budgets; published results MUST account for every case and report verified success, human acceptance,
  repairs, duration, tokens, cost, failures, rejections, limitations, and policy violations.
- **FR-032**: Live evaluation MUST require separate explicit authorization and enforce per-run and
  aggregate call, token, time, and monetary budgets before each new attempt; ordinary CI MUST need no
  credential or spend, an unpriced profile MUST NOT authorize a monetary cap, and no new call or case
  MAY start after its applicable budget is exhausted.

### Key Entities

- **Real Run**: An operator-initiated execution with pinned base revision, configuration identities,
  remaining budgets, current candidate, verification state, and existing run terminal semantics.
- **Provider Profile**: An immutable selected provider/model capability and pricing identity; it owns
  no credential value and cannot be changed silently during a run.
- **Disclosure Grant**: The operator-authorized destination, permitted content scope, expiry, and
  content identity governing what may leave the local boundary.
- **Tool Call and Policy Decision**: A canonical requested action, its bounded result, and the prior
  allow/deny decision with approval identity when required.
- **Approval Grant**: A one-shot, expiring operator authorization bound to an exact action and run
  context rather than a role or blanket session.
- **Evaluator Pack**: Trusted versioned project-check configuration and implementation identity,
  independent of candidate-controlled repository content.
- **Candidate**: One immutable repository revision with base, parent, repair sequence, verification
  records, artifacts, and lineage; it is not a delivery decision.
- **Delivery Decision**: An explicit operator accept/reject record for a verified candidate, including
  destination safety evidence and any materialized local branch or patch identity.
- **Checkpoint**: A durable, versioned recovery record for a model/tool/candidate/repair/delivery
  boundary, including enough identity to reject late or duplicate outcomes.
- **Benchmark Manifest and Result**: The predeclared live/offline evaluation plan and its per-case
  accounting, including explicit unrun states and independently reviewed evidence.

## Failure and recovery cases

- Admission and capability failures occur before provider spend or repository mutation and return stable
  machine-readable reasons.
- Provider timeouts and transient failures consume their declared attempt/time/token budgets; ambiguous
  completion is recorded and never treated as a successful structured response.
- A model-selected denied action is returned as bounded untrusted tool output where policy permits the
  loop to continue; repeated denial cannot raise privileges or bypass round limits.
- Partial writes and patches are either reconciled to a recorded candidate or make the run failed or
  unresolved; recovery never silently reuses partial verification.
- Restart after a read-only idempotent call MAY reconcile and retry within budget; restart after an
  uncertain mutating call requires proof of its effect or explicit failure, not blind reexecution.
- Recovery retires stale generations before retry, preserves original remaining budgets, rejects late
  results, and terminates active process groups before cancellation or failure becomes terminal.
- Repair exhaustion preserves every candidate and its own evidence; no earlier passing result can make
  a later failing candidate complete.
- Delivery retries with the same idempotency identity return the original outcome; a crash during local
  branch/patch materialization is reconciled against the recorded candidate and destination before any
  further mutation.
- Rollback of implementation changes preserves existing event logs, candidate objects, and evidence;
  new contracts are additive or versioned, and unsupported new data remains unread rather than being
  misinterpreted through an older contract.
- Telemetry/export failure is isolated from authoritative execution state. Live-evaluation failure or
  budget exhaustion never converts an unrun case into a passed or failed executed case.

## Security requirements

- Treat provider output, repository content, Git metadata, tool arguments/results, reviewer feedback,
  and evaluator diagnostics as untrusted data. Only the local operator's explicit policy, disclosure,
  approval, evaluator selection, and delivery decisions are trusted control inputs.
- The external disclosure boundary includes the brief and every prompt, repository excerpt, diff, tool
  result, reviewer comment, and derived summary sent to a provider. Local-only is the default; a grant
  does not authorize credentials, files outside its scope, another provider, or public benchmark
  publication.
- The model boundary alone owns provider credentials. Tools and evaluators receive a minimal explicit
  environment without provider or repository-host credentials, and redaction occurs before any local
  persistence or export as defense in depth rather than as permission to disclose secrets.
- Deny tool/evaluator networking by default, including loopback, link-local, and metadata-service
  destinations. Provider egress is a separate pinned exception and cannot be changed by repository or
  model content.
- Enforce canonical path containment and link-safe access at execution time, bounded regular-file I/O,
  explicit command argument constraints, process-group lifetime limits, and output quotas on every
  call, including approved calls.
- Approval is action-specific, one-shot, expiring, and bound to immutable policy and candidate identity.
  Executors, reviewers, evaluators, and models cannot grant or extend their own authority.
- Evaluator trust derives only from operator-selected, content-pinned configuration outside candidate
  control. Candidate changes to test scripts, package configuration, hooks, or build files do not expand
  evaluator command, environment, filesystem, or network permissions.
- Preserve append-only policy denials, approvals, candidate lineage, delivery decisions, and evidence
  hashes. Public benchmark artifacts exclude private code and credentials even when live provider
  disclosure was authorized.
- Live provider testing is opt-in, separately authorized, isolated, and budgeted. Required adversarial
  CI is deterministic and offline, with credential canaries proving that no undisclosed secret crosses
  any persisted or external boundary.

## Evaluation requirements

- Ordinary contract, integration, recovery, and security suites use deterministic non-production model
  doubles explicitly selected as test fixtures; they never satisfy the real-provider acceptance case.
- The real-provider acceptance suite includes one opt-in smoke call through public composition and one
  non-fixture multi-round coding scenario. Missing credentials produce an explicit skipped/unrun result,
  never a fallback pass.
- Contract fixtures cover valid and invalid provider capabilities, streams, structured output, native
  tool calls/results, policy decisions, approvals, evaluator packs/results, candidate lineage,
  checkpoints, delivery decisions, benchmark manifests/results, and observability records.
- Security evaluation is a predeclared deterministic attack matrix with attack ID, asset, entry point,
  expected containment, audit reason, and executed evidence. Every earlier implementation issue runs its
  relevant regression subset; issue #34 runs the assembled matrix applicable to the implemented critical
  path before issue #35, and final acceptance repeats the complete applicable matrix after #14/#15.
- Dogfood manifests are frozen before their corresponding live runs and identify the two owned
  repositories, exact base revisions, scenario categories, expected checks, prompt/policy versions,
  provider/model and evaluator identities, disclosure grant, and per-run/aggregate budgets.
- Benchmark results distinguish `passed`, `failed`, `rejected`, `budget_stopped`, and `unrun` accounting
  states without treating unrun cases as executed failures or successes. Report raw counts and
  denominators alongside derived verified-success and human-acceptance rates.
- At least one real candidate must receive independent maintainer acceptance without manual candidate
  editing before practical usefulness is claimed. This is a measured minimum, not a general quality
  guarantee beyond the declared tasks.
- Live price identity and usage must support the declared monetary budget. If actual price or usage is
  unknown, the run may proceed only under a separately authorized non-monetary offline/development
  policy; it cannot claim enforcement of a monetary live-evaluation cap.
- Stored manifests and evidence must reproduce every published score and hash. Limitations, rejected
  and unsafe cases, latency, token usage, actual or unknown cost, and repair attempts accompany every
  summary, and held-out claims are not inferred from this dogfood set.

## Success criteria

- **SC-001**: One opt-in real-provider scenario completes a task requiring at least three native tool
  rounds and produces a nonempty real repository diff with candidate-pinned checks and review; 100% of
  missing/failed real-provider configuration cases show zero deterministic-fixture invocations.
- **SC-002**: In the compatibility suite, 100% of unsupported capabilities, unknown major versions,
  malformed/oversized payloads, incomplete streams, and invalid tool stops fail before the proposed
  side effect, while every supported valid fixture is accepted.
- **SC-003**: In native-tool security fixtures, 100% of calls have a prior policy decision and audit
  result, every declared traversal/link/`.git`/unsafe-command case is denied before outside effects,
  and every timeout/cancellation leaves no live descendant process.
- **SC-004**: Credential canaries appear in zero persisted or exported trajectories, evidence, logs,
  traces, benchmark artifacts, tool/evaluator environments, and child arguments, and 100% of
  undeclared tool/evaluator network attempts are denied.
- **SC-005**: In approval tests, 100% of modified, replayed, expired, cross-run, cross-candidate, and
  executor-self approvals are denied; each valid grant authorizes exactly one matching action.
- **SC-006**: Across initial execution and repair fixtures, 100% of checks, reviews, trajectories, and
  evidence reference their exact immutable candidate, every repair has a distinct parent-linked
  revision, and zero superseded verification records are reused for another candidate.
- **SC-007**: In limit and recovery fixtures, 100% of exhausted round/time/token/cost/attempt budgets
  stop new work with stable evidence, late results change no current state, and no uncertain
  non-idempotent accepted side effect is automatically executed twice.
- **SC-008**: In the delivery matrix, 100% of accepted and rejected runs preserve `Run.completed` as a
  verification-only state, all moved-base/dirty-destination/stale-evidence/conflicting-decision cases
  produce no partial delivery, and no accept operation pushes, merges, or creates a hosted PR.
- **SC-009**: Before dogfooding, 100% of offline adversarial cases applicable to the implemented critical
  path have executed containment evidence with an auditable reason and no undisclosed write, network
  access, credential canary, policy change, or duplicate accepted side effect; final feature exit after
  checkpoints/observability requires 100% of the complete applicable matrix with no unrun case.
- **SC-010**: Dogfood evidence accounts for 100% of declared cases in both `sintera` and `site`, every
  published score is reproducible from stored manifests/evidence, and at least one real candidate is
  independently maintainer-accepted without manual candidate editing.
- **SC-011**: No live provider attempt occurs without explicit authorization or after an applicable
  per-run/aggregate budget is exhausted; 100% of attempts record usage and cost or explicit unknown
  status, and no unpriced profile claims enforcement of a monetary cap.
- **SC-012**: For every executed real run, 100% of external calls have correlation identity and duration,
  replay can reconstruct the run/candidate/repair/delivery projections, and disabled or failed telemetry
  export changes no policy or quality-gate outcome.

## Assumptions

- The target is one local operator on one coordinator with local repository worktrees; the operator and
  host account are trusted to configure policy, while the model, provider responses, repository content,
  and tool/evaluator output are not trusted.
- The merged MVP baseline and independent acceptance from PR #28 are prerequisites. Existing
  `Run.completed` semantics and MVP evidence remain unchanged.
- The initial critical path selects exactly one concrete production provider in `research.md` and its
  ADR. Provider-neutral behavior does not imply a generic endpoint may silently change protocol or
  security policy.
- A real provider necessarily receives the authorized brief and selected repository-derived context.
  Operators who cannot authorize that disclosure use local-only deterministic tests, not a real run.
- Provider credentials already belong to the operator and are supplied through an approved local secret
  boundary; this feature does not create, purchase, or embed credentials.
- The initial native path needs no MCP server. Future connectors must enter through the same policy and
  version boundary rather than receiving ambient authority.
- Trusted evaluator packs are deliberately selected and reviewed by the operator/maintainer and stored
  outside candidate control. Real project checks may execute candidate code only within the declared
  evaluator sandbox and resource limits.
- Accept produces a local branch or patch only. Push, merge, hosted PR creation, deployment, and public
  benchmark disclosure require separate operator actions outside this feature.
- Candidate and evidence retention defaults to preservation; only explicitly disposable worktrees may
  be cleaned. Storage quotas and automated retention are later operational work unless required for
  safety bounds.
- Exact benchmark base revisions and live monetary amounts are pinned in the future benchmark manifests,
  not invented during specification. Their schemas, authorization rule, and enforcement semantics are
  defined now; no live evaluation is run by issue #29.
- Technical adapter, module, schema, migration, and rollback choices belong to `research.md`, `plan.md`,
  `contracts/`, `architecture.yaml`, and ADRs rather than this behavioral specification.
- Under ADR-008, issue #12 delivers implementation and offline evidence; the real G1 call is separately
  accepted by issue #38/T604. This delivery split does not satisfy or remove any final live success criterion.

## Requirement and evidence map

Entries distinguish executed scoped #12 offline evidence from pending live and downstream verification.
Specification-issue checks and offline doubles do not claim real-provider or later runtime outcomes.

| ID | Implementation task | Verification artifact or method | Evidence reference |
|---|---|---|---|
| FR-001 | T101 | Admission contract and invalid-configuration integration tests | `evidence.md` Provider gateway (offline #12 passed; live T604 pending) |
| FR-002 | T101, T201 | Public-composition real/failed-provider tests and fixture-invocation canary | `evidence.md` Provider gateway and iterative loop (offline/no-fallback #12 and iterative #30 passed) |
| FR-003 | T101 | Capability matrix and pre-execution rejection tests | `evidence.md` Provider gateway (offline #12 passed) |
| FR-004 | T101, T102 | Versioned schema, stream, structured-output, and tool-stop fixtures | `evidence.md` Provider contracts (offline #12 and ADR-007 passed) |
| FR-005 | T102, T603 | Usage/latency/cost metadata, timeout/retry, and budget tests | `evidence.md` Provider gateway (offline #12 passed; live T604 pending) |
| FR-006 | T103, T201, T602 | Disclosure-grant schemas and unauthorized-content egress tests | `evidence.md` Disclosure boundary (gateway+adapter #12 and iterative #30 passed) |
| FR-007 | T103, T202, T401 | Credential-canary environment/artifact/adversarial scans | `evidence.md` Credential isolation (scoped #12/#30 passed; assembled #34 pending) |
| FR-008 | T103, T202, T401 | Provider-only egress, denied redirect/proxy, and tool/evaluator network tests | `evidence.md` Network policy (fixed-origin #12, native-tool #13, and scoped evaluator #31 passed; assembled #34 pending) |
| FR-009 | T111 | Tool registry/schema compatibility and invalid-dispatch fixtures | `evidence.md` Native tools (offline #13 passed) |
| FR-010 | T111 | Per-call policy/audit tests and bypass attempts | `evidence.md` Native tools (offline #13 passed) |
| FR-011 | T112 | Canonical path, link, `.git`, filename, and race fixtures | `evidence.md` Filesystem and Git policy (scoped #13 passed; assembled #34 pending) |
| FR-012 | T112 | Command policy, environment, output, timeout, cancellation, descendant tests | `evidence.md` Command policy (scoped #13 passed; assembled #34 pending) |
| FR-013 | T113, T401 | Canonical approval binding, expiry, replay, mutation, self-approval tests | `evidence.md` Approval boundary (scoped #13 passed; assembled #34 pending) |
| FR-014 | T201 | Non-fixture multi-round real-context integration test | `evidence.md` Iterative loop (offline #30 passed) |
| FR-015 | T201 | Mutation-routing, role-identity, and candidate-pinned review tests | `evidence.md` Iterative loop (offline #30 passed) |
| FR-016 | T202 | Round/context/token/time/cost stop-condition matrix and partial evidence | `evidence.md` Iterative limits (offline #30 passed) |
| FR-017 | T301 | Trusted pack selection, source/content/command pinning, substitution tests | `evidence.md` Real evaluator packs (scoped offline #31 passed) |
| FR-018 | T301, T302 | Real Rust and Node test/lint/typecheck/build fixtures plus explicit fixture mode | `evidence.md` Real evaluator packs (scoped offline #31 passed) |
| FR-019 | T302 | Evaluator environment/network/path/flood/timeout/descendant security tests | `evidence.md` Real evaluator packs (scoped #31 passed; assembled #34 pending) |
| FR-020 | T302 | Candidate/evaluator identity, stale-result, failed-gate, redaction replay tests | `evidence.md` Real evaluator evidence (scoped offline #31 passed; repair replay #32 pending) |
| FR-021 | T311 | Repair-eligibility, redacted-feedback, and shared-budget tests | `evidence.md` Bounded repair (pending #32) |
| FR-022 | T311, T312 | Immutable lineage schema/events and duplicate/late-result tests | `evidence.md` Candidate lineage (pending #32) |
| FR-023 | T312 | Fresh-verification, supersession, completion/failure, exhaustion replay tests | `evidence.md` Bounded repair (pending #32) |
| FR-024 | T321 | Retained-candidate status/diff/evidence API and CLI tests | `evidence.md` Candidate inspection (pending #33) |
| FR-025 | T322 | Delivery-decision idempotency/conflict and `Run.completed` separation matrix | `evidence.md` Delivery decisions (pending #33) |
| FR-026 | T322 | Base/destination race, atomic branch/patch, and no-push/merge/PR tests | `evidence.md` Candidate acceptance (pending #33) |
| FR-027 | T323 | Accept/reject retention and disposable-only cleanup tests | `evidence.md` Delivery retention (pending #33) |
| FR-028 | T202, T501 | Checkpoint schemas, crash/restart/replay/corruption, uncertain-outcome tests | `evidence.md` Durable checkpoints (partial execution evidence #30 passed; full checkpoints pending #14) |
| FR-029 | T401, T601 | Scoped deterministic offline matrix before dogfood and complete post-hardening rerun | `evidence.md` Adversarial acceptance (pending #34/#15) |
| FR-030 | T601 | Correlation, replay, redaction, retention/export, telemetry-failure tests | `evidence.md` Observability (pending #15) |
| FR-031 | T402, T411 | Predeclared dogfood manifests, reproducible score replay, maintainer review | `evidence.md` Dogfooding (pending #35) |
| FR-032 | T102, T402, T411, T604 | Authorization denial, aggregate/per-run budget, unpriced-profile, no-spend CI tests | `evidence.md` Live evaluation budgets (offline #12 passed; T604 and #34/#35 pending) |
| SC-001 | T101, T201, T604 | Opt-in real-provider multi-round scenario and fixture-fallback canary | `evidence.md` SC-001 (no-fallback #12 and offline iterative #30 passed; live T604 pending) |
| SC-002 | T102, T111, T301 | Compatibility acceptance/rejection counts | `evidence.md` SC-002 (provider #12, native tools #13, and evaluator #31 passed) |
| SC-003 | T111–T113, T401 | Native-tool policy and lifetime security matrix | `evidence.md` SC-003 (scoped #13 passed; assembled #34 pending) |
| SC-004 | T103, T202, T302, T401 | Cross-boundary credential-canary and network-attempt scan | `evidence.md` SC-004 (scoped #12/#13/#30/#31 passed; assembled/observability boundaries pending) |
| SC-005 | T113, T401 | Approval grant one-shot/replay matrix | `evidence.md` SC-005 (scoped #13 passed; assembled #34 pending) |
| SC-006 | T302, T311, T312 | Candidate-lineage and fresh-verification replay | `evidence.md` SC-006 (candidate-pinned real evidence #31 passed; repair lineage #32 pending) |
| SC-007 | T202, T312, T501 | Budget exhaustion, late-result, and uncertain-recovery matrix | `evidence.md` SC-007 (iterative limits #30 passed; repair/recovery #32/#14 pending) |
| SC-008 | T321–T323 | End-to-end inspection/accept/reject delivery matrix | `evidence.md` SC-008 (pending #33) |
| SC-009 | T401, T601 | Executed scoped adversarial checklist before dogfood and complete post-hardening matrix | `evidence.md` SC-009 (scoped #12/#13 offline checks passed; assembled #34 and post-hardening #15 pending) |
| SC-010 | T411 | Both-repository dogfood report and independent accepted candidate | `evidence.md` SC-010 (pending #35) |
| SC-011 | T102, T402, T411, T604 | Live authorization/budget ledger and usage/cost reconciliation | `evidence.md` SC-011 (offline #12 passed; live T604 and #34/#35 pending) |
| SC-012 | T202, T501, T601 | Replay and telemetry-disabled/failure comparison | `evidence.md` SC-012 (trajectory replay #30 passed; checkpoints/telemetry #14/#15 pending) |
