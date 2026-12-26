# Sintera MVP Tasks

**Feature:** `001-mvp`

**Source of process:** [`docs/sdd.md`](../../docs/sdd.md)

**Status:** proposed

## T000 — Initialize the repository with the Sintera Spec-Driven workflow

- [ ] Install the pinned Spec Kit CLI as a development tool using `uv tool install specify-cli` or the repository bootstrap equivalent.
- [ ] Record the selected Spec Kit version and agent integration in the repository bootstrap documentation.
- [ ] Run `specify init . --integration <agent>` and commit the generated `.specify/` project artifacts.
- [ ] Run `/speckit-constitution` and create `.specify/memory/constitution.md` with the runtime, contract, security, evidence, evaluation, recovery, and rollback principles from `docs/sdd.md`.
- [ ] Add project-local Spec Kit template overrides under `.specify/templates/overrides/` for Sintera FR/SC traceability and evidence requirements.
- [ ] Define the boundary and installation contract for the future `sintera-sdd` preset and extension.
- [ ] Create the complete feature directory under `specs/001-mvp/`.
- [ ] Add `spec.md`, `research.md`, `data-model.md`, `architecture.yaml`, `plan.md`, `tasks.md`, `evidence.md`, `contracts/`, `checklists/`, and `decisions/`.
- [ ] Add the required FR and SC traceability fields to the feature templates.
- [ ] Add a validation command that fails when a required artifact or contract schema is missing.
- [ ] Record the initial architecture decision for the Rust workspace and adapter boundaries.

**Acceptance:** a clean checkout contains the required SDD artifacts, `.specify/memory/constitution.md`, the project-local template overrides, and the extension configuration boundary. The architecture manifest validates, and the feature can be reviewed without relying on undocumented decisions.

## T001 — Create the Rust workspace

- [ ] Add the initial `Cargo.toml` workspace.
- [ ] Create the first crate boundaries for `domain`, `storage`, `coordinator`, `runner`, `evaluator`, `skills`, `api`, and `cli`.
- [ ] Add a compile-only smoke test for every crate.

**Depends on:** T000

**Acceptance:** `cargo check --workspace` passes on a clean checkout.

## T002 — Add pull request CI

- [ ] Create `.github/workflows/ci.yml`.
- [ ] Run `cargo fmt --check`.
- [ ] Run `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
- [ ] Run `cargo test --workspace --all-features`.
- [ ] Run contract and architecture manifest validation.
- [ ] Cache the Cargo registry, Git index, and target directory.
- [ ] Publish test results as a check on every pull request.

**Depends on:** T001

**Acceptance:** a pull request cannot merge when formatting, lint, tests, contracts, or architecture validation fail.

## T003 — Add release CI/CD

- [ ] Create `.github/workflows/release.yml` for version tags.
- [ ] Build release binaries for the supported MVP target.
- [ ] Generate checksums and attach them to the GitHub release.
- [ ] Publish Rust crates only after the release checks pass.
- [ ] Generate a changelog entry from merged changes.
- [ ] Document the release procedure in `docs/release.md`.

**Depends on:** T002

**Acceptance:** a test tag produces a reproducible release artifact with checksum and version metadata.

## T010 — Implement domain entities and state transitions

- [ ] Add `Run`, `Task`, `AgentSession`, and `Lease` entities.
- [ ] Define valid state transitions and error codes.
- [ ] Add unit tests for invalid transitions.

**Depends on:** T001, T000

## T020 — Implement local execution

- [ ] Add Git worktree management.
- [ ] Add the first provider adapter.
- [ ] Add planner, worker, and reviewer harnesses.
- [ ] Capture canonical trajectories.

**Depends on:** T010

## T030 — Implement recovery and verification

- [ ] Add durable leases and heartbeats.
- [ ] Requeue stale tasks with bounded attempts.
- [ ] Pin review and checks to one candidate revision.
- [ ] Store immutable evidence bundles.

**Depends on:** T020

## T040 — Integrate SkillOpt

- [ ] Add Skill Registry and skill version hashes.
- [ ] Add baseline and held-out validation.
- [ ] Add the SkillOpt process adapter.
- [ ] Add promotion and rollback.

**Depends on:** T030

## MVP exit criteria

- [ ] One CLI command completes a fixture repository task.
- [ ] A killed worker is recovered without a dangling lease.
- [ ] Review and checks reference one immutable candidate revision.
- [ ] SkillOpt produces a candidate and the validation gate accepts or rejects it.
- [ ] The full run is reproducible from stored artifacts and hashes.
