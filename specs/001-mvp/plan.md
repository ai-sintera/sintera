# Implementation Plan: Sintera MVP

**Branch**: `feat/t001-rust-workspace` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

## Summary

Bootstrap an adapted Spec Kit workflow and define the complete MVP contract set, then implement the
local Rust runtime in dependency order: workspace and CI, domain and execution, recovery and
verification, and finally held-out SkillOpt promotion. T000 delivered workflow, design, validation
tooling, and their executed evidence. T001 adds only the eight initial compile-only crate boundaries,
a pinned stable Rust toolchain/MSRV, and compile smoke tests; it adds no runtime behavior or external
Rust dependencies.

## Technical Context

**Language/Version**: Python 3.11+ for SDD validation; Rust 1.101.0 stable for the T001 workspace,
with `rust-version = "1.101.0"` recording the MSRV and `rust-toolchain.toml` selecting the identical
toolchain
**Primary Dependencies**: Spec Kit 1.5.1 at source commit
`76b80b5f439b7413978c2b28c752a09f92918b3e`; locked PyYAML 6.0.5, jsonschema 4.26.0, and
openapi-spec-validator 0.7.2 for validation. T001 has no third-party Rust crate dependencies.
**Storage**: Versioned Markdown, YAML, and JSON in T000; planned SQLite WAL plus artifact filesystem
for runtime tasks
**Testing**: Python `unittest`, JSON Schema and OpenAPI validation, template resolution checks; T001
`cargo check --workspace --locked` plus eight compile-only smoke tests; later Rust contract,
integration, recovery, security, and evaluation fixtures
**Target Platform**: Local Linux development and CI first; runtime target support is fixed by later
release tasks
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

**Gate result**: Pass for the T000 design and the T001 compile-only implementation. The crate layout
follows ADR-001 without introducing adapters, state mutation, contracts, credentials, or runtime
behavior. Runtime principles remain designed but their runtime evidence is pending and cannot be
claimed by T001.

## Research and Design Artifacts

- [Research](research.md): sources, versions, licenses, decisions, data boundaries, and failures.
- [Data model](data-model.md): entities, state transitions, transactions, idempotency, and errors.
- [Architecture manifest](architecture.yaml): authoritative module imports, runtime paths, contracts,
  and FR/SC coverage.
- [Contracts](contracts/): JSON Schema 2020-12, OpenAPI 3.1, and CLI manifests.
- [ADR-001](decisions/ADR-001.md): Rust ownership and adapter boundaries.
- [Quickstart](quickstart.md): clean-checkout T000 bootstrap and validation.

## Project Structure

