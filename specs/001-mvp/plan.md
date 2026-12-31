# Implementation Plan: Sintera MVP

**Branch**: `verify/t900-mvp-exit` | **Date**: 2026-12-31 | **Spec**: [spec.md](./spec.md)

## Summary

Bootstrap an adapted Spec Kit workflow and define the complete MVP contract set, then implement the
local Rust runtime in dependency order: workspace and CI, domain and execution, recovery and
verification, and finally held-out SkillOpt promotion. T000 delivered workflow, design, validation
tooling, and their executed evidence. T001 added the eight initial compile-only crate boundaries and a
pinned stable Rust toolchain/MSRV. T002 adds deterministic pull request checks that need no provider
credentials, publishes the cargo test report as a GitHub check, and makes the aggregate
`Required PR checks` context mandatory on `main`; it adds no runtime behavior. T003 reuses those exact
checks for tags, builds the compile-only CLI twice from one immutable revision, compares binary and
archive SHA-256 values, and publishes a draft GitHub release plus crates only after every gate passes.
Rehearsal tags never receive registry credentials or create a release. T010 implements the existing
versioned domain model without changing its JSON contracts: pure deterministic state transitions and
stable errors, dependency-graph validation, and immutable event envelopes in `domain`; SQLite WAL
migrations, atomic event/projection transactions, request idempotency, and verified restart replay in
`storage`. It does not add agent execution, provider adapters, scheduling loops, recovery workers, or
promotion policy.

T020 adds the first isolated local execution path without claiming T030.2 verification. Three declared
crates implement canonical Git worktrees, versioned deterministic/process providers, and structured
planner/worker/reviewer harnesses. The runner persists claim/session/lease transitions and heartbeats,
applies only validated relative writes, commits one candidate, redacts provider text, and writes hashed
`trajectory.v1` artifacts. The additive `sintera execute ... --wait` command returns the `verifying`
run projection; it neither completes final verification nor changes existing `sintera run` semantics.
ADR-002 records this boundary, the new provider contracts, and the explicit `api -> runner` dependency.

T030 adds the missing recovery and final verification gates without changing migration version 1 or the
execution-only `execute` behavior. The coordinator reconciles expired leases through resumable durable
stale/retire/retry/ready events, rejects late generations with audit-only events, and implements pause,
resume, and child-terminating cancellation. Storage validates current-generation successful completion
and same-event lease cleanup. The evaluator independently replays trajectory/artifact hashes and review,
runs the content-pinned built-in fixture pack through the existing bounded process implementation, and
writes one immutable `evidence-bundle.v1` document. The coordinator embeds that identical bundle in the
terminal event; only passing checks and an approved distinct review permit `completed`. ADR-003 declares
the new `coordinator -> evaluator` and `evaluator -> providers` edges and the additive evidence contract.

T040 implements the immutable skill registry and the already-declared SkillOpt boundary. Migration 2 adds
skill, version, experiment, and append-only decision projections without changing run events. A bounded
process adapter stages redacted inputs, verifies exact schema and executable identity, and never imports
invalid output. Landlock and seccomp network denial restrict the optimizer to private training data and
runtime execution files. A new benchmark manifest and independent evaluator recompute training/held-out scores;
optimizer metrics are never authoritative. Atomic compare-and-swap promotion, exact-hash rollback, run
version pinning, and the contracted API/CLI commands complete the path. ADR-004 records the dependency,
storage, evidence, recovery, and compatibility decisions.

T938 closes the independent T900 source review's FR-006 blocker. Coordinator rejects new claims above the
configured active-task limit without changing existing idempotent results; storage rechecks the resulting
capacity inside the same immediate transaction after established identity/transition checks. Over-limit
attempts return `policy_denied` without an event or projection mutation, while completion and recovery release
capacity. T900 then repeats the full local and clean-export gates, release rehearsal, security/evaluation
checklists, and independent source verdict before required PR CI. Production provider, registry, public-release,
and model-quality non-goals remain unchanged.

## Technical Context

