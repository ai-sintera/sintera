# Sintera Architecture

**Status:** proposed target architecture

**Scope:** independent Rust product that combines a verified agent runtime with AgentOpt integrations.

**Source strategy:** Sintera is implemented independently in Rust. External research projects are connected through version-pinned adapters and stable contracts.

---

## 1. Product boundary

Sintera turns a brief into a verified repository change and uses execution evidence to improve reusable agent skills.

```text
brief
  -> run admission
  -> planning
  -> dependency-aware tasks
  -> leased agent sessions
  -> isolated worktree changes
  -> independent review
  -> SHA-pinned verification
  -> trajectory and evidence
  -> SkillOpt candidate
  -> held-out validation
  -> skill promotion or rejection
```

Sintera owns runtime execution, safety, task state, evidence and release decisions. AgentOpt projects provide replaceable optimization and research components.

### Product boundaries

Sintera includes:

- Rust coordinator and local runner
- task graph and dependency scheduler
- leases, heartbeat and recovery
- isolated Git worktrees
- provider and harness adapters
- independent review and verification
- immutable evidence and audit events
- Skill Registry and promotion gates
- SkillOpt, SkillLens, Resource2Skill, EvalOpt, EnvOpt and FreeHand adapters

Sintera excludes from the initial product:

- embedded editor plugins and editor-specific protocols
- repository-host-specific onboarding
- provider-specific control-plane APIs
- direct coupling to any external runtime or database schema

---

## 2. Independence and licensing

Sintera has its own repository, license, domain model and contracts. External research repositories are optional dependencies and are connected through version-pinned adapters. Their license notices and upstream commit information are preserved when code or packaged artifacts are used.

---

## 3. Architecture

```text
                           Sintera Control Plane
                 +-------------------------------------+
                 | Rust Coordinator                    |
                 | admission, scheduler, state machine |
                 | recovery, policy, audit             |
                 +-------------+-----------------------+
                               |
             +-----------------v------------------+
             | Sintera Data Plane                |
             | SQLite WAL + artifact filesystem  |
             +--+---------------+-----------------+
                |               |
     +----------v------+ +------v----------+ +-------------------+
     | Execution       | | Verification    | | Skill and Research |
     | Plane           | | Plane           | | Plane              |
     | runner          | | checks          | | Skill Registry      |
     | worktree        | | review          | | SkillOpt adapter    |
     | leases          | | packs           | | SkillLens           |
     | providers       | | evidence        | | Resource2Skill      |
     | FreeHand        | | SHA pin         | | EvalOpt / EnvOpt    |
     +-----------------+ +-----------------+ +-------------------+
```

### 3.1 Control plane

Rust control plane owns:

- run lifecycle
- task graph validation
- dependency scheduling
- concurrency limits
- task claim and lease ownership
- operator pause, resume and cancel
- stale session detection
- recovery and requeue
- policy enforcement
- experiment and promotion state

### 3.2 Execution plane

Execution plane owns:

- Git worktree creation and cleanup
- provider process or API invocation
- harness selection
- command execution policy
- heartbeat and timeout
- raw output capture
- canonical trajectory creation
- process termination

Two harness modes are supported:

- `structured` with planner, worker and reviewer roles
- `freehand` with a compact runtime prompt and one shell tool

Both modes use the same worktree, lease, timeout, security and trajectory contracts.

### 3.2.1 Real local execution boundary

The post-MVP real execution path adds five explicit boundaries without transferring state ownership out of
Rust:

```text
operator configuration
  -> Model Gateway (capabilities, disclosure, budgets, canonical model rounds)
  -> isolated OpenAI Responses adapter (fixed HTTPS origin and provider credential)
  -> structured planner/worker/reviewer loop
  -> native Tool Gateway (registry, policy, one-shot approval, bounded audit)
  -> canonical worktree and candidate
  -> trusted evaluator and immutable evidence
  -> separate local delivery decision (branch or patch only)
```

- `model-gateway` owns provider-neutral model requests/results, capability negotiation, disclosure grants,
  secret references, usage and budget metadata. The concrete `openai-provider` is composed only at the
  public application boundary; coordinator, domain and harness logic do not import vendor wire types.
