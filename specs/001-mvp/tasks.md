# Tasks: Sintera MVP

**Feature**: `001-mvp`
**Input**: `spec.md`, `research.md`, `data-model.md`, `architecture.yaml`, `contracts/`, `plan.md`
**Source of process**: `docs/sdd.md`
**Status**: T900 acceptance passed: independent source/artifact verdicts cover all 21 FR and 10 SC; local, clean-export, release, and required PR run 53000783221 checks passed 4/4; final evidence-only head receives its own required run

Every task has stable FR/SC references, exact write territory, dependencies, tests, acceptance, and an
owner role. `[P]` marks disjoint work that can run in parallel after its dependencies complete.
`Evidence: Pending` never means a check passed. Checkboxes are marked only after acceptance is met
and the executed result is recorded in `evidence.md`.

## Phase 1: T000 — Sintera Spec-Driven workflow foundation

- [x] T000.1 Pin and document the Spec Kit development toolchain
  - **FR**: FR-001
  - **SC**: SC-001
  - **Input**: Official Spec Kit v1.5.1 release, source commit, and license
  - **Paths**: `docs/sdd-bootstrap.md`, `pyproject.toml`, `uv.lock`, `.gitignore`
  - **Depends on**: None
  - **Tests**: `specify version` reports 1.5.1; `uv sync --frozen --group sdd` recreates validation tools
  - **Acceptance**: The selected version, source IDs, agent, installer, and clean-checkout commands are
    recorded without a moving dependency reference
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.2 Initialize and verify generated Spec Kit and Claude artifacts
  - **FR**: FR-001
  - **SC**: SC-001
  - **Input**: T000.1 pinned CLI; existing clean tracked documentation
  - **Paths**: `.specify/`, `.claude/skills/`
  - **Depends on**: T000.1
  - **Tests**: `specify init . --integration claude --force --non-interactive --script sh` followed by
    `specify integration status`
  - **Acceptance**: Generated project state is present, integration is `claude`, and no managed file is
    missing or invalid; existing tracked documentation is preserved
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.3 [P] Ratify the Sintera constitution from the resolved Spec Kit scaffold
  - **FR**: FR-001, FR-003
  - **SC**: SC-001, SC-003
  - **Input**: `docs/sdd.md`, `.claude/skills/speckit-constitution/SKILL.md`, resolved constitution template
  - **Paths**: `.specify/memory/constitution.md`
  - **Depends on**: T000.2
  - **Tests**: Inspect all eight principles, ISO dates, semantic version, and absence of unexplained
    placeholders; run `./scripts/validate-sdd`
  - **Acceptance**: Runtime, contracts, worktree/credential security, independent evidence, held-out
    evaluation, recovery, rollback, traceability, and test gates are non-negotiable and reviewable
  - **Owner**: Specification author
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.4 [P] Add and resolve project-local Spec Kit template overrides
  - **FR**: FR-002, FR-003
  - **SC**: SC-001, SC-002, SC-003
  - **Input**: Core Spec Kit templates and Sintera artifact/evidence gates
  - **Paths**: `.specify/templates/overrides/spec-template.md`,
    `.specify/templates/overrides/plan-template.md`,
    `.specify/templates/overrides/tasks-template.md`
  - **Depends on**: T000.2
  - **Tests**: `.specify/scripts/bash/resolve-template.sh <name> --json` for all three overrides
  - **Acceptance**: Spec and plan templates require FR/SC and evidence mapping; every task template
    entry includes FR, SC, inputs, paths, dependencies, tests, acceptance, owner, and evidence
  - **Owner**: Specification author
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.5 [P] Define the future preset/extension security and installation boundary
  - **FR**: FR-001, FR-002
  - **SC**: SC-001, SC-003
  - **Input**: Spec Kit 1.5.1 preset/extension manifests and resolver documentation
  - **Paths**: `docs/sdd-bootstrap.md`, `.specify/extensions.yml`, `.specify/extensions/README.md`,
    `.specify/.gitignore`
  - **Depends on**: T000.2
  - **Tests**: `specify extension list`, `specify preset list`, YAML and required-artifact validation
  - **Acceptance**: `sintera-sdd` responsibilities are separate, `installed` is empty, no Sintera hook
    is active, and future installation requires exact versions, immutable sources, hashes, review, and
    rollback instructions
  - **Owner**: Architect
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.6 Complete the reviewable MVP feature artifact set
  - **FR**: FR-002, FR-003, FR-005, FR-006, FR-007, FR-008, FR-009, FR-010, FR-011, FR-012,
    FR-013, FR-014, FR-015, FR-016, FR-017, FR-018, FR-019, FR-020, FR-021
  - **SC**: SC-003, SC-004, SC-005, SC-006, SC-007, SC-008, SC-009, SC-010
  - **Input**: Architecture, roadmap, SDD process, and original `specs/001-mvp/tasks.md`
  - **Paths**: `specs/001-mvp/spec.md`, `research.md`, `data-model.md`, `plan.md`, `quickstart.md`,
    `evidence.md`, `checklists/`, `tasks.md`
  - **Depends on**: T000.3, T000.4
  - **Tests**: Cross-artifact review and `./scripts/validate-sdd`
  - **Acceptance**: All required sections, state transitions, failure behavior, security, evaluation,
    implementation order, and verification methods are documented; T001+ remains out of T000 scope
  - **Owner**: Specification author
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.7 [P] Define versioned contracts and the architecture manifest
  - **FR**: FR-002, FR-003, FR-004, FR-011, FR-014, FR-015, FR-017
  - **SC**: SC-002, SC-003
  - **Input**: `data-model.md`, ADR-001 boundary, JSON Schema 2020-12, OpenAPI 3.1
  - **Paths**: `specs/001-mvp/contracts/`, `specs/001-mvp/architecture.yaml`,
    `.specify/schemas/architecture-v1.json`, `.specify/schemas/cli-v1.json`
  - **Depends on**: T000.6
  - **Tests**: Schema syntax, valid/invalid examples, OpenAPI and CLI validation, path and import checks
  - **Acceptance**: Every manifest contract exists; every JSON schema accepts valid and rejects invalid
    examples; every declared import and FR/SC reference resolves
  - **Owner**: Architect
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.8 Write negative validator tests before implementing the validator
  - **FR**: FR-002, FR-003, FR-020
  - **SC**: SC-002, SC-003
  - **Input**: Required artifact list, architecture schema, and contract fixtures
  - **Paths**: `tests/test_validate_sdd.py`
  - **Depends on**: T000.6, T000.7
  - **Tests**: Run `uv run --frozen --group sdd python -I -m unittest discover -s tests -v` before
    `scripts/validate_sdd.py` exists and record the expected failure
  - **Acceptance**: Tests cover the valid checkout plus missing artifacts, missing/invalid schemas,
    invalid examples, unknown imports, and FR/SC drift in temporary copies
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.9 Implement the fail-closed SDD validation command
  - **FR**: FR-002, FR-003, FR-020
  - **SC**: SC-001, SC-002, SC-003
  - **Input**: T000.8 failing tests and all feature artifacts
  - **Paths**: `scripts/validate_sdd.py`, `scripts/validate-sdd`
  - **Depends on**: T000.8
  - **Tests**: Full `unittest` suite and direct `./scripts/validate-sdd`
  - **Acceptance**: Valid artifacts pass; every detected error names its path; any missing artifact,
    invalid schema/example, or traceability drift exits nonzero without modifying the checkout
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.10 [P] Record the Rust workspace and adapter decision
  - **FR**: FR-004, FR-007, FR-012, FR-015, FR-017
  - **SC**: SC-003, SC-004, SC-008, SC-009
  - **Input**: `docs/architecture.md`, `architecture.yaml`, data model and adapter contracts
  - **Paths**: `specs/001-mvp/decisions/ADR-001.md`
  - **Depends on**: T000.6, T000.7
  - **Tests**: Compare declared crate ownership and allowed imports with the ADR; validate manifest
  - **Acceptance**: Rust owns state, adapters cannot access storage or credentials directly, and
    alternatives, consequences, migration, and rollback are explicit
  - **Owner**: Architect
  - **Evidence**: Passed; see `evidence.md` T000 verification results

