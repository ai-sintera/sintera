# Sintera Roadmap

**Status:** authoritative roadmap

**Architecture:** [`architecture.md`](architecture.md)

**Development method:** [`sdd.md`](sdd.md)

## North Star

Sintera turns a brief into a verified repository change, preserves the full execution evidence and improves reusable agent skills through held-out validation.

```text
execute -> verify -> learn -> validate -> promote
```

## Release map

| Release | Phases | Outcome |
|---|---:|---|
| `0.1` | 0–2 | Rust coordinator and dependency-aware task graph |
| `0.2` | 3–4.1 | Local execution, gateways, policy, and durable runtime |
| `0.3` | 5–7 | SHA-pinned verification and SkillOpt skill promotion |
| `0.4` | 8–9 | Canonical trajectories, context intelligence, and FreeHand harness experiments |
| `0.5` | 10–11.1 | Knowledge ingestion, agent registry, learned evaluator, and AgentOps |
| `0.6` | 12 | Failure-driven benchmark growth |
| `1.0` | 13 | Team runtime on one coordinator |
| `2.0` | 14–15 | Distributed runners and enterprise hardening |
| Research | 16 | Advanced optimization and multimodal environments |

## Phase 0. Independent foundation

### Deliverables

- independent Sintera repository and license
- independent implementation policy for external runtime patterns
- AgentOpt upstream inventory with commit SHAs
- dependency and license manifest
- Rust workspace skeleton
- contract package
- first provider and benchmark decision

### Exit criteria

- clean build on a new machine
- contract tests run without provider credentials
- source and data boundaries are documented

## Phase 1. Rust control plane

### Deliverables

- domain entities
- SQLite WAL storage
- append-only event log
- projections
- run state machine
- idempotent commands
- CLI initialization and inspection

### Exit criteria

- coordinator restart restores state
- state transitions have unit and transaction coverage

## Phase 2. Task graph and scheduler

### Deliverables

- planner contract
- task graph validation
- dependency ordering
- ready-task calculation
- concurrency limits
- deterministic wait reasons
- failed-task propagation

### Exit criteria

- cyclic and malformed plans fail before execution
- ordering and concurrency tests pass

## Phase 3. Local execution MVP

### Deliverables

- Git worktree manager
- provider trait
- OpenAI-compatible adapter
- structured harness
- planner, worker and reviewer roles
- check runner
- trajectory capture
- timeout and heartbeat

### Exit criteria

- one command completes a fixture repository task
- output conforms to canonical trajectory schema

## Phase 3.1. Model Gateway

### Deliverables

- unified provider-neutral model interface
- provider and exact-model capability and price profiles
- one concrete OpenAI Responses adapter at a fixed HTTPS origin
- streaming, structured output, and native function-calling contracts
- explicit disclosure grant, provider-only credential ownership, and network exception
- timeout, retry, token/time/cost budgets, usage/latency metadata, and no silent fallback

### Exit criteria

- the runtime can switch providers without changing coordinator logic
- unsupported model capabilities fail before execution, spend, or repository mutation
- model calls record provider, model, usage, cost or explicit unknown status, and latency
- a real run without provider configuration fails explicitly and never invokes the deterministic fixture
- ordinary CI needs no provider credential or spend; the real smoke test is separately authorized

## Phase 3.2. Native Tool Gateway and policy

### Deliverables

- native tool registry, versioned schemas, routing, and result contracts
- list/read/search/write/patch, Git inspection/diff, and explicit command tools
- canonical per-call command, filesystem, network, environment, and credential policy
- exact-action, one-shot, expiring operator approval flow
- tool timeout, bounded output, cancellation, process-group termination, and audit events

### Exit criteria

- every tool call passes a policy decision before execution and has an auditable result
- denied actions produce stable reasons and cannot bypass worktree, network, or credential boundaries
- provider credentials are absent from tool/evaluator environments and artifacts
- the iterative real coding loop needs no MCP configuration

MCP connectors are deferred to issue #36 and must later adapt through this same boundary.

## Phase 3.3. Iterative structured real execution

### Deliverables

