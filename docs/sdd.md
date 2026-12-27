# Sintera Spec-Driven Development

This process applies to `docs/architecture.md` and `docs/roadmap.md`. Sintera features use independent Rust modules, versioned contracts, and evidence-backed release gates.

## Recommendation

Sintera uses an adapted Spec Kit workflow with four mandatory properties:

- the specification is the source of truth for observable behavior
- APIs and file formats are designed contract-first
- architecture boundaries are declared in a machine-readable manifest
- completion requires an evidence package with tests, security checks, and evaluation results

Prose alone cannot govern a system that combines Rust runtime code, Python adapters, agent execution, and skill optimization. Each of those boundaries needs a verifiable contract.

## 1. Feature artifacts

Every substantial feature receives its own directory.

```text
specs/<feature-id>-<slug>/
  spec.md
  research.md
  data-model.md
  contracts/
    http.yaml
    cli.yaml
    events.json
    trajectory.v1.json
  architecture.yaml
  plan.md
  tasks.md
  checklists/
    requirements.md
    security.md
    evaluation.md
  evidence.md
  decisions/
    ADR-001.md
```

| File | Purpose |
|---|---|
| `spec.md` | user behavior and functional requirements |
| `research.md` | evidence, constraints, and external dependencies |
| `data-model.md` | entities and state transitions |
| `contracts/` | HTTP, CLI, event, and adapter schemas |
| `architecture.yaml` | machine-readable module and runtime boundaries |
| `plan.md` | technical solution and implementation order |
| `tasks.md` | atomic work items traced to requirements |
| `checklists/` | acceptance, security, and evaluation gates |
| `evidence.md` | executed checks and their results |
| `decisions/` | durable architecture decisions |

Small changes may use `spec.md`, `plan.md`, and `tasks.md`. Changes to contracts, storage, sandboxing, providers, or SkillOpt always require the complete artifact set.

## 1.1 Spec Kit project layout and customization

Spec Kit is initialized at the repository root. Its generated project state is
the operational source for the workflow:

```text
.specify/
  memory/
    constitution.md
  templates/
    overrides/
  extensions/
    sintera-sdd/
  extensions.yml
```

The constitution is stored at `.specify/memory/constitution.md` and is created
or updated with `/speckit-constitution`. This file is the only executable
constitution for the repository. This document explains the process and must
not duplicate it as a second constitution.

Sintera uses a combined customization model:

- project-local overrides in `.specify/templates/overrides/` provide the MVP
  changes to Spec Kit templates;
- the `sintera-sdd` preset is the reusable home for stable template and
  methodology changes;
- the `sintera-sdd` extension is the home for commands, validation gates,
  scripts, and lifecycle hooks;
- `.specify/extensions.yml` records enabled extensions and hook configuration.

Project configuration and reviewed extension sources are version controlled.
Catalog caches, registry state, local overrides, credentials, and generated
runtime caches are not committed. Extension versions and source references are
recorded in the bootstrap documentation so a clean checkout can be recreated.

The pinned toolchain and initialization record are in
[`sdd-bootstrap.md`](sdd-bootstrap.md). The `sintera-sdd/` path above is a
reserved future package location and is intentionally absent until the
installation contract is satisfied. T000 installs no reusable extension and
activates no Sintera lifecycle hooks; the active configuration is empty and
project-local overrides remain authoritative.

## 2. Feature lifecycle

```text
constitution
  -> research
  -> specification
  -> architecture manifest
  -> data model and contracts
  -> implementation plan
  -> task graph
  -> contract tests
  -> implementation
  -> verification
  -> evidence package
  -> independent review
  -> merge
```

### Gate 0. Constitution

Create `.specify/memory/constitution.md` with these principles:

- Rust owns the runtime and state machine
- external integrations use versioned contracts
- agents stay inside their assigned worktree
- executors do not make quality decisions
- promotion requires held-out validation
- published artifacts are immutable
- credentials never enter trajectories or optimizer input
- every feature has a rollback or recovery path