- [x] T000.11 Verify T000 and record executed evidence
  - **FR**: FR-001, FR-002, FR-003, FR-020
  - **SC**: SC-001, SC-002, SC-003
  - **Input**: All T000 outputs and the original T000 acceptance criterion
  - **Paths**: `specs/001-mvp/evidence.md`, `specs/001-mvp/checklists/`, `specs/001-mvp/tasks.md`,
    `README.md`, `docs/sdd.md`
  - **Depends on**: T000.1, T000.2, T000.3, T000.4, T000.5, T000.6, T000.7, T000.8, T000.9, T000.10
  - **Tests**: Validator unit tests, direct validation, integration and template status, diff review
  - **Acceptance**: A clean checkout contains all required SDD artifacts, constitution, overrides, and
    extension boundary; the manifest validates and no T000 decision is undocumented
  - **Owner**: Verifier
  - **Evidence**: Passed; see `evidence.md` T000 verification results

**T000 checkpoint**: Complete. A clean staged checkout contains all required SDD artifacts,
constitution, overrides, and extension boundary; architecture and all T000 checks validate. The
original acceptance is satisfied. T000 does not claim overall MVP completion or an independent final
MVP verdict.

## Phase 2: Foundational workspace and delivery gates

- [x] T001 Create the Rust workspace and compile-only crate smoke tests
  - **FR**: FR-004, FR-020
  - **SC**: SC-004
  - **Input**: ADR-001 and `architecture.yaml`
  - **Paths**: `Cargo.toml`, `Cargo.lock`, `crates/domain/`, `crates/storage/`,
    `crates/coordinator/`, `crates/runner/`, `crates/evaluator/`, `crates/skills/`, `crates/api/`,
    `crates/cli/`, Rust toolchain configuration
  - **Depends on**: T000.11
  - **Tests**: `cargo check --workspace`; one compile-only smoke test per initial crate
  - **Acceptance**: `cargo check --workspace` passes on a clean checkout and the selected stable Rust
    toolchain/MSRV is recorded
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T001 verification results