**Language/Version**: Python 3.11+ for SDD validation; Rust 1.101.0 stable for the T001 workspace,
with `rust-version = "1.101.0"` recording the MSRV and `rust-toolchain.toml` selecting the identical
toolchain
**Primary Dependencies**: Spec Kit 1.5.1 at source commit
`76b80b5f439b7413978c2b28c752a09f92918b3e`; locked PyYAML 6.0.5, jsonschema 4.26.0, and
openapi-spec-validator 0.7.2 for validation. T001 has no third-party Rust crate dependencies. T002
pins actions/checkout 7.0.1, actions/github-script 9.0.0, astral-sh/setup-uv 10.4.2, and
Swatinem/rust-cache 2.9.3 by full source commit; uv 0.13.15 and Python 3.11.14 are selected explicitly.
T003 adds no Action or Rust package dependency. Python 3.11+ standard-library `tomllib`, `hashlib`,
`tarfile`, and `gzip` implement release metadata and deterministic packaging; the already pinned
`actions/github-script` 9.0.0 performs draft/final release API calls. T010 pins serde 1.0.230,
serde_json 1.0.157, time 0.3.55, sha2 0.10.9, and rusqlite 0.44.0 with bundled SQLite; exact transitive
versions and checksums live in Cargo.lock and their licenses/compatibility are recorded in research.md.
T020 reuses those exact serialization, time, and hashing crates and declares the already locked libc
0.2.192 (MIT OR Apache-2.0) directly for Unix process-group termination. It adds no async runtime,
network stack, CLI parser, or JSON Schema runtime dependency.
T030 adds no third-party package or version. Coordinator/evaluator declare only existing workspace crates
and the already locked serde, serde_json, time, and sha2 dependencies; the generic bounded command
primitive reuses the provider crate's existing libc process-group boundary.
T040 adds no third-party Rust crate, Action, Python package, or upstream SkillOpt distribution. Registry,
adapter, evaluation, and CLI composition reuse the locked serde, serde_json, time, sha2, rusqlite, and libc
stack; the new optimizer executable is a committed deterministic fixture. Linux Landlock and seccomp provide
filesystem/network isolation through the existing libc boundary without another runtime dependency.
**Storage**: Versioned Markdown, YAML, TOML, and JSON in T000/T003; GitHub check output for the captured
cargo test log in T002; immutable GitHub release assets and crates.io packages after T003 publication;
planned SQLite WAL plus artifact filesystem for runtime tasks; T010 introduces migration version 1 for
events, run/task/session/lease projections, and per-run request idempotency. T030 keeps that schema,
adds verified raw-event export, and stores candidate-pinned immutable evidence as a filesystem artifact
whose identical JSON value is embedded in the terminal event. T040 adds migration version 2 for immutable
skill versions, experiments, current pointers, and append-only content-hashed decisions while preserving
all migration-version-1 tables and event replay
**Testing**: Python `unittest`, JSON Schema and OpenAPI validation, template resolution checks; T001
`cargo check --workspace --locked` plus eight compile-only smoke tests; T002 static workflow regression
tests, aggregate-result simulations, actionlint, local Rust/SDD commands, and an actual pull request
run; T003 pure metadata/archive tests, actionlint, local and remote test-tag rebuilds with SHA-256
comparison, a remote injected-gate failure, crates dry-run packaging, and publication/rollback document
review; later Rust contract, integration, recovery, security, and evaluation fixtures
**Target Platform**: Local Linux development and CI; T003 releases `x86_64-unknown-linux-gnu` only
**Project Type**: Spec-driven local agent runtime and CLI
**Performance Goals**: No runtime throughput target in T000; bounded process and recovery behavior is
mandatory in later tasks
**Constraints**: No provider credentials for deterministic tests, no direct external storage access,
no undocumented contract changes, and no success claims for unexecuted checks
**Scale/Scope**: One local coordinator, one fixture repository run, bounded recovery, immutable
verification, and one SkillOpt experiment path

## Constitution Check

| Principle | Affected | Compliance evidence |
|---|---|---|
| I. Rust owns runtime and state | Yes | ADR-001 and `architecture.yaml`; no non-Rust state owner |
| II. Contracts precede integration | Yes | Versioned schemas and examples precede adapter implementation |
| III. Execution and credentials stay isolated | Yes | Security requirements, adapter boundaries, and redaction fields |
| IV. Independent verification produces evidence | Yes | Candidate pinning, evidence schema boundary, and verifier-owned checks |
| V. Evaluation gates promotion | Yes | Baseline, seed, held-out manifest, and independent decision requirements |
| VI. Recovery and rollback are designed up front | Yes | State models, bounded retries, cancellation, and rollback tasks |
| VII. Requirements and success criteria are traceable | Yes | FR/SC lists in spec, manifest, tasks, and validator |
| VIII. Tests and architecture checks precede acceptance | Yes | Negative validator tests and later test-first task dependencies |

**Gate result**: Pass for the T000 design, T001 compile-only implementation, T002 delivery-gate design,
and T003 release design. The crate layout follows ADR-001 without introducing adapters, state mutation,
contracts, credentials, or runtime behavior. T002 applies principles IV, VII, and VIII by testing the
workflow before adding it, recording local and remote evidence separately, and failing the aggregate
gate for every non-success dependency. T003 additionally applies principles III, IV, VI, and VIII:
release tests precede the workflow, quality checks and builds receive no registry secret, public
artifacts pin one source revision and hashes, and a failed gate or a rollback leaves the previous
accepted release active. Its token is scoped to content read/check reporting during quality and content
write only in the tag release job; the crates token exists only in the production preflight/publish
steps. Runtime principles remain designed but their runtime evidence is pending and cannot be claimed by
T001–T003.