- real brief/repository planner context and iterative model/tool rounds
- worker mutations exclusively through native Tool Gateway
- distinct candidate-pinned reviewer identity
- context, round, token, time, cost, and stop-condition limits
- canonical redacted trajectory v2 and partial execution evidence

### Exit criteria

- one non-fixture provider task completes at least three native tool rounds and produces a real diff
- no production path hardcodes fixture output or silently falls back to deterministic execution
- every limit stops new work with stable evidence; reviewer and checks identify the exact candidate

## Phase 3.4. Trusted real project evaluators

### Deliverables

- operator-selected, content/source-pinned evaluator pack v2 configuration
- real Rust and Node test, lint, typecheck, and build fixtures
- fixed commands/environment, denied network, bounded diagnostics, and process lifetime
- candidate/pack/check/command-pinned evaluator result and evidence v2

### Exit criteria

- real checks execute in isolated worktrees and failed checks prevent `Run.completed`
- candidate or model content cannot substitute evaluator commands, policy, or identity
- the previous fixture pack remains available only as an explicit deterministic test path

## Phase 3.5. Bounded repair and immutable candidate lineage

### Deliverables

- repair eligibility, redacted feedback, and shared per-run attempt/time/token/cost budgets
- additive migration 3 with parent-linked candidate/repair projections
- immutable superseded candidates, trajectories, decisions, and evidence
- fresh deterministic checks and independent review for every child candidate

### Exit criteria

- one deliberately failing real check is repaired within budget
- every repair has a distinct child revision and no stale evidence is reused
- exhaustion produces `Run.failed`; late/repeated results cannot mutate terminal or retired state

## Phase 3.6. Candidate inspection and local delivery

### Deliverables

- run status, candidate lineage, exact diff descriptor, and evidence inspection
- explicit durable accept/reject decisions separate from run verification
- base/destination/evidence rechecks and atomic local branch or patch materialization
- accept/reject retention and disposable-only worktree cleanup

### Exit criteria

- every retained candidate's exact diff and evidence are inspectable
- moved base, dirty destination, stale evidence, or conflicting decision fails without partial delivery
- accept never pushes, merges into a default/protected branch, or creates a hosted PR
- `Run.completed` continues to mean verified, not accepted, delivered, or merged

## Phase 3.7. Adversarial security acceptance

### Deliverables

- deterministic offline ATK-001–ATK-022 applicable critical-path matrix
- prompt injection, secret exfiltration, path/link/process escape, flood, and tamper fixtures
- approval, evaluator substitution, late/retry duplication, and delivery race coverage
- offline live-authorization and aggregate/per-run budget guard fixtures

### Exit criteria

- every applicable attack is denied or contained with executed audit and credential-canary evidence
- required CI remains deterministic, offline, and provider-credential-free
- the scoped verdict permits dogfood only for the implemented critical path; it does not pre-accept later
  checkpoint/observability behavior

## Phase 3.8. Owned-repository dogfooding

### Deliverables

- frozen benchmark manifests for six scenario categories in each of `sintera` and `site`
- exact base revisions, prompts, model/price profiles, packs, policies, disclosure, and budgets
- per-case verification, human acceptance, repair, resource, safety, and delivery results
- independent maintainer review and public artifact disclosure review

### Exit criteria

- both repositories have executed declared-base evidence and every declared case is accounted for
- all published scores replay from manifests/evidence and include failures, costs, and limitations
- at least one real candidate is independently accepted without manual candidate editing
- no live credential, private code, or provider secret appears in public artifacts

## Phase 4. Leases and recovery

### Deliverables

- durable task leases
- session generations
- stale detection
- requeue after crash
- late-result rejection
- pause, resume and cancel
- bounded recovery budget

### Exit criteria

- killed worker is safely replaced
- restart leaves no dangling claim
- cancellation releases active leases

## Phase 4.1. Durable real execution runtime

### Deliverables

- versioned model-round, tool-call, candidate, repair, and delivery checkpoints
- additive migration 4 with original remaining retry/recovery/token/time/cost budgets
- reconciliation of uncertain provider and tool outcomes without blind side-effect repetition
- event replay across run, candidate, lineage, repair, delivery, and checkpoint projections
- public real-run pause, resume, and cancel composition

