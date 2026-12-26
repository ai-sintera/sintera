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

- unified provider interface
- provider and model capability profiles
- streaming and structured output contracts
- function calling contract
- cost, timeout, and fallback policy
- local model adapter boundary

### Exit criteria

- the runtime can switch providers without changing coordinator logic
- unsupported model capabilities fail before execution
- model calls are recorded with provider, model, cost, and latency metadata

## Phase 3.2. Tool Gateway and policy

### Deliverables

- tool registry and routing contract
- MCP and native connector adapters
- approval flow for sensitive actions
- command, filesystem, network, and credential policy checks
- tool timeout, retry, and audit events

### Exit criteria

- every tool call passes a policy decision before execution
- denied actions produce an auditable reason
- tool adapters cannot bypass worktree and credential boundaries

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

## Phase 4.1. Durable runtime

### Deliverables

- run and task checkpoints
- resume after coordinator restart
- event replay for recoverable state
- retry and recovery policy records

### Exit criteria

- a paused run resumes from its last valid checkpoint
- event replay reconstructs the same projection
- cancellation terminates active sessions and releases leases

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

## Phase 5.1. Observability and tracing

### Deliverables

- structured logs with correlation IDs
- OpenTelemetry traces for runs, tasks, sessions, and tool calls
- metrics for latency, cost, retries, failures, and queue depth
- links from evidence bundles to logs and trace spans
- local export and retention policy

### Exit criteria

- one run can be reconstructed from logs, traces, metrics, and evidence
- every external call has a correlation ID and duration
- observability data contains no credentials or unredacted secrets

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