- `tools` owns native list/read/search/write/patch/Git/command dispatch and policy. Every mutation and
  sensitive action crosses this boundary. MCP is a future adapter into the same contracts, not an ambient
  authority bypass.
- Trusted evaluator packs are content/source-pinned outside candidate control. Every repair creates a new
  parent-linked candidate and repeats all checks and independent review. Existing trajectory/evidence v1
  remain valid for deterministic MVP runs; iterative real runs select their v2 contracts.
- `delivery` owns inspection and explicit accept/reject records. `Run.completed` remains verification-only.
  Acceptance materializes one local branch or patch after base/destination/evidence rechecks and never
  implicitly pushes, merges or creates a hosted pull request.
- Additive migration 3 stores candidate/repair/delivery projections; migration 4 later adds model/tool/
  candidate/repair/delivery checkpoints. `observability` is derived, redacted and passive: exporter failure
  cannot mutate state or bypass a policy or quality gate.

The complete allowed imports and contract inventory for this path are machine-checked in
`specs/002-real-local-execution/architecture.yaml`; its threat model and evaluation plan are pre-merge
design gates for the corresponding implementation issues.

### 3.3 Verification plane

Verification has four independent gates:

```text
1. deterministic checks
2. independent engineering review
3. verification pack or evaluator
4. SHA and evidence consistency
```

The candidate revision is immutable after admission. Review, checks and evidence reference the same `candidate_revision`.

### 3.4 Skill and research plane

```text
human resources -> Resource2Skill -> seed skill
agent runs       -> SkillLens      -> trajectory pool
trajectory pool  -> SkillOpt       -> candidate skill
candidate skill  -> validation     -> promotion gate
human feedback   -> EvalOpt        -> evaluator version
failures         -> EnvOpt         -> regression benchmark
```

---

## 4. Runtime design patterns

These patterns are part of the Sintera design, implemented independently.

### Task graph and waves

- explicit task IDs
- dependency edges
- ready-task calculation
- bounded worker concurrency
- planner output validation
- failed-task propagation
- review rework attempts

### Leases and recovery

- a task claim creates a durable lease
- heartbeat extends the lease
- stale sessions enter a recoverable state
- the runner is terminated after a grace period
- the task is requeued with a new attempt
- late results from a retired session are ignored
- recovery count is bounded per task and per run

### SHA-pinned delivery

Each run records:

- `base_revision`
- `candidate_revision`
- `skill_version_hash`
- `evaluator_version_hash`
- `benchmark_manifest_hash`
- `trajectory_bundle_hash`

No review or verification result can be reused against another candidate revision.

### Verification packs

Sintera supports versioned evaluator packs with:

- declared commands
- timeout
- required capabilities
- input and output schema
- evidence files
- pack version and content hash

### Event log and projections

The control plane stores append-only events and derives query projections. Mutations are idempotent by event ID or request idempotency key.

### Operator control

The operator can inspect:

- active sessions
- task wait reasons
- lease age
- provider and model
- review attempts
- check failures
- cost and duration
- current skill version

Pause stops new claims. Cancel releases leases and terminates active sessions safely.

### Capability placement

Future runners advertise capabilities such as `linux`, `rust`, `gpu`, `macos` and `verifier`. Tasks declare requirements. Scheduler reports starvation instead of silently waiting.

---

## 5. Domain model

### Run

```text
Run
  id
  brief
  repository_path
  base_revision
  candidate_revision
  worktree_path
  skill_version_id
  evaluator_version_id
  state
  concurrency_limit
  recovery_budget
  created_at
  finished_at
```

### Task

```text
Task
  id
  run_id
  key
  description
  depends_on
  role
  state
  attempt
  lease_id
  claimed_by
  result_id
```

### Agent session

```text
AgentSession
  id
  run_id
  task_id
  role
  provider
  model
  harness
  process_id
  state
  last_heartbeat
  started_at
  ended_at
```

### Lease

```text
Lease
  id
  task_id
  session_id
  generation
  expires_at
  released_at
  release_reason
```

### Skill and experiment