### Exit criteria

- a paused real run resumes from its last valid checkpoint within the original remaining budgets
- restart during provider/tool calls cannot silently repeat an accepted or uncertain non-idempotent effect
- event replay reconstructs all projections; late generations and corrupt checkpoints fail closed
- cancellation terminates active sessions/process groups and releases leases before reporting completion

## Phase 5. Verification and provenance

### Deliverables

- base and candidate revision pinning
- independent review
- evaluator pack contract
- deterministic checks
- immutable evidence bundle
- artifact hashes

### Exit criteria

- every result references one candidate revision
- stale evidence cannot be reused
- failed checks block promotion

## Phase 5.1. Real local execution observability

### Deliverables

- structured redacted logs with run/task/session/model/tool/candidate correlation IDs
- local traces for model calls, tools, checks, repair, delivery, and recovery
- metrics for latency, tokens, priced or unknown cost, retries, failures, queue depth, and active runs
- evidence links, explicit local export/retention/redaction, and telemetry-failure isolation
- complete post-checkpoint/post-observability adversarial security rerun

### Exit criteria

- one real run can be reconstructed from logs, traces, metrics, trajectories, events, and evidence
- every external call has correlation identity and duration; basic metadata survives disabled export
- telemetry data contains no credentials or unapproved code and telemetry failure changes no gate outcome
- the complete applicable ATK matrix passes with no unrun final-feature rows

## Phase 6. Skill Registry

### Deliverables

- skill and skill version entities
- content hashes
- candidate, accepted and rejected states
- experiment records
- promotion policy
- rollback

### Exit criteria

- every run pins a skill version
- rollback restores a previous version
- rejected candidates remain auditable

## Phase 7. SkillOpt integration

### Deliverables

- Python subprocess adapter
- experiment staging
- SkillOpt input and output contracts
- trajectory redaction
- baseline evaluation
- held-out validation
- promotion gate

### Exit criteria

- improved candidate is promoted
- regressed candidate is rejected
- repeated experiments are reproducible

## Phase 8. SkillLens experience layer

### Deliverables

- raw output normalization
- canonical trajectory store
- experience pool
- sequential and parallel extraction
- train, validation and test splits
- provenance and deduplication

### Exit criteria

- multiple providers produce one canonical schema
- extraction output is hashable and reproducible

## Phase 8.1. Context intelligence and memory

### Deliverables

- context assembly and compaction contracts
- semantic and procedural memory interfaces
- memory lifecycle and reset policy
- provenance-linked memory entries
- versioned handoff artifacts
- memory snapshot and restore tests

### Exit criteria

- context assembly is deterministic for a fixed run state
- memory entries retain provenance and access policy
- handoff artifacts can resume work in another session

## Phase 9. FreeHand harness

### Deliverables

- compact runtime prompt mode
- single shell tool contract
- context, cost and time meters
- headless execution
- external sandbox wrapper
- structured versus freehand benchmark

### Exit criteria

- both harnesses share safety and evidence contracts
- A/B report compares quality, cost, duration and recovery

## Phase 10. Resource2Skill ingestion

### Deliverables

- Markdown source registry
- chunking and metadata
- retrieval index
- grounded skill draft
- provenance links
- human approval
- executable asset manifest

### Exit criteria

- runbook becomes a reviewed seed skill
- every generated section links to source material

## Phase 10.1. Agent registry and A2A

### Deliverables

- agent registry and agent-card contract
- declared capabilities, tools, models, and health status
- agent-to-agent handoff protocol
- delegation and remote invocation policy
- local registry implementation

### Exit criteria

- a task is assigned only to an agent with declared capabilities
- an agent handoff preserves run, task, and evidence identity
- unavailable agents fail with a visible placement reason

## Phase 11. EvalOpt evaluator evolution

### Deliverables

- evaluator registry
- pairwise preference format
- blind annotation workflow
- disagreement sampling
- EvalOpt adapter
- held-out agreement metrics

### Exit criteria