- [x] T002 Add required pull request CI
  - **FR**: FR-002, FR-020
  - **SC**: SC-002, SC-010
  - **Input**: T001 workspace and T000 validator
  - **Paths**: `.github/workflows/ci.yml`, `tests/test_ci_workflow.py`, `docs/ci.md`,
    `specs/001-mvp/architecture.yaml`, T002 evidence and documentation updates
  - **Depends on**: T001
  - **Tests**: First run workflow regression tests without `.github/workflows/ci.yml` and record the
    expected failure; then run YAML/actionlint and static workflow tests, simulate every aggregate-check
    result combination, execute all local gates, and require a green pull request run. Inspect the `main`
    ruleset for required context `Required PR checks`.
  - **Acceptance**: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features
    --locked -- -D warnings`, `cargo test --workspace --all-features --locked`, and
    `./scripts/validate-sdd` run with locked dependencies and Cargo caches; Python regression tests and
    `uv lock --check` also run. Every non-success Rust/SDD result fails `Required PR checks`, which is
    required on `main`; test results are published as a GitHub check without provider credentials.
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T002 local results, initial failed-gate/merge-block proof,
    and [PR run 52159109088](https://github.com/ai-sintera/sintera/actions/runs/52159109088)

- [x] T003 Add release CI/CD and rollback documentation
  - **FR**: FR-020, FR-021
  - **SC**: SC-010
  - **Input**: T002 required checks and the `x86_64-unknown-linux-gnu` compile-only CLI target
  - **Paths**: `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `scripts/release.py`,
    `release.toml`, `CHANGELOG.md`, `tests/test_release_workflow.py`, `docs/release.md`,
    `specs/001-mvp/architecture.yaml`, T003 specification/research/plan/evidence and checklist updates
  - **Depends on**: T002
  - **Tests**: First run release regression tests without the workflow/helper and record the expected
    failure; then run actionlint and all Python/Rust/SDD gates. Test valid/invalid production and
    rehearsal tags, changelog extraction, deterministic archives, permissions, and publication order.
    Run `cargo publish --workspace --dry-run --locked`; build the same revision twice into empty target
    directories and compare raw/archive SHA-256. Run a unique rehearsal test tag and a second
    `.gate-failure` tag on the pushed commit; inspect both runs and confirm that neither created a
    GitHub release. Verify generated checksums with `sha256sum -c` and inspect the documented rollback
    commands; do not perform a production registry upload or public-release rollback.
  - **Acceptance**: A reusable required-check gate precedes every release job. A production tag matches
    the workspace version and an accepted `main` revision; rehearsal tags cannot publish or receive the
    crates token. Reproducible raw binary, deterministic archive, SHA-256 manifest, full source
    revision, and versioned changelog notes are uploaded to a private draft only after all checks and
    reproducibility pass. Locked workspace crates publish after that draft and before it becomes
    public; every failure before finalization leaves it private, and finalization is conditional on
    crates success. Rollback/draft/partial-registry recovery is documented and no existing tag, release,
    or asset is overwritten.
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T003 local results, [successful rehearsal run
    52162739686](https://github.com/ai-sintera/sintera/actions/runs/52162739686), intentional
    [failed-gate run 52162739728](https://github.com/ai-sintera/sintera/actions/runs/52162739728),
    and PR #22 checks

## Phase 3: User Story 1 — Deliver a verified repository change (P1)

**Independent Test**: `sintera run --repository <fixture> --brief <brief> --wait` with a deterministic
provider produces a candidate, canonical trajectory, independent checks/review, and matching evidence.

- [x] T010 Implement domain entities, transitions, transactions, and error codes
  - **FR**: FR-005, FR-006, FR-008
  - **SC**: SC-004, SC-005
  - **Input**: `data-model.md`, run/task/lease/event contracts
  - **Paths**: `crates/domain/`, `crates/storage/`, `migrations/`, domain/storage tests
  - **Depends on**: T001, T000.11
  - **Constrained fields**: `Run.state`, `Run.candidate_revision`, `Run.finished_at`,
    `Run.concurrency_limit`; `Task.key`, `Task.depends_on`, `Task.state`, `Task.attempt`,
    `Task.lease_id`, `Task.claimed_by`, `Task.result_id`; `AgentSession.state`,
    `AgentSession.generation`, `AgentSession.last_heartbeat`; `Lease.generation`, `Lease.expires_at`,
    `Lease.released_at`, `Lease.release_reason`; event sequence and hash fields from
    `Event.previous_hash` and `Event.event_hash`
  - **Tests**: Every allowed and invalid Run/Task/AgentSession/Lease transition, terminal and
    retryable states, candidate immutability, empty/cyclic/duplicate/unknown-dependency graphs,
    deterministic readiness, claim attempts and recovery budgets, heartbeat/stale-generation rules,
    event/projection rollback, event/request idempotency, restart replay, sequence gaps, and hash
    disagreement
  - **Acceptance**: Run, Task, AgentSession, and Lease rules match the model; invalid transitions return
    stable errors; one event and all of its projection changes commit atomically; duplicate event or
    request identities do not mutate twice; reopened projections equal verified event replay and
    corruption stops replay. Skill and Experiment behavior remains assigned to T040; end-to-end
    SC-004/SC-005 execution and recovery evidence remains assigned to T020/T030
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T010 local and clean-export results. Remote PR CI is recorded
    separately after execution; this task does not claim end-to-end SC-004/SC-005 completion

- [x] T020 Implement isolated local execution and canonical trajectories
  - **FR**: FR-005, FR-006, FR-007, FR-008, FR-014, FR-015
  - **SC**: SC-004, SC-009
  - **Input**: T010 entities, provider/harness boundaries, trajectory contract, and ADR-002
  - **Paths**: T020.1–T020.8 below
  - **Depends on**: T010
  - **Tests**: The complete decomposed contract, isolation, lifetime, harness, orchestration, CLI, and
    verification suites below
  - **Acceptance**: One `sintera execute` command completes the deterministic planner/worker/reviewer
    fixture, leaves the run in `verifying`, confines writes to its worktree, and emits schema-valid
    redacted trajectories. Final independent verification/evidence remains T030.2; full SC-005 remains
    T030.1
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T020 local, clean-export, and PR #25 implementation checks

- [x] T020.1 Finalize additive provider, CLI, and architecture contracts
  - **FR**: FR-005, FR-007, FR-014, FR-015
  - **SC**: SC-004, SC-009
  - **Input**: Issue #9, T010 implementation boundaries, Constitution II/III/IV
  - **Paths**: `specs/001-mvp/contracts/provider-request.v1.json`,
    `specs/001-mvp/contracts/provider-response.v1.json`, `contracts/cli.yaml`, `contracts/README.md`,
    `architecture.yaml`, `decisions/ADR-002.md`, `spec.md`, `research.md`, `plan.md`, `tasks.md`
  - **Depends on**: T010
  - **Tests**: `./scripts/validate-sdd`; valid/invalid provider examples and CLI schema validation
  - **Acceptance**: Exact provider versions, limits, execution-only `execute` semantics, `api -> runner`,
    worktree/redaction rules, and the deferred final-verification boundary are documented before code
  - **Owner**: Architect
  - **Evidence**: Passed local design gate; see `evidence.md` T020 contract and schema results

- [x] T020.2 Write failing execution contract and behavior tests first
  - **FR**: FR-005, FR-006, FR-007, FR-008, FR-014, FR-015
  - **SC**: SC-004, SC-009
  - **Input**: T020.1 contracts and existing public domain/storage APIs
  - **Paths**: `crates/worktree/tests/`, `crates/providers/tests/`, `crates/harnesses/tests/`,
    `crates/runner/tests/`, `crates/cli/tests/`
  - **Depends on**: T020.1
  - **Tests**: Run the new tests before implementations and record unresolved imports or missing behavior;
    cover unknown versions, malformed/oversized output, path/symlink escape, role misuse, timeout,
    heartbeat, redaction, hash mutation, and the fixture CLI
  - **Acceptance**: Each implementation layer has a concrete failing test that cannot pass against the
    T010 checkout; test fixtures require no credential or network
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T020 expected pre-implementation failures and final suites

- [x] T020.3 Implement canonical Git worktrees and guarded writes
  - **FR**: FR-005, FR-007, FR-015
  - **SC**: SC-004, SC-009
  - **Input**: T020.2 worktree tests and full base revision
  - **Paths**: `crates/worktree/`
  - **Depends on**: T020.2
  - **Tests**: Create/verify detached worktree, absolute/parent/symlink escape, guarded new/existing writes,
    deterministic commit, HEAD containment, and explicit cleanup
  - **Acceptance**: Every agent write is relative to the assigned canonical worktree; denied paths return
    `policy_denied`; candidate is a full immutable Git revision
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T020 worktree isolation and T911/T913 regressions

- [x] T020.4 Implement deterministic and bounded process providers
  - **FR**: FR-007, FR-014, FR-015
  - **SC**: SC-004, SC-009
  - **Input**: T020.2 provider tests and provider request/response schemas
  - **Paths**: `crates/providers/`, `Cargo.toml`, `Cargo.lock`
  - **Depends on**: T020.2
  - **Tests**: Deterministic planner/worker/reviewer output, exact version and unknown-field rejection,
    request/response/output limits, cleared environment, nonzero exit, malformed JSON, monotonic timeout,
    whole-process-group termination, and output-reader cleanup
  - **Acceptance**: Provider trait owns no runtime state; the deterministic fixture needs no credentials;
    timed-out or invalid output is never returned as success and all spawned processes are reaped
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T020 provider protocol/lifetime and T912 regression

- [x] T020.5 Implement structured planner, worker, and reviewer harnesses
  - **FR**: FR-005, FR-006, FR-007, FR-014
  - **SC**: SC-004
  - **Input**: T020.2 harness tests and T020.4 provider trait
  - **Paths**: `crates/harnesses/`
  - **Depends on**: T020.4
  - **Tests**: Role-specific request context, planner/worker/reviewer response validation, writes forbidden
    outside worker, review required only for reviewer, and no reviewer transition to `completed`
  - **Acceptance**: One structured flow produces a deterministic plan, declarative worker writes, and
    reviewer data through the versioned provider boundary without owning storage or final acceptance
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T020 structured role contract tests

- [x] T020.6 Implement durable local orchestration and canonical trajectories
  - **FR**: FR-005, FR-006, FR-007, FR-008, FR-014, FR-015
  - **SC**: SC-004, SC-009
  - **Input**: T020.3 worktrees, T020.5 harnesses, T010 Store/ProjectionSet and state transitions
  - **Paths**: `crates/runner/`
  - **Depends on**: T020.3, T020.5
  - **Constrained fields**: `Run.candidate_revision`, `Run.worktree_path`, `Run.finished_at`;
    `Task.attempt`, `Task.lease_id`, `Task.claimed_by`, `Task.result_id`; `AgentSession.generation`,
    `AgentSession.process_id`, `AgentSession.last_heartbeat`; `Lease.generation`, `Lease.expires_at`,
    `Lease.released_at`, `Lease.release_reason`
  - **Tests**: Valid admission/claim/active/heartbeat/renew/result/verification sequence, immutable initial
    worktree and process identities, stable failure codes, canonical redaction counts, artifact hashing,
    schema-shaped serialization, content-hash mutation, and snapshot/replay equality
  - **Acceptance**: Every task has durable lease/session state and a released lease; candidate identity is
    attached only after commit; all three generated trajectories and redacted patch artifacts persist under
    the run artifact root and no raw credential is stored
  - **Owner**: Implementer
  - **Evidence**: Passed; see `evidence.md` T020 durable orchestration, trajectory, and canary tests

- [x] T020.7 Expose the API and execute the one-command CLI fixture
  - **FR**: FR-005, FR-006, FR-007, FR-014, FR-015
  - **SC**: SC-004, SC-009
  - **Input**: T020.6 runner and additive `cli.v1` execute command
  - **Paths**: `crates/api/`, `crates/cli/`, `scripts/validate_local_execution.py`,
    `.github/workflows/ci.yml`, `docs/ci.md`, `specs/001-mvp/quickstart.md`, `README.md`
  - **Depends on**: T020.6
  - **Tests**: CLI usage/exit codes, full-revision run.v1 stdout, one temporary fixture repository from
    `sintera execute ... --wait`, three canonical trajectories, candidate/worktree containment, no
    credentials, and explicit `verifying` rather than `completed`
  - **Acceptance**: The documented command completes the local execution path and prints a schema-valid
    run; every generated trajectory independently passes `trajectory.v1` JSON Schema validation
  - **Owner**: Implementer
  - **Evidence**: Passed locally; see `evidence.md` T020 CLI fixture and generated JSON Schema/hash checks

- [x] T020.8 Verify T020 and record scoped evidence
  - **FR**: FR-005, FR-006, FR-007, FR-008, FR-014, FR-015, FR-020
  - **SC**: SC-004, SC-009
  - **Input**: T020.1–T020.7 implementation and issue #9 acceptance criteria
  - **Paths**: `specs/001-mvp/evidence.md`, `specs/001-mvp/checklists/`, `specs/001-mvp/tasks.md`,
    `specs/001-mvp/spec.md`, `specs/001-mvp/plan.md`
  - **Depends on**: T020.1, T020.2, T020.3, T020.4, T020.5, T020.6, T020.7
  - **Tests**: Full locked Rust format/check/Clippy/test set, Python and SDD gates, release dry run,
    clean staged export, diff review, and final pull request CI
  - **Acceptance**: Every issue #9 criterion has executed evidence; unchecked T030/T040 gates remain
    explicit and no overall MVP or final evidence-bundle completion is claimed
  - **Owner**: Verifier
  - **Evidence**: Passed; see `evidence.md` T020 clean export and PR #25 run 52500943469; evidence-only
    follow-up remains subject to the same required workflow

- [x] T030.0 Finalize recovery, evaluator, and immutable evidence design
  - **FR**: FR-008, FR-009, FR-010, FR-011, FR-012, FR-013
  - **SC**: SC-005, SC-006, SC-007
  - **Input**: Issue #10, T020 execution handoff, Constitution I–IV and VI–VIII
  - **Paths**: `specs/001-mvp/spec.md`, `research.md`, `data-model.md`, `plan.md`, `tasks.md`,
    `architecture.yaml`, `contracts/evidence-bundle.v1.json`, `contracts/README.md`,
    `decisions/ADR-003.md`, `verification-packs/fixture-checks.json`, `scripts/validate_sdd.py`,
    SDD regression tests
  - **Depends on**: T020
  - **Tests**: `./scripts/validate-sdd`; positive/negative evidence examples; manifest architecture and
    FR/SC traceability; pack schema/sync tests
  - **Acceptance**: Resumable recovery, generation/lease integrity, operator control, fixed evaluator
    commands, candidate pinning, write-once/event-anchored evidence, replay, compatibility, and rollback
    are explicit before runtime implementation; existing execute and migration contracts remain stable
  - **Owner**: Architect
  - **Evidence**: Passed design gate; `./scripts/validate-sdd` accepted 14 contracts, architecture, required artifacts, and FR/SC traceability. Semantic pack/source hash and runtime behavior tests intentionally remain T030.2 pre-implementation failures

- [x] T030.2 Implement SHA-pinned independent verification and immutable evidence
  - **FR**: FR-011, FR-012, FR-013, FR-015
  - **SC**: SC-004, SC-006, SC-007, SC-009
  - **Input**: T030.0 design, T020 candidate/trajectory handoff, evaluator-pack and event contracts
  - **Paths**: `crates/evaluator/`, `crates/coordinator/`, `crates/storage/`, `crates/providers/`,
    `crates/api/`, `crates/cli/`, `verification-packs/`, verification/evidence/CLI tests,
    `scripts/validate_local_execution.py`, `scripts/validate_verification.py`
  - **Depends on**: T030.0
  - **Tests**: Expected pre-implementation failure; actual and stale candidate mismatch, rejected review,
    failed check, pack/source hash drift, bounded process failure, missing/malformed artifacts, immutable
    evidence mutation, prepared-file restart, raw-event verification, full hash/decision replay, canary
    scan, and successful/failed `sintera run` exit semantics
  - **Acceptance**: Review, checks, evaluator, recovery references, and evidence pin one candidate; only
    passed deterministic checks plus approved distinct review complete a run; failed gates persist failed
    evidence and block acceptance; replay reproduces every declared hash and terminal decision; execute
    remains in `verifying`
  - **Owner**: Implementer
  - **Evidence**: Passed locally; see `evidence.md` T030 verification, prepared-file recovery, immutability,
    Python schema/event/hash replay, and CLI results. Remote CI passed; see T030.3

**Checkpoint**: US1 has executed local SC-004, SC-006, and SC-007 evidence. T030.2 and T030.1 together
preserve the original T030 scope; final clean-export and required remote checks remain T030.3.

## Phase 4: User Story 2 — Recover interrupted execution (P2)

**Independent Test**: Kill a worker after its durable claim, restart, submit a late result, and verify
bounded requeue with no dangling active lease or stale candidate mutation.

- [x] T030.1 Implement durable recovery and operator control
  - **FR**: FR-008, FR-009, FR-010
  - **SC**: SC-005
  - **Input**: T030.0 design, T020 execution, lease/session states, and recovery budgets
  - **Paths**: `crates/domain/`, `crates/coordinator/`, `crates/runner/`, `crates/storage/`,
    recovery/storage/integration tests
  - **Depends on**: T030.0
  - **Tests**: Expected pre-implementation failure; real killed fixture child before/after heartbeat,
    expired starting/active sessions, coordinator restart at each recovery step, stale heartbeat and late
    result before/after replacement claim, bounded retry exhaustion with persisted failure, pause blocking
    claims, resume reconciliation, cancellation with process reaping, active-lease and dangling-success
    storage rejection, idempotency, and snapshot/replay equality
  - **Acceptance**: Stale sessions are retired before requeue, eligible tasks receive bounded new claims,
    late results are audit-rejected without state mutation, cancellation terminates children and releases
    leases, and no recovered or cancelled task retains an active dangling lease
  - **Owner**: Implementer
  - **Evidence**: Passed locally; see `evidence.md` T030 real killed-child restart, bounded recovery,
    late-generation, pause/resume/cancel, storage guard, and replay results. Remote CI passed; see T030.3

**Checkpoint**: SC-005 recovery evidence passes locally. T040 depends on both T030.1 and T030.2 and remains
pending; no future checklist item is marked complete by T030.

- [x] T030.3 Verify T030 and record executed evidence
  - **FR**: FR-008, FR-009, FR-010, FR-011, FR-012, FR-013, FR-015, FR-020
  - **SC**: SC-004, SC-005, SC-006, SC-007, SC-009
  - **Input**: T030.1 and T030.2 implementations and every issue #10 acceptance criterion
  - **Paths**: `specs/001-mvp/evidence.md`, `specs/001-mvp/checklists/`, `specs/001-mvp/tasks.md`,
    `specs/001-mvp/spec.md`, `specs/001-mvp/plan.md`, `specs/001-mvp/quickstart.md`, `README.md`,
    `docs/ci.md`
  - **Depends on**: T030.1, T030.2
  - **Tests**: Full locked Rust format/check/Clippy/test set, all Python/SDD/workflow/pack-sync gates,
    actual execution and verification helpers, clean staged export and release dry run, diff review,
    scoped Converge, and final pull request CI
  - **Acceptance**: Each issue #10 criterion has executed local evidence and final required remote checks;
    no unrun gate, arbitrary evaluator capability, SkillOpt completion, or independent final MVP verdict
    is claimed
  - **Owner**: Verifier
  - **Evidence**: Passed; see `evidence.md` T030 local, clean-export, scoped Converge/review, and PR #26
    implementation run 52795589970 with all four required checks green. The evidence-only commit is
    validated by the same required workflow at the PR

## Phase 5: User Story 3 — Validate and promote a skill candidate (P3)

**Independent Test**: Evaluate improving and regressed candidates against fixed baseline and held-out
fixtures, then roll back an accepted version and compare exact content hashes.

- [x] T040.1 Implement the immutable Skill Registry
  - **FR**: FR-016
  - **SC**: SC-008
  - **Input**: Skill model and `skill-manifest.v1.json`
  - **Paths**: `crates/domain/`, `crates/skills/`, `crates/storage/`, `crates/runner/`,
    `migrations/0002_skills.sql`, skill registry and migration tests
  - **Depends on**: T030.1, T030.2
  - **Tests**: Content hash integrity, current-version uniqueness, accepted/rejected history, migration
    1->2/reopen, atomic rollback, concurrent compare-current registry mutation, and actual Run identity pinning
  - **Acceptance**: Every run pins a skill version and accepted, rejected, and superseded content stays
    immutable and auditable
  - **Owner**: Implementer
  - **Evidence**: Passed locally; domain 26 tests and storage 34 tests (including migration 1->2,
    immutable history, concurrent compare-current decisions, promotion/rollback) plus six runner
    integration tests prove actual registered skill/evaluator identity pinning

- [x] T040.2 Implement the bounded SkillOpt process adapter
  - **FR**: FR-014, FR-015, FR-017
  - **SC**: SC-008, SC-009
  - **Input**: Redacted trajectory store and SkillOpt input/output contracts
  - **Paths**: `crates/skillopt-adapter/`, `crates/skills/`, adapter fixtures and tests
  - **Depends on**: T040.1
  - **Tests**: Valid candidate, malformed JSON, unknown schema, oversized patch/output, path traversal,
    timeout, secret canary, and recomputed content hash
  - **Acceptance**: Invalid or timed-out output is rejected before import; the external process receives
    only staged redacted inputs and cannot promote or access storage
  - **Owner**: Implementer
  - **Evidence**: Passed locally; nine real-process adapter tests cover valid/no-change, malformed and
    unknown contracts, identity/hash mismatch, input/patch/file/stdout bounds, traversal/symlink rejection,
    process-group timeout, executable pinning, and credential canaries

- [x] T040.3 Implement baseline, held-out evaluation, promotion, and rollback
  - **FR**: FR-012, FR-018, FR-019
  - **SC**: SC-008
  - **Input**: T040.1 registry, `skill-benchmark.v1.json`, `skillopt-evidence.v1.json`, benchmark manifest,
    evaluator pack, fixed seed, and independently recomputed scores
  - **Paths**: `crates/evaluator/`, `crates/skills/`, `crates/storage/`, `benchmarks/`, evaluation tests
    and fixtures
  - **Depends on**: T040.2
  - **Tests**: Improving, regressed, tied, unchanged, missing baseline, insufficient held-out data, and
    rollback fixtures
  - **Acceptance**: Only an independently passing candidate is promotable; rejection leaves current
    skill unchanged and rollback restores the exact previous accepted hash with audit evidence
  - **Owner**: Evaluator
  - **Evidence**: Passed locally; seven end-to-end experiment tests plus `scripts/validate_skillopt.py`
    cover improving, regressed, tied, unchanged, missing baseline, insufficient held-out data,
    malformed/timeout/no-change rejection, exact-hash promotion/rollback, crash resume, and decision replay

- [x] T040.4 Expose operator decisions and verify T040
  - **FR**: FR-016, FR-017, FR-018, FR-019, FR-020
  - **SC**: SC-008, SC-009
  - **Input**: T040.1–T040.3 implementations and every issue #11 acceptance criterion
  - **Paths**: `crates/api/`, `crates/cli/`, `specs/001-mvp/evidence.md`,
    `specs/001-mvp/checklists/`, `specs/001-mvp/quickstart.md`, `README.md`, `docs/ci.md`
  - **Depends on**: T040.3
  - **Tests**: Contracted `skill promote`/`skill rollback` commands, decision replay, full locked Rust
    format/check/Clippy/test set, all Python/SDD gates, clean staged export, scoped Converge, and PR CI
  - **Acceptance**: Each issue #11 criterion has executed local evidence and final required remote checks;
    no upstream SkillOpt installation, production model quality, or independent final MVP verdict is claimed
  - **Owner**: Verifier
  - **Evidence**: Passed locally, in clean export `.t040-verified.CKn3vE`, and on implementation PR #27 run
    52987012541 and on evidence-only run 52988058802 with all four required checks green on both runs

**Checkpoint**: T040 preserves the original SkillOpt scope. SC-008 and SC-009 require executed
adapter and held-out evidence, not static schema validation alone.

## Phase 6: Final verification and review

- [x] T900 Verify all MVP exit criteria and obtain an independent verdict
  - **FR**: FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-009, FR-010,
    FR-011, FR-012, FR-013, FR-014, FR-015, FR-016, FR-017, FR-018, FR-019, FR-020, FR-021
  - **SC**: SC-001, SC-002, SC-003, SC-004, SC-005, SC-006, SC-007, SC-008, SC-009, SC-010
  - **Input**: All completed tasks, checklists, and evidence
  - **Paths**: `specs/001-mvp/evidence.md`, `specs/001-mvp/checklists/`, documentation corrections only
  - **Depends on**: T003, T030.1, T030.2, T040.3, T040.4, T938
  - **Tests**: Clean-machine quickstart, full CI, recovery and hash replay, held-out evaluation, release
    rehearsal, security checklist, and independent artifact review
  - **Acceptance**: Every FR has implementation and tests, every SC has measured evidence, migration
    and rollback are tested, and an independent verifier records a passing verdict
  - **Owner**: Verifier
  - **Evidence**: Passed; independent source/artifact verdicts and PR #28 run 53000783221 with 4/4 required checks green

## Traceability and Verification Matrix

| FR | SC | Tasks | Verification | Evidence |
|---|---|---|---|---|
| FR-001 | SC-001 | T000.1–T000.2, T000.5 | Version, integration status, clean bootstrap | Passed; see `evidence.md` |
| FR-002 | SC-001, SC-002 | T000.6–T000.9 | Required paths and negative validation tests | Passed; see `evidence.md` |
| FR-003 | SC-003 | T000.3–T000.4, T000.6–T000.9 | FR/SC cross-artifact comparison and review | Passed; see `evidence.md` |
| FR-004 | SC-004 | T000.10, T001 | Manifest imports, `cargo check --workspace`, and T020/T030 deterministic fixture | Passed locally through completed run and immutable evidence; see `evidence.md` T030 |
| FR-005 | SC-004 | T010, T020 | Deterministic end-to-end fixture | Passed locally; candidate and final evidence verified by T030 |
| FR-006 | SC-004 | T010, T020, T938 | Cycle, duplicate, dependency, and concurrency tests | Passed locally; T030 requires the complete succeeded graph and replay; T938 rejects over-limit claims and preserves replay |
| FR-007 | SC-004, SC-009 | T020 | Worktree isolation and provider/harness contract tests | Passed locally; see `evidence.md` T020 and T911/T913 |
| FR-008 | SC-005 | T010, T020, T030.1 | Lease generation, heartbeat, restart, and guarded result tests | Passed locally; T030 killed-worker/replacement and storage integrity evidence |
| FR-009 | SC-005 | T030.1 | Killed-worker and restart fixture | Passed locally; no dangling lease and bounded attempts |
| FR-010 | SC-005 | T030.1 | Pause/resume/cancel integration fixture | Passed locally, including real child termination and durable guards |
| FR-011 | SC-006 | T030.2 | Candidate mismatch and stale-result rejection | Passed locally for checks, review, trajectories, evidence, and terminal events |
| FR-012 | SC-006, SC-008 | T030.2, T040.3 | Executor cannot override independent rejection | T030 and T040 independent evaluator/storage rechecks passed locally |
| FR-013 | SC-007 | T030.2 | Immutable evidence and full hash replay | Passed locally; independent Python and Rust replay |
| FR-014 | SC-004, SC-007 | T020, T040.2 | Canonical trajectory schema and replay tests | T020/T030 evidence and T040 staged trajectory/hash/count and crash-resume checks passed locally |
| FR-015 | SC-009 | T020, T040.2 | Credential canary and denied-path tests | T020/T030 canaries plus T040 decoded-secret, mount/network, storage/path isolation checks passed locally |
| FR-016 | SC-008 | T040.1 | Immutable version and current-pointer tests | Passed locally; migration, immutable lineage, current uniqueness, concurrent promotion, and ordered replay |
| FR-017 | SC-008 | T040.2 | Malformed, unknown, oversized, traversal, and timeout fixtures | Passed locally, including bubblewrap mount/network isolation, decoded secrets, and FIFO rejection |
| FR-018 | SC-008 | T040.3 | Baseline and held-out improving/regressed fixtures | Passed locally and in independent Python runtime oracle; all eight modes pass |
| FR-019 | SC-008 | T040.3 | Exact-hash rollback fixture | Passed locally and in independent runtime oracle; stale repeated promotion fails safely |
| FR-020 | SC-002, SC-010 | T000.9, T001, T002, T003, T938, T900 | Required local, workspace, PR, and release gate results | Passed locally, in clean export, and on PR #28 run 53000783221 with 4/4 checks green |
| FR-021 | SC-010 | T003 | Repeated source build, checksum comparison, failed-gate rehearsal | Passed; binary SHA-256 matched within and across both remote rehearsals; no rehearsal release exists |

## Dependencies and parallel opportunities

```text
T000.1 -> T000.2 -> T000.3/T000.4/T000.5
T000.3 + T000.4 -> T000.6 -> T000.7 -> T000.8 -> T000.9
T000.6 + T000.7 -> T000.10
all T000 subtasks -> T000.11 -> T001 -> T002 -> T003
T001 -> T010 -> T020 -> T030.0 -> T030.1 + T030.2
T030.1 + T030.2 -> T030.3
T030.1 + T030.2 -> T040.1 -> T040.2 -> T040.3 -> T040.4
T003 + T030.1 + T030.2 + T040.3 + T040.4 + T938 -> T900
```

T000.3, T000.4, and T000.5 have disjoint primary paths after initialization. T000.7 and T000.10 are
logically parallel after design but both review the same manifest, so they are sequential in this
single-session implementation. T030.1 and T030.2 may proceed in parallel only with explicit ownership
of shared coordinator/storage paths; otherwise implement sequentially. No child session is required
by this plan.

## Phase 7: Convergence

- [x] T901 Validate every stored projection transition against the prior durable state before commit per Constitution I (contradicts)
- [x] T902 Verify the complete event chain and mirrored SQLite metadata before append and replay per data-model.md Event and projection (contradicts)
- [x] T903 Serialize concurrent idempotent appends and return the accepted event per plan: transaction idempotency (partial)
- [x] T904 Reject unsupported projection versions and unknown persisted fields per Constitution II (partial)
- [x] T905 Enforce single-run graph membership and guarded task success per FR-005 and FR-006 (partial)
- [x] T906 Refuse unsupported database versions before persistent journal changes per plan: migration strategy (partial)
- [x] T907 Match Task lease/session identities to their projected Lease and AgentSession per FR-008 (partial)
- [x] T908 Validate atomic dependency releases independently of projection vector order per FR-006 (partial)
- [x] T909 Return accepted idempotent results before validating replacement payloads per plan: transaction idempotency (partial)
- [x] T910 Package versioned crate dependencies and the SQL migration without breaking release dry runs per FR-020 (partial)

## Phase 8: Convergence

- [x] T911 CRITICAL Reject `.git` and gitdir-redirection components before every worktree write or commit per Constitution III and FR-007 (contradicts)
- [x] T912 CRITICAL Terminate surviving provider descendants before joining output readers after leader exit per Constitution VI and T020.4 (partial)
- [x] T913 CRITICAL Prove canonical root containment before creating worktree or artifact directories per Constitution III and FR-007 (contradicts)
- [x] T914 CRITICAL Reject credential-bearing canonical paths before persistence or CLI logging per Constitution III and FR-015 (partial)

## Phase 9: Convergence

- [x] T915 CRITICAL Require candidate-pinned passed checks and approved review in the terminal evidence event before persisting Run.completed per Constitution IV and FR-011–FR-013 (contradicts)
- [x] T916 Reject task activation and session heartbeat while a Run is cancelling or terminal at the durable storage boundary per FR-010 (partial)
- [x] T917 Require same-event task success when persisting AgentSession.completed so completion cannot dangle without its result and lease cleanup per FR-008 and data-model.md Submit result (partial)
- [x] T918 Reject explicit-null trajectory tool_call_id at the independent evidence parser per trajectory.v1 and FR-011/FR-013 (partial)

## Phase 10: Convergence

- [x] T919 Reconcile and terminate every sibling session and lease before committing recovery-budget exhaustion as Run.failed per FR-009 and Constitution VI (partial)
- [x] T920 Reject lease-only renewal while a Run is cancelling or terminal to complete the T916 durable heartbeat guard per FR-010 (partial)
- [x] T921 Reject unknown fields in evaluator identity during evidence deserialization and replay per evidence-bundle.v1 and FR-013 (partial)

## Phase 11: Convergence

- [x] T922 CRITICAL Enforce kernel filesystem/network isolation for SkillOpt processes per Constitution III, FR-017, and SC-009 (contradicts)
- [x] T923 CRITICAL Scan decoded baseline, trajectory, and output strings for escaped secrets before launch/import per Constitution III, FR-015, and SC-009 (partial)
- [x] T924 Require regular non-following output files and nonblocking bounded reads per FR-017 and Constitution VI (partial)
- [x] T925 Record rejection against a superseded baseline without changing the unrelated current version per FR-016, FR-018, and Constitution V (partial)
- [x] T926 Resume failed validating experiments into rejection after a crash per FR-018, Constitution VI, and ADR-004 (partial)
- [x] T927 Resolve the existing current accepted fixture baseline on repeated local runs per FR-016 and ADR-004 (contradicts)
- [x] T928 Reject stale repeated promotion after rollback instead of reporting a superseded target as current per FR-018, FR-019, and cli.v1 (contradicts)
- [x] T929 Bind held-out manifest hashes, training bundle hashes, and trajectory counts to actual staged data per FR-018, Constitution V, and skill-benchmark.v1 (partial)
- [x] T930 Protect and cross-check immutable lineage metadata and replay ordered registry decisions per FR-016 and ADR-004 (partial)
- [x] T931 Align semver label validation and required benchmark training trajectory count with published contracts per Constitution II, FR-016, and FR-018 (contradicts)
- [x] T932 Make training.trajectory_count required in the benchmark contract to match Rust deserialization per Constitution II and skill-benchmark.v1 (contradicts)

## Phase 12: Convergence

- [x] T933 CRITICAL Mount only read-only training inputs and a separate writable output directory, never registry storage or the whole staging root, per Constitution III, FR-015, and FR-017 (contradicts)
- [x] T934 Allow valid resumed Optimizing -> Validating transitions with accepted or superseded lineage baselines per FR-016, FR-018, and ADR-004 (partial)

## Phase 13: Convergence

- [x] T935 CRITICAL Reject symlinked mount components and recheck canonical training/output overlap and sensitive targets per Constitution III, FR-015, FR-017, and T933 (contradicts)

## Phase 14: Convergence

- [x] T936 CRITICAL Require empty output directories and pass private read-only training bytes rather than hard-linkable source mounts per Constitution III, FR-015, FR-017, and T935 (contradicts)

## Phase 15: Convergence

- [x] T937 Preserve the original training bundle root in private data-mount destinations per FR-017 and T936 (partial)

## Phase 16: Convergence

- [x] T938 Enforce Run.concurrency_limit across active leased/running task claims and add over-limit rejection and capacity-release regressions per FR-006 (partial)