```text
Skill
  id
  name
  current_version_id

SkillVersion
  id
  skill_id
  version
  content_hash
  parent_version_id
  status

Experiment
  id
  skill_id
  baseline_version_id
  candidate_version_id
  dataset_manifest_hash
  seed
  state
```

### Evidence

```text
EvidenceBundle
  id
  run_id
  candidate_revision
  checks
  review
  verification_pack
  trajectory_hash
  created_at
```

---

## 6. Rust workspace

```text
sintera/
  crates/
    domain/
    storage/
    coordinator/
    scheduler/
    recovery/
    worktree/
    runner/
    providers/
    model-gateway/
    openai-provider/
    tools/
    harnesses/
    evaluator/
    delivery/
    observability/
    skills/
    skillopt-adapter/
    skilllens-adapter/
    resource2skill-adapter/
    evalopt-adapter/
    envopt-adapter/
    api/
    cli/
  contracts/
  benchmarks/
  verification-packs/
  migrations/
  tests/
```

The Rust crates own business rules. Python projects are invoked through adapter boundaries and cannot access Rust storage directly.

---

## 7. Contracts

```text
contracts/
  run.v1.json
  task.v1.json
  lease.v1.json
  events.v1.json
  trajectory.v1.json
  skill-manifest.v1.json
  skillopt-input.v1.json
  skillopt-output.v1.json
  evaluator-pack.v1.json
  evaluator-spec.v1.json
  environment-manifest.v1.json
```

All contracts include:

- schema version
- required fields
- producer and consumer
- hash rules
- compatibility policy
- valid and invalid fixtures

Unknown major versions fail closed before a run starts.

---

## 8. SkillOpt and AgentOpt reuse

| Project | Sintera responsibility | Integration |
|---|---|---|
| SkillOpt | optimize reusable text skills | Python process adapter |
| SkillLens | normalize trajectories and extract skills | schema and optional worker |
| Resource2Skill | build seed skills from runbooks and tutorials | ingestion worker |
| EvalOpt | evolve human-aligned evaluators | evaluator service |
| EnvOpt | create regression environments from failures | research worker |
| FreeHand | minimal harness and A/B baseline | Rust provider/harness adapter |

### SkillOpt boundary

Rust stages:

```text
current skill
  -> train trajectories
  -> input manifest
  -> SkillOpt process
  -> candidate skill
  -> independent validation
  -> promotion gate
```

SkillOpt cannot promote its own output. Rust validates output schema, imports the candidate, runs validation and writes the gate decision.

### SkillLens boundary

Provider outputs are normalized into one canonical trajectory schema. SkillLens benchmark-specific environments remain outside the Rust runtime.

### Resource2Skill boundary

Human documentation becomes a provenance-linked seed skill. Every generated section keeps a reference to its source material. Human approval is required before optimization.

### EvalOpt boundary

EvalOpt can improve an evaluator from pairwise preferences. Its output is versioned and tested on held-out preferences. It complements deterministic checks and cannot replace them.

### EnvOpt boundary

EnvOpt proposes environments and regression tasks from failure clusters. Every generated task passes build, review and probe gates before entering a benchmark.

### FreeHand boundary

FreeHand supplies an execution style. Sintera still enforces worktree isolation, command policy, timeout, network policy and credentials policy around it.

---

## 9. Security

Required controls:

- canonical worktree path validation
- symlink and traversal protection
- environment allowlist
- command allowlist for evaluator packs
- default network deny
- secret redaction before trajectory persistence
- separate credentials process or secret manager
- artifact hashes
- append-only audit events
- process timeout and termination
- no optimizer access to credentials or arbitrary repository paths

The security policy applies equally to structured harness and FreeHand harness.

---

## 10. Architecture acceptance

The architecture is considered ready for implementation when:

- every runtime boundary has a versioned contract
- task, lease, recovery, verification, and skill states are explicit
- agent execution is confined to an assigned worktree
- review and verification reference one immutable candidate revision
- SkillOpt runs through an adapter without direct storage access
- evaluator and promotion decisions are independently auditable
- all external processes have timeout, redaction, and failure behavior
- the complete implementation sequence is tracked in [`roadmap.md`](roadmap.md)

The roadmap is the only canonical source for release phases, milestones, dependencies, and exit criteria.