T010 passes the design gate for its four-entity scope. Domain methods own every documented transition,
storage alone owns SQLite, no JSON contract changes or adapter paths were introduced, and migration,
rollback, corruption, and idempotency behavior is explicit. Its evidence is limited to executed domain,
transaction, replay, and regression checks; it does not claim the end-to-end SC-004/SC-005 fixtures or
the independent final MVP verdict.

T020 passes the same gate by construction before implementation: its three execution crates and
`api -> runner` edge are declared, provider request/response contracts have valid and invalid examples,
and ADR-002 separates execution from final verification. Rust alone applies guarded worktree writes and
persists state; provider output is untrusted, redacted, bounded, and normalized before artifact storage.
Timeout, process-group kill, lease heartbeat, failure, rollback, and explicit non-goals are covered by the
T020 tests below. No executor self-approval or final SC-004 evidence-bundle claim is permitted.

T030 passes the design gate under principles I–IV and VI–VIII. Rust coordinator/storage own every state
mutation, the new evidence schema and architecture edges precede implementation, and fixed evaluator
commands inherit the existing isolation/lifetime controls. A distinct reviewer plus deterministic checks
gate coordinator-owned completion; failed evidence remains auditable. Recovery is bounded and resumable,
late generations fail closed, no database rewrite is needed, and rollback preserves events, candidates,
and evidence. Test-first recovery, mismatch, immutability, replay, and CLI gates are mandatory before
acceptance. No constitution exception is requested.

T040 passes the design gate under principles I–VIII. Domain/storage own every registry mutation, exact
contracts and ADR-004 precede implementation, and the external optimizer receives only bounded staged
input with no credential environment or state authority. Independent evaluation embeds its versioned
benchmark and is rechecked by the durable promotion boundary. Migration/concurrency recovery, timeout,
rejection, exact-hash rollback, test-first fixtures, and executed evidence are mandatory. No production
optimizer, model quality, or final independent MVP verdict is claimed.

## Research and Design Artifacts

- [Research](research.md): sources, versions, licenses, decisions, data boundaries, and failures.
- [Data model](data-model.md): entities, state transitions, transactions, idempotency, and errors.
- [Architecture manifest](architecture.yaml): authoritative module imports, runtime paths, contracts,
  and FR/SC coverage.
- [Contracts](contracts/): JSON Schema 2020-12, OpenAPI 3.1, and CLI manifests.
- [ADR-001](decisions/ADR-001.md): Rust ownership and adapter boundaries.
- [ADR-002](decisions/ADR-002.md): T020 execution-only CLI, provider contracts, and composition boundary.
- [ADR-003](decisions/ADR-003.md): T030 recovery, evaluator composition, and immutable evidence.
- [ADR-004](decisions/ADR-004.md): T040 registry migration, bounded SkillOpt adapter, independent benchmark
  evaluation, reproducible decisions, and exact-hash rollback.
- [Quickstart](quickstart.md): clean-checkout T000 bootstrap and validation.

## Project Structure

```text
.specify/
  memory/constitution.md
  templates/overrides/{spec,plan,tasks}-template.md
  schemas/{architecture,cli}-v1.json
  extensions.yml
.claude/skills/speckit-*/
.github/workflows/ci.yml    # T002/T003 reusable required Rust/SDD gates and aggregate result
.github/workflows/release.yml # T003 tagged reproducible build and gated publication
docs/{sdd-bootstrap,sdd,ci,release}.md
scripts/{validate-sdd,validate_sdd.py,validate_local_execution.py,validate_verification.py,validate_skillopt.py,release.py}
tests/{test_validate_sdd,test_ci_workflow,test_release_workflow}.py
release.toml                 # CLI package, binary, target, and tag policy
CHANGELOG.md                 # versioned release notes source
specs/001-mvp/
  spec.md
  research.md
  data-model.md
  architecture.yaml
  plan.md
  tasks.md
  evidence.md
  quickstart.md
  contracts/
  checklists/
  decisions/
crates/
  domain/             # T010 entities, graph rules, transitions, errors, and event hashing
  storage/            # T010 SQLite transactions, idempotency, projections, and replay
  coordinator/        # T030 durable recovery, operator control, and final gate composition
  runner/             # T020 durable local orchestration and trajectory capture
  worktree/           # T020 canonical Git worktree lifecycle and guarded writes
  providers/          # T020 adapters plus T030 reusable bounded command lifetime
  harnesses/          # T020 structured planner, worker, and reviewer roles
  evaluator/          # T030 run verification plus T040 independent skill evaluation
  skills/             # T040 immutable registry and experiment composition
  skillopt-adapter/   # T040 bounded staged process adapter and deterministic fixture
  api/                # T001 library boundary plus T040 skill application commands
  cli/                # T001 binary boundary; operator commands in later tasks
migrations/0001_initial.sql # canonical T010 event/projection/idempotency schema
migrations/0002_skills.sql  # canonical T040 immutable registry and decision schema
crates/storage/src/initial_migration.sql # package-local copy checked byte-for-byte by Python regression
crates/storage/src/skill_migration.sql # packaged migration-2 copy checked byte-for-byte
verification-packs/fixture-checks.json # canonical T030 pack manifest; packaged copy is sync-tested
benchmarks/skill-fixture.json       # canonical T040 training/held-out deterministic evaluation manifest
Cargo.toml              # workspace members, edition 2024, resolver 3, and Rust 1.101.0 MSRV
Cargo.lock              # locked workspace and third-party Rust dependencies
rust-toolchain.toml     # stable Rust 1.101.0 with rustfmt and clippy
```