```text
.specify/
  memory/constitution.md
  templates/overrides/{spec,plan,tasks}-template.md
  schemas/{architecture,cli}-v1.json
  extensions.yml
.claude/skills/speckit-*/
docs/sdd-bootstrap.md
scripts/{validate-sdd,validate_sdd.py}
tests/test_validate_sdd.py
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
  domain/             # T001 boundary; entities and transitions in T010
  storage/            # T001 boundary; persistence in T010
  coordinator/        # T001 boundary; scheduling and recovery in later tasks
  runner/             # T001 boundary; execution in T020
  evaluator/          # T001 boundary; verification in T030/T040
  skills/             # T001 boundary; registry and promotion in T040
  api/                # T001 library boundary
  cli/                # T001 binary boundary; operator commands in later tasks
Cargo.toml              # workspace members, edition 2024, resolver 3, and Rust 1.101.0 MSRV
Cargo.lock              # workspace-only lock file; no third-party Rust dependencies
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
   test to each crate, and runs workspace check/test plus existing SDD validation. T002 and T003 then
   add delivery CI without expanding the runtime scope.
7. Implement T010-T030 domain, execution, recovery, and verification in dependency order.
8. Implement T040 skill optimization and promotion only after execution evidence is available.

## Compatibility and Migration

T000 introduces new files and does not alter existing runtime behavior because no runtime exists.
Existing `docs/` and the original MVP task sequence are preserved and expanded. JSON contracts start
at `1.0`; unknown versions must be rejected by later consumers. No data migration is needed.

T001 likewise creates no storage, data migration, public runtime command, or contract change. The new
binary target only proves that the `sintera-cli` package compiles; it exposes no operator command.
Rollback removes the workspace files and crate directories together while retaining the T000 design
and contracts for a later retry.

Rolling back T000 removes the workflow and validation additions together. Once later tasks depend on
them, rollback requires reverting dependent changes or retaining the schemas until those dependents
are removed. Published artifacts are never mutated to make a rollback appear compatible.

## Test Strategy

| FR/SC | Test level | Fixture or command | Expected result |
|---|---|---|---|
| FR-001 / SC-001 | Clean-checkout inspection | `uv sync --frozen --group sdd`, `specify integration status`, `./scripts/validate-sdd` | Exact integration and all required artifacts pass |
| FR-002 / SC-002 | Unit and negative contract | Remove or corrupt copies of required artifacts and schemas | Every case fails and names the affected path |
| FR-003 / SC-003 | Static traceability | Compare spec IDs with architecture, tasks, and verification matrix | No missing, duplicate, or unknown IDs |
| FR-004 / FR-020 | Architecture and compile smoke | Validate manifest imports; `cargo check --workspace --locked`; `cargo test --workspace --locked` | Eight declared crates compile on Rust 1.101.0; eight smoke tests pass; no undeclared adapter ownership |
| FR-005–FR-010 / SC-004–SC-005 | Later Rust integration and recovery | Deterministic provider, killed worker, restart, pause/cancel | One valid run; bounded recovery; no stale mutation |
| FR-011–FR-015 / SC-006–SC-007, SC-009 | Later contract, security, and evidence | Revision mismatch, hash replay, and credential canaries | Stale evidence rejected; hashes replay; no canary persists |
| FR-016–FR-019 / SC-008 | Later adapter and evaluation | Improving, regressed, malformed, timeout, and rollback fixtures | Only a passing candidate promotes; rollback restores hash |
| FR-020–FR-021 / SC-010 | Later CI and release rehearsal | Required CI gates and repeated tagged build | Failure blocks merge/publication; checksum reproduces |

## Rollout and Rollback

T000 rolls out through an ordinary pull request with local validation and GitHub checks. It does not
deploy a service. The previous state is the base commit; reverting the T000 commit is sufficient before
T001. Later runtime rollout and rollback procedures must be exercised in their own evidence packages.

## Open Risks

| Risk | Impact | Mitigation or explicit deferral |
|---|---|---|
| Spec Kit upstream changes template behavior | Generated artifacts drift | Pin source tag, commit generated state, test template resolution |
| Future reusable extension is activated prematurely | Unreviewed hooks could execute | Keep `installed` empty; require source, version, checksum, and security review |
| Validation checks structure but not future runtime semantics | False confidence if treated as runtime evidence | Limit T000 evidence to static/negative tests; require later integration fixtures |
| Full MVP contracts need refinement during implementation | Compatibility risk | Classify changes, add ADRs, update fixtures, and rerun affected gates |
| Exact Rust 1.101.0 is unavailable on a future supported host | Clean checkout cannot select the tested compiler | Keep the recorded source release in `rust-toolchain.toml`; add host support only after installation and workspace checks pass |
| Compile-only crates are mistaken for runtime completion | False SC-004 confidence | Keep runtime commands absent and record the deterministic fixture as pending T020 |

## Evidence Requirements

T000 evidence covers only actual installation, integration, template resolution, validator tests,
clean validation, and diff review. T001 evidence additionally covers the installed compiler identity,
locked workspace checks, all eight compile smoke tests, formatting/lint checks, and a clean-export
recheck. Runtime integration, security, recovery, benchmark, and release checks remain unexecuted
until their tasks. Neither T000 nor T001 evidence may be presented as evidence for SC-004 through
SC-010.

## Complexity Tracking

No constitution exception is requested.