- evolved evaluator improves held-out agreement
- deterministic checks remain mandatory

## Phase 11.1. AgentOps

### Deliverables

- versioning for prompts, skills, evaluators, and policies
- CI/CD workflow for candidate validation and promotion
- approval and rollback workflow
- production run monitoring and SLO definitions
- cost and concurrency budgets
- governance and audit reports

### Exit criteria

- every promoted artifact has an approval and evidence record
- a failed rollout automatically stops further promotion
- the previous accepted artifact can be restored

## Phase 12. EnvOpt benchmark generation

### Deliverables

- behavior map
- failure clustering
- missing-skill hypotheses
- EnvOpt adapter
- generated environment manifest
- build, review and probe loop
- accepted regression task registry

### Exit criteria

- generated task reproduces a known failure
- accepted task catches regression on a later run

## Phase 13. Team control plane

### Deliverables

- authenticated HTTP API
- project registry
- project policies
- credentials isolation
- artifact quotas
- dashboard
- audit export

### Exit criteria

- project isolation tests pass
- all mutating endpoints have authorization and idempotency coverage

## Phase 14. Distributed runners

### Deliverables

- runner registration
- capability schema
- remote leases
- runner heartbeat
- placement rules
- artifact transfer
- drain and graceful shutdown

### Exit criteria

- failed runner releases its lease
- compatible runner receives the task
- capability starvation is visible

## Phase 15. Enterprise hardening

### Deliverables

- external secret manager
- signed artifacts
- SBOM
- backup and restore
- disaster recovery
- SSO and SCIM
- retention policies
- tamper-evident audit export

### Exit criteria

- security review validates all trust boundaries
- restore works on a clean environment

## Phase 16. Research expansion

### Deliverables

- multimodal Resource2Skill domains
- EnvOpt RL environments
- multi-objective promotion
- model-specific skill variants
- automatic curriculum
- cross-benchmark transfer studies

### Exit criteria

- each research capability has an adapter, benchmark and reproducibility report

## Dependencies

```text
0 -> 1 -> 2 -> 3 -> 3.1 -> 3.2 -> 4 -> 4.1 -> 5 -> 5.1 -> 6 -> 7 -> 8 -> 8.1 -> 9
8.1 -> 10
10 -> 10.1
8.1 -> 11
7 + 11 -> 11.1
4 -> 12
7 + 11 + 11.1 -> 13
4 + 13 -> 14
13 + 14 -> 15
10 + 10.1 + 11 + 12 -> 16
```

### Real local execution critical-path overlay

The verified deterministic MVP (including phases 4 and 5 recovery/verification) is the baseline for the
post-MVP real execution queue. Issue #29 fixes the following authoritative order for that feature, refining
the broad release dependency graph above rather than implying that MVP phases are reimplemented:

```text
specification #29
  -> Model Gateway #12 (phase 3.1)
  -> native Tool Gateway #13 (phase 3.2)
  -> iterative loop #30 (phase 3.3)
  -> real evaluators #31 (phase 3.4)
  -> bounded repair #32 (phase 3.5)
  -> local delivery #33 (phase 3.6)
  -> adversarial acceptance #34 (phase 3.7)
  -> dogfooding #35 (phase 3.8)
  -> durable checkpoints #14 (phase 4.1)
  -> observability and final security rerun #15 (phase 5.1)
```

MCP #36 is deliberately outside this critical path. Context intelligence (8.1), A2A (10.1), and AgentOps
(11.1) remain outside it as well. The #34 security verdict is scoped to the then-assembled path; final
feature acceptance requires the complete applicable security rerun after #14/#15 and every FR/SC evidence
row in `specs/002-real-local-execution/`.

## Common gate for every phase

Every phase must produce:

- updated specification
- architecture manifest
- contract changes
- tests
- security review where applicable
- benchmark evidence where agent behavior changes
- artifact hashes
- known limitations
- rollback or recovery procedure

Sintera reaches public MVP when a clean machine can execute one complete run, recover a killed worker, verify one immutable candidate revision, optimize one skill through SkillOpt and explain every promotion decision from stored evidence.