**Structure Decision**: The repository root owns shared Spec Kit state and validation. The complete
MVP design remains under `specs/001-mvp/`. Rust crate ownership follows the manifest rather than a
second prose dependency list.

## Implementation Order

1. Pin and run Spec Kit, establish the constitution, and install local template overrides.
2. Specify behavior, research dependencies, define data and contracts, and record ADR-001.
3. Write validator negative tests and observe their failure before the validator exists.
4. Implement the locked validator and shell command; validate artifact and contract failures.
5. Complete T000 checklists and evidence, review cross-artifact consistency, and publish the change.
6. T001 creates the eight declared crates with no runtime behavior, adds one compile-only unit smoke
   test to each crate, and runs workspace check/test plus existing SDD validation.
7. T002 first adds workflow regression tests, then implements the Rust/SDD jobs, caching, test-report
   check, and fail-closed aggregate. Document local reproduction, publish a pull request, require its
   aggregate context on `main`, and record actual remote results. T003 exposes the same workflow through
   `workflow_call`; its tag workflow calls those checks, validates tag/version/revision/changelog,
   dry-runs all workspace crate packages, builds twice into empty target directories, and compares raw
   binary and deterministic archive hashes. A rehearsal tag and a `.gate-failure` rehearsal tag prove
   both paths without credentials or public artifacts. Production publication creates a draft release,
   uploads its checksum/revision/notes/assets, publishes the locked workspace crates without another
   verification build, then marks the draft public. Record local and remote evidence independently.
8. Implement T010 test-first in three layers: pure Run/Task/AgentSession/Lease transitions;
   deterministic graph admission and wait reasons; then migration-backed event/projection
   transactions, idempotent replay, and corruption rejection. Keep Skill/Experiment rules in T040,
   coordinator scheduling, T020 agent execution, and T030 recovery orchestration out of this task.
   Implement T020 test-first after its additive contracts and ADR-002 pass validation: worktree path and
   symlink rejection; provider decoding/limits and descendant-killing timeout; structured role validation;
   durable claim/heartbeat/result transitions; then candidate normalization and the synchronous CLI fixture.
   Finalize trajectories only after the worker commit supplies immutable candidate identity. Stop in
   `verifying`; implement T030.1 recovery and T030.2 final verification/evidence afterward in dependency
   order.
9. Implement T030 test-first: validate ADR-003/evidence/pack artifacts; reproduce storage's missing
   current-generation and lease-cleanup guards; test killed-worker restart, bounded requeue, late-result
   audit, and pause/resume/cancel before coordinator implementation. Then test candidate mismatch, failed
   check/review blocking, evidence immutability, prepared-file recovery, and full hash replay before the
   evaluator/final gate. Compose `sintera run` only after both library paths pass; preserve `execute`.
10. Implement T040 test-first in dependency order: migration-2 domain/registry and concurrent pointer
    fixtures; then exact adapter schema/path/input/output/lifetime tests; then independent benchmark
    evaluation, rejection, promotion, and rollback. Pin actual local runs to their registered baseline,
    expose only the contracted API/CLI decisions, and keep optimizer self-reported metrics out of gates.
11. Execute the complete T040 fixture matrix and decision replay, update checklists/evidence and
    quickstart, run all locked Rust/SDD gates plus clean-export packaging, and obtain final PR CI before
    considering T900. Do not claim an upstream SkillOpt installation or independent final MVP verdict.
12. Converge the independent T900 FR-006 finding as T938: reproduce over-limit claims before implementation,
    enforce capacity in coordinator and durable storage without changing contracts, verify idempotency,
    recovery/completion release, rollback, and replay, then rerun the complete local gate set.
13. Resume T900 from the remediated immutable source. Repeat clean-checkout bootstrap, all runtime oracles,
    packaging, release hashes and failed-gate evidence, and the independent artifact review. Record delivery
    CI separately and mark T900 complete only after the required aggregate check passes.

## Compatibility and Migration

T000 introduces new files and does not alter existing runtime behavior because no runtime exists.
Existing `docs/` and the original MVP task sequence are preserved and expanded. JSON contracts start
at `1.0`; unknown versions must be rejected by later consumers. No data migration is needed.