Each feature must list the constitution principles it affects.

### Gate 1. Research

`research.md` answers:

- which external projects, providers, or APIs are involved
- which upstream commits and licenses are used
- whether an existing contract can be reused
- how the feature changes the data boundary
- which failure modes are expected
- how success will be measured

Every conclusion needs a source, a decision, and an implementation consequence.

### Gate 2. Specification

`spec.md` describes observable behavior and avoids premature implementation detail.

Required sections:

```markdown
# Feature

## Problem
## Goals
## Non-goals
## User scenarios
## Functional requirements
## Failure and recovery cases
## Security requirements
## Evaluation requirements
## Success criteria
## Assumptions
```

Each requirement receives a stable `FR-xxx` identifier. Success criteria receive `SC-xxx` identifiers.

A requirement is testable when it names the actor, trigger, expected outcome, and failure behavior.

### Gate 3. Architecture manifest

`architecture.yaml` fixes boundaries before implementation begins.

```yaml
schemaVersion: 1
feature: 101-skillopt-adapter
modules:
  - path: crates/skillopt-adapter/
    status: new
    purpose: Run SkillOpt through a versioned process contract
    mayImport:
      - crates/domain/
      - crates/storage/
  - path: crates/domain/
    status: changed
    mayImport: []
  - path: python/skillopt-sidecar/
    status: new
    purpose: Python integration boundary
    mayImport: []
contracts:
  - id: skillopt-input.v1
    kind: file
    status: new
  - id: skillopt-output.v1
    kind: file
    status: new
requirements: [FR-001, FR-002, FR-003]
```

The manifest supports requirement traceability, write-territory planning, forbidden-import checks, undeclared table detection, and parallel work coordination.

### Gate 4. Data model and contracts

Before implementation, define:

- entities
- state transitions
- transaction boundaries
- idempotency rules
- error codes
- API schemas
- event schemas
- adapter input and output

A contract change after implementation starts requires an ADR and migration note.

### Gate 5. Plan

`plan.md` contains:

- selected solution
- changed modules
- implementation order
- compatibility strategy
- migration strategy
- test strategy
- rollout and rollback
- open risks

The plan references the architecture manifest instead of repeating it as prose.

### Gate 6. Tasks

Every task in `tasks.md` has:

- stable ID
- FR and SC references
- input artifacts
- changed paths
- expected output
- tests
- dependencies
- acceptance condition
- owner role

```markdown
- [ ] T3 Implement SkillOpt output validator
  - FR: FR-002, FR-003
  - Paths: crates/skillopt-adapter/, contracts/skillopt-output.v1.json
  - Depends on: T1, T2
  - Tests: malformed JSON, path traversal, unknown schema version
  - Acceptance: invalid output is rejected before candidate import
```

A task without an FR or SC reference does not enter an implementation wave. Mechanical migrations and tooling must reference the technical requirement they support.

## 3. Roles

### Researcher

- studies upstream projects and dependencies
- prepares `research.md`
- records license and commit information
- does not change production code

### Specification author

- defines scenarios and requirements
- removes hidden assumptions
- does not choose implementation details without research evidence

### Architect

- creates `architecture.yaml`
- designs data model and contracts
- records durable decisions
- checks boundaries and ownership

### Implementer

- works only inside assigned paths
- writes tests with implementation
- updates task status and evidence
- does not change contracts without review

### Verifier

- checks spec, plan, tasks, and code consistency
- runs acceptance, security, and integration tests
- writes `evidence.md`
- may reject the feature

### Evaluator

- runs benchmark and held-out validation
- does not edit candidate skills
- requires a recorded baseline

### Skill optimizer

- works only with trajectory and skill artifacts
- proposes candidate changes
- cannot promote, merge, or change evaluator policy

## 4. Test-first and evaluation-first

For Rust code:

```text
contract test
  -> failing test
  -> implementation
  -> unit tests
  -> integration test
  -> evidence
```

For agent and SkillOpt features:

```text
benchmark manifest
  -> baseline run
  -> candidate run
  -> held-out validation
  -> promotion decision
```

| Level | Check |
|---|---|
| Unit | pure functions, policy, state transitions |
| Contract | JSON schemas, HTTP, CLI, events, adapters |
| Integration | coordinator, runner, SQLite, and worktree |
| Security | paths, environment, commands, secrets, permissions |
| Benchmark | task execution and score |
| Evaluation | baseline versus candidate |
| Recovery | timeout, crash, restart, and requeue |
| Architecture | imports, tables, and module boundaries |

## 5. Evidence package

`evidence.md` contains executed checks only.

```markdown
# Evidence

## Build
- command
- result

## Unit and contract tests
- command
- result

## Integration tests
- fixture
- result

## Security checks
- check
- result

## Benchmark
- manifest hash
- baseline score
- candidate score
- validation score

## Artifact hashes
- skill version
- evaluator version
- trajectory bundle

## Known limitations
- item

## Reviewer decision
- verdict
- reviewer
- timestamp
```

SkillOpt evidence must include the baseline, candidate, validation split, seed, optimizer model, and promotion decision.

## 6. Specification changes

After implementation begins, classify every change as one of the following:

- **clarification** — wording changes with no behavior change
- **contract change** — API, schema, or event changes
- **scope change** — new behavior or user scenario
- **architecture change** — boundary, storage, or runtime changes
- **evaluation change** — benchmark, metric, or gate policy changes

A clarification updates `spec.md` with a note in `evidence.md`. Other changes require:

1. update `spec.md`
2. update affected contracts
3. add a decision record
4. recalculate tasks
5. repeat affected gates

Acceptance criteria cannot be changed silently after results are collected.

## 7. Integration-specific requirements

### SkillOpt

Specify input and output contracts, patch and skill-size limits, baseline and validation policy, rejected candidates, subprocess timeout, redaction rules, promotion, and rollback.

### SkillLens

Specify canonical trajectory schema, normalization, privacy filtering, split assignment, deduplication, and extraction method.

### Resource2Skill

Specify source provenance, retrieval index, grounding references, executable asset compatibility, and human approval.

### EvalOpt

Specify preference data boundaries, annotation protocol, disagreement selection, fit/check/confirm splits, held-out agreement, and evaluator rollback.

### EnvOpt

Specify behavior-map schema, generated-environment isolation, build/review/probe gates, GPU requirements, and task acceptance policy.

### FreeHand

Specify harness policy, command and sandbox boundary, context meter, cost and time limits, A/B protocol, and model assumptions.

## 8. Definition of Ready

A feature may enter implementation when:

- problem and non-goals are clear
- FR and SC IDs are stable
- failure cases are described
- architecture manifest is valid
- data model is agreed
- contracts have schemas and examples
- security impact is assessed
- benchmark or acceptance strategy is defined
- plan is split into tasks
- tasks have dependencies and paths
- open questions are resolved or explicitly out of scope

## 9. Definition of Done

A feature is complete when:

- every FR is covered by implementation and tests
- every SC has evidence
- architecture checks report no drift
- unit, contract, and integration tests pass
- security checklist is closed
- benchmark baseline is preserved
- candidate validation is complete
- promotion decision is recorded
- migration and rollback are tested
- documentation is updated
- an independent verifier has issued a verdict

## 10. Team workflow

```text
1. Create feature directory
2. Write spec and non-goals
3. Research external components
4. Write architecture manifest
5. Define data model and contracts
6. Record ADRs
7. Write implementation plan
8. Generate task graph
9. Write contract and failing tests
10. Implement in dependency order
11. Run architecture and security checks
12. Run integration fixture
13. Run benchmark baseline and candidate
14. Write evidence package
15. Run independent review
16. Merge and archive the decision
```