T001 likewise creates no storage, data migration, public runtime command, or contract change. The new
binary target only proves that the `sintera-cli` package compiles; it exposes no operator command.
Rollback removes the workspace files and crate directories together while retaining the T000 design
and contracts for a later retry.

T002 adds CI and documentation only. It changes no runtime API, storage, contract, migration, or crate
boundary. Its rollout also changes repository enforcement by requiring `Required PR checks` on `main`.
Rollback must revert the workflow and documentation and remove or replace that ruleset context in the
same reviewed operation; removing only the YAML while leaving the required context would intentionally
block merges, while removing only enforcement would weaken FR-020.

T003 adds release automation, metadata, and packaging only; it does not change the CLI behavior or its
version. Reusable CI remains backward-compatible with pull requests and suppresses the custom PR report
for `workflow_call`. Production tags must exactly equal `v<workspace version>` and identify a commit
reachable from `origin/main`; only `v<version>-rehearsal.<positive integer>[.gate-failure]` tags may run
from a review branch. Existing tags/releases are never overwritten. Rollback does not rewrite or delete
published artifacts: demote the faulty GitHub release, restore the previous release as latest, verify
its recorded SHA-256, and yank only the faulty crate versions. Published crate downloads already in use
cannot be recalled. The detailed operator procedure and draft/public failure recovery live in
`docs/release.md`.

Rolling back T000 removes the workflow and validation additions together. Once later tasks depend on
them, rollback requires reverting dependent changes or retaining the schemas until those dependents
are removed. Published artifacts are never mutated to make a rollback appear compatible.

T010 adds the first runtime database at migration version 1. Opening storage applies the checked-in
migration once and refuses a newer unknown user version. Existing JSON contracts and their `1.0`
version remain unchanged. Event and projection writes are atomic, repeated event/request identities
return the original event, and replay never silently repairs gaps or hash disagreement. Rollback closes
the database and reverts the domain, storage, migration, dependency, and evidence changes together;
before any real MVP data exists this removes the local database. Once event data exists, reverting code
does not delete or rewrite it: restore the previous code only with a compatible migration or an
explicit backup/recovery procedure, preserving the hash-chained log for audit.

T020 adds two provider JSON contracts and one execution-only CLI command without changing existing
contract versions or `run` semantics. It uses migration version 1 unchanged and stores canonical
trajectories as run-scoped filesystem artifacts. Existing databases open without data migration. A
provider unknown version, malformed response, excessive output, timeout, path escape, or reviewer misuse
fails before candidate acceptance. Rollback preserves SQLite events, Git candidate objects, and emitted
artifact hashes; remove the new execution code and additive contracts together, and clean local worktrees
only after retaining required audit artifacts. No published artifact is modified.

T030 adds one evidence schema, one built-in pack manifest, recovery/audit/terminal event types, and the
already-contracted `run` implementation. Existing `execute`, run/task/lease/event/trajectory/provider JSON
versions and migration version 1 remain compatible. The new `starting -> stale` edge applies only to
expired recovery. Existing completed executions can be finalized from their durable store and artifacts;
a prepared evidence file is never overwritten during retry. Rollback retains a compatible reader for new
events and preserves all evidence/candidate objects rather than deleting them. Reverting code alone does
not make old binaries authoritative for new terminal events.

T040 applies migration 2 additively to existing version-1 stores. The pre-implementation SkillOpt input
contract gains `max_input_bytes`; no released adapter is broken because this change precedes its first
implementation. Benchmark and skillopt evidence contracts are additive. Existing execution events remain
unchanged while newly admitted local runs include registered skill/evaluator identities. Rollback needs a
migration-2-compatible reader and must preserve immutable versions and decisions; it must not rewrite the
registry or remove history to satisfy older code.

## Test Strategy

| FR/SC | Test level | Fixture or command | Expected result |
|---|---|---|---|
| FR-001 / SC-001 | Clean-checkout inspection | `uv sync --frozen --group sdd`, `specify integration status`, `./scripts/validate-sdd` | Exact integration and all required artifacts pass |
| FR-002 / SC-002 | Unit and negative contract | Remove or corrupt copies of required artifacts and schemas | Every case fails and names the affected path |
| FR-003 / SC-003 | Static traceability | Compare spec IDs with architecture, tasks, and verification matrix | No missing, duplicate, or unknown IDs |
| FR-004 / FR-020 | Architecture and compile smoke | Validate manifest imports; `cargo check --workspace --locked`; `cargo test --workspace --locked` | All twelve declared crates compile on Rust 1.101.0; workspace behavior tests pass; no undeclared adapter ownership |
| FR-005–FR-010 / SC-004–SC-005 | T030 Rust integration, recovery, and security | Kill a real fixture child before/after heartbeat, expire its durable lease, reopen SQLite, retire/requeue/reclaim, submit old and current generations, exhaust budgets, pause/resume, cancel with a process terminator, and attempt claims above the configured run limit | Every killed worker is retired; no dangling lease or stale mutation; attempts never exceed budget; pause blocks claims; cancellation reaps children and releases leases; over-limit claims return `policy_denied` without event/projection mutation and completion/recovery releases capacity |
| FR-005–FR-008, FR-014–FR-015 / SC-004, SC-009 (T020 execution scope) | Contract, unit, security, and end-to-end fixture | Invalid provider versions/payloads, path and symlink escapes, output limits, process-tree timeout, heartbeat/lease replay, credential canary, and `sintera execute ... --wait` | Three structured roles complete; candidate is pinned; generated trajectories validate against trajectory.v1 and contain no canary; run remains `verifying` at the T020 boundary; T030 adds final evidence and recovery |
| FR-005, FR-006, FR-008, FR-016 / SC-004–SC-005 (T010 foundation only) | Domain, transaction, migration, and restart replay | Exhaustive allowed/forbidden transition tables, duplicate/unknown/cyclic graphs, claim/retry budgets, stale session and lease rules, atomic rollback, repeated event/request IDs, file reopen, sequence gap and hash mutation | All valid edges pass; every invalid edge returns its stable code; graph admission is deterministic; duplicate submissions do not mutate state; replay equals projections or stops on corruption; end-to-end SC-004/SC-005 remain pending |
| FR-011–FR-015 / SC-006–SC-007, SC-009 | T030 contract, security, evidence, and CLI | Candidate mismatch in every record, stale result reuse, rejected review, failed check, pack/source hash drift, bounded Git timeout, artifact/evidence mutation, prepared-file restart, full event/hash replay, canary scan, and `sintera run` | Every mismatched revision fails; only passed checks plus approved distinct review complete; all declared hashes and terminal decision replay; failed verification returns nonzero and persists failure evidence; no canary persists |
| FR-016–FR-019 / SC-008–SC-009 | T040 domain, migration, adapter, independent evaluation, security, API/CLI, and replay | Immutable content/current history, concurrent promotion, malformed/unknown/oversized/path/timeout/canary inputs, improving/regressed/tied/unchanged/missing-baseline/insufficient-data candidates, exact-hash rollback, decision hash replay, and `skill promote`/`skill rollback` | Invalid output never imports; only independently improving candidates promote; previous current survives every rejection; rollback and evidence reproduce exact hashes; no optimizer canary or storage authority |
| FR-020 / SC-002 | Pull request and negative workflow | Static YAML/actionlint checks; all aggregate result combinations; actual PR Rust/SDD jobs; `main` ruleset inspection | All required commands run with locks/caches; any non-success dependency fails the aggregate; the required context is enforced and remote checks are green |
| FR-020–FR-021 / SC-010 | Release unit, static workflow, and live rehearsal | Invalid tags/changelog, deterministic archive fixtures, actionlint, two local builds, successful and `.gate-failure` test-tag runs, crates dry-run, absent rehearsal releases | Both builds produce identical raw/archive SHA-256; every failed required check or injected gate prevents publication; rehearsal receives no registry credential and creates no release |

## Rollout and Rollback

T000 rolls out through an ordinary pull request with local validation and GitHub checks. It does not
deploy a service. The previous state is the base commit; reverting the T000 commit is sufficient before
T001. Later runtime rollout and rollback procedures must be exercised in their own evidence packages.

T002 rolls out through a pull request based on `main` after PR #20 merged. The workflow is activated
by that pull request itself. After the aggregate context exists, enable it in the existing `main`
ruleset and read the ruleset back. A green local run alone never activates or proves enforcement.
Rollback follows the coordinated workflow/ruleset procedure above and leaves T001 compilation intact.

T003 starts from the still-open T002 review branch, so its pull request is stacked on
`ci/t002-pull-request` rather than hiding T002 changes inside a `main`-based diff. The release workflow
runs from two unique rehearsal tags on the T003 commit: one must succeed with matching hashes and no
release, and one must fail at the injected gate with no release. After maintainer review and T002
merges, retarget the T003 pull request to `main`; do not create a production tag until the merged commit
is accepted on `main` and a scoped crates.io publish token is configured. No production publication is
part of the rehearsal.

T010 rolls out through a pull request from current `main`; no runtime service or production database is
deployed. Its migration is exercised in new temporary file databases, including close/reopen and forced
corruption. Rollback follows the compatibility rules above and never deletes an event log to make a
test or revert appear clean. Provider, recovery-worker, and held-out evaluation rollout remain deferred
to their owning tasks.

T020 rolls out through an ordinary pull request from current `main`. The documented fixture creates only
local temporary Git repositories, worktrees, SQLite files, and artifacts and uses no provider credential
or network service. Provider process tests spawn a committed fixture helper and prove timeout/descendant
termination. Rollback follows ADR-002 and never discards durable events or candidate objects merely to
make a revert clean. Final independent verification and production providers are not activated.

T030 rolls out through an ordinary pull request from current `main` after T020 is merged. Recovery tests
use new temporary file databases, real short-lived fixture children, explicit expiration timestamps,
close/reopen, and repeated recovery at each step. Verification tests execute the actual CLI and fixed Git
pack against temporary candidates and independently validate evidence with Python JSON Schema. No service,
production credential, external evaluator, registry, or deployment is activated. Rollback follows ADR-003
and preserves all new audit events and evidence even if older runtime code is restored.

T040 rolls out through an ordinary pull request from current `main`. Tests use new temporary SQLite stores,
canonical staging directories, and a real committed optimizer fixture with no credential or network service.
Migration 1->2, failed atomic decisions, concurrent promotion, timeout/descendant cleanup, and every
evaluation outcome execute locally before CI. No production optimizer, evaluator installation, hosted
registry, or model endpoint is activated. Rollback follows ADR-004 and retains migration-2-compatible
readers and all immutable decisions.

## Open Risks

| Risk | Impact | Mitigation or explicit deferral |
|---|---|---|
| Spec Kit upstream changes template behavior | Generated artifacts drift | Pin source tag, commit generated state, test template resolution |
| Future reusable extension is activated prematurely | Unreviewed hooks could execute | Keep `installed` empty; require source, version, checksum, and security review |
| Validation checks structure but not future runtime semantics | False confidence if treated as runtime evidence | Limit T000 evidence to static/negative tests; require later integration fixtures |
| Full MVP contracts need refinement during implementation | Compatibility risk | Classify changes, add ADRs, update fixtures, and rerun affected gates |
| Exact Rust 1.101.0 is unavailable on a future supported host | Clean checkout cannot select the tested compiler | Keep the recorded source release in `rust-toolchain.toml`; add host support only after installation and workspace checks pass |
| Compile-only crates are mistaken for runtime completion | False SC-004 confidence | Keep runtime commands absent and record the deterministic fixture as pending T020 |
| Fork token cannot create the custom test check | Missing report despite executed tests | Keep fork execution read-only; use the required aggregate/Rust job and job log, never elevate to `pull_request_target` |
| Repository ruleset and workflow drift apart | Merges become unprotected or permanently blocked | Test the aggregate context in workflow regression tests and inspect the live ruleset during T002 verification and rollback |
| Future dependencies embed host paths or nondeterministic data | Identical sources produce different artifacts | Remap workspace/Cargo paths, pin compiler/target/profile, use clean target directories, compare raw and archive hashes; stop publication on mismatch |
| Registry upload partially succeeds or final draft promotion fails | A draft or subset of crates exists without a public release | Keep the draft private, record the failed run, inspect published versions, resume remaining packages exactly as documented; never replace an uploaded asset |
| Rehearsal is mistaken for production registry/rollback evidence | False confidence in credentials or public recovery | Rehearsal has no registry secret and creates no release; record production token setup, real crate publication, and real public rollback as unexecuted until an actual release |
| Different host distributions/linkers produce different bytes | A local hash does not match the CI release | Claim reproducibility only for repeated clean builds in pinned `ubuntu-24.04` CI; compare independent CI rehearsal tags and require a pinned build container before any future cross-host claim |
| T010 state machine admits an undocumented edge | Later execution or recovery could persist invalid state | Derive exhaustive allowed/forbidden transition tests from data-model tables and keep mutations inside entity methods |
| SQLite transaction partially applies an event or duplicate request mutates twice | Replay diverges from projections and stale work could be accepted | Exercise forced projection failure, event/request replay, close/reopen, and hash/sequence corruption; commit or roll back one transaction |
| Bundled SQLite and new dependencies expand the supply chain | Unreviewed code or lock drift enters the runtime | Pin direct versions, review licenses/MSRVs, commit complete Cargo.lock checksums, run locked CI and clean-export checks |
| Provider child or descendants survive timeout | Untrusted work continues after task failure | Start a distinct process group, signal the group, reap the leader, join bounded readers, and test an ignoring descendant |
| Provider output escapes the worktree or leaks a credential | Candidate or persisted artifacts violate isolation | Declarative writes only, canonical/no-follow path checks, sanitized process environment, redaction before persistence, canary scans across artifacts/logs |
| Execution-only CLI is mistaken for verified delivery | A candidate is accepted without T030.2 gates | Separate `execute` command, `verifying` output, ADR-002, and required `run` verification/evidence path |
| Wall-clock timestamps make fixture artifacts differ between runs | Hash comparisons become unstable | Use deterministic fixture content and test hashing independently of wall-clock execution timestamps; do not claim identical trajectory hashes across distinct run identities |
| Recovery crashes between durable steps | A stale session or retry-wait task remains after restart | Stable request IDs plus explicit reconciliation for each persisted intermediate state; test restart at every step |
| Wall-clock expiry or repeated late output causes retry storms | Healthy work is retired or audit storage grows without bound | Recover only expired/stale generations, bound retries, keep monotonic deadlines for processes, and use stable late-result request IDs |
| Evidence file and terminal event cannot share one filesystem/SQLite transaction | Crash leaves an incomplete acceptance package | Treat file alone as unprepared; validate/reuse identical content on retry; terminal event embeds the bundle and replay requires both |
| Owner mutates read-only evidence or referenced artifacts | Stored evidence no longer proves the terminal decision | Do not claim OS immutability against the owner; fail replay on content, candidate, event, or artifact hash disagreement |
| Packaged evaluator manifest drifts from review source or built-in code | Released binaries execute an unpinned check | Sync-test both manifests and hash manifest plus implementation source; run clean-export packaging and actual evidence replay |
| Optimizer self-reports a passing score or a concurrent decision replaces current | Regressed or stale content becomes current | Ignore optimizer metrics, independently recompute the gate in the durable boundary, and compare the expected current version in an immediate transaction |
| Migration 2 or decision replay loses immutable history | Rollback cannot reproduce prior content | Test upgrade/reopen/forced rollback, content/decision hash verification, and exact-hash rollback; retain compatible readers on code rollback |

## Evidence Requirements

T000 evidence covers only actual installation, integration, template resolution, validator tests,
clean validation, and diff review. T001 evidence additionally covers the installed compiler identity,
locked workspace checks, all eight compile smoke tests, formatting/lint checks, and a clean-export
recheck. T002 evidence distinguishes expected pre-implementation test failure, executed local
workflow/Rust/SDD checks, and the actual pull request/check/ruleset results. T003 evidence must record
its own test-first failure, static and pure unit tests, local build hashes, crates dry-run, both remote
test-tag run URLs/results, the injected failure's absent release, and final PR checks. Runtime
integration, security, recovery, and benchmark checks remain unexecuted until their tasks. Production
registry publication and public rollback are not claimed from a rehearsal. T010 evidence must include
its pre-implementation failure, exhaustive transition/graph tests, migration and transaction tests,
idempotency and restart/corruption cases, strict Rust checks, SDD regressions, a clean staged export,
and the final pull request checks. Neither T000 nor T001
evidence may be presented as evidence for SC-004 through SC-010; T002 alone does not satisfy SC-010.
T020 evidence must record its failing pre-implementation tests, provider contract and malformed/oversized
input rejection, canonical/no-follow worktree cases, whole-process-group timeout, structured role checks,
durable heartbeat/lease transitions, actual CLI fixture output, JSON Schema validation of every generated
trajectory, credential-canary scans, strict full-workspace/Python/SDD gates, clean-export verification,
and final PR checks. It may claim the T020 execution/trajectory portion of SC-004 and the T020 canary
portion of SC-009 only after those checks execute; final evidence bundles, recovery, and optimizer-input
coverage remain explicitly pending in T030/T040.

T030 evidence must separately record expected pre-implementation failures, actual killed-child/restart
recovery before and after heartbeat, every retry budget and late-generation result, pause/resume/cancel,
snapshot/replay equality, and storage's rejection of unguarded claims/results. Verification evidence must
cover candidate mismatches, independent rejected review, failed checks, pack/source hash validation,
process bounds, immutable mutation attempts, prepared-file reconciliation, actual `sintera run` output,
Python `evidence-bundle.v1` validation, all artifact/event hashes, and repeated terminal decision replay.
Record full locked Rust/Python/SDD/format/Clippy/build gates, clean-export packaging and runtime checks,
and final PR CI. SC-005, SC-006, and SC-007 can pass only after those results execute; SkillOpt promotion
and an independent final MVP verdict remain outside this task.

T040 evidence must record expected pre-implementation failures, migration 1->2 and immutable/current
history, concurrent decisions, every malformed/unknown/oversized/path/timeout/canary adapter case, real
optimizer process execution, all independent evaluation fixtures, exact-hash promotion/rollback and replay,
API/CLI behavior, run identity pinning, and full locked Rust/Python/SDD/format/Clippy/build gates. Record
clean-export migration/package sync and final PR CI. SC-008 and the optimizer portion of SC-009 pass only
after those checks execute. The deterministic fixture proves mechanics only; an upstream SkillOpt
installation, production model quality, and T900's independent verdict remain unclaimed.

T938 evidence must include the independent FR-006 failure, failing coordinator/storage regressions before the
fix, capacity enforcement for both leased and running states, idempotent retry behavior, completion/recovery
release, configured parallelism, durable rollback/event counts, and preservation of existing error precedence.
Record the full local gates and distinguish the sequential durable regression from simultaneous-race evidence.

T900 evidence must identify the reviewed remediation source, clean-export path and fresh toolchain/bootstrap,
all measured FR/SC results, release source and matching hashes, the historical failed-publication run, and the
independent reviewer identity/verdict and limitations. Required PR CI is a separate delivery gate. Do not mark
T900 complete or claim the full MVP accepted while that aggregate check is missing, running, cancelled, or failed.

## Complexity Tracking

No constitution exception is requested.
