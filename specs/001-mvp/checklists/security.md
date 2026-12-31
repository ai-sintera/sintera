# Security Checklist: Sintera MVP

## T000 supply chain and data boundary

- [x] Spec Kit is pinned to an official immutable tag and resolved source commit.
- [x] Validation dependencies have exact versions, lock hashes, and recorded licenses.
- [x] YAML parsing uses `yaml.safe_load`; contract commands are never executed by the validator.
- [x] No `sintera-sdd` package or lifecycle hook is enabled before source and checksum review.
- [x] Catalog caches, registries, local configuration, virtual environments, and credentials are not
  committed.
- [x] Contracts forbid unreviewed fields and identify artifact hashes and schema versions.
- [x] SkillOpt contracts stage redacted artifacts and define size and timeout limits.
- [x] The validator runs without provider credentials and does not read outside the supplied
  repository root.

## T002 pull request automation

- [x] All external Actions are pinned to reviewed full commits with recorded licenses.
- [x] Checkout credentials are not persisted; content access is read-only and only test reporting adds
  `checks: write`.
- [x] No provider secret, `pull_request_target`, or privileged fork execution is configured.
- [x] Failed Cargo jobs do not save cache output; Rust, Python, uv, and dependency versions are locked.
- [x] The same-repository test report is published through the scoped token on the actual pull request.

## T003 release automation

- [x] Every release Action is pinned to a reviewed full commit; no new Action dependency was added.
- [x] Required quality checks precede the release job, and both rehearsal runs executed every Rust/SDD gate.
- [x] Tag, version, full source revision, clean checkout, production `origin/main` membership, and
  changelog identity are validated before package/build/publication.
- [x] Quality/build/rehearsal steps receive no crates token; production preflight/publish alone reference
  `CARGO_REGISTRY_TOKEN`, through the environment rather than command arguments.
- [x] Checkout credentials are not persisted, target build caching is disabled, and existing releases are
  rejected rather than overwritten.
- [x] Both remote rehearsals skipped registry/draft/final publication; GitHub returned 404 for both tags.
- [x] Draft creation precedes crates, public finalization follows crates, and rollback preserves published
  tags/assets while restoring the previous verified artifact and yanking only faulty crate versions.

## T020 local execution

- [x] Canonical worktree, traversal, final/parent symlink, `.git` redirection, and pre-creation root
  containment tests pass without outside writes.
- [x] Provider process uses an exact executable with no shell, cleared environment, bounded input/output,
  monotonic timeout, process-group termination after timeout or leader exit, and joined output readers.
- [x] Deterministic fixture needs no provider credential; credential canaries are absent from its SQLite,
  candidate, trajectories, patch, and CLI output, and credential-bearing paths fail before persistence.
- [x] Actual generated `run.v1` and three `trajectory.v1` documents pass independent JSON Schema and hash
  validation in the local fixture and required CI command.
- [x] Reviewer harness data cannot transition the execution-only run to `completed`; final verification
  remains assigned to T030.2.

## T030 recovery and independent verification

- [x] Canonical worktree, traversal, and symlink escape tests pass for execution and evidence artifacts.
- [x] Provider/evaluator commands use fixed executables, no shell, explicit environments, bounded I/O, and
  no network-dependent fixture.
- [x] Provider and shared evaluator command timeout/termination tests pass, including process groups and
  descendant cleanup.
- [x] Credential canaries are absent from trajectories, logs, evidence, candidates, and SQLite state.
- [x] External provider processes and fixed Git checks cannot access Rust storage or arbitrary repository
  paths; only the declared trusted Rust coordinator/evaluator boundary owns durable state.
- [x] Candidate acceptance requires independently auditable checks/review and event-anchored evidence.

## Executed T040 and T900 security gates

- [x] Optimizer process timeout and termination tests pass.
- [x] Credential canaries are absent from optimizer input.
- [x] SkillOpt external adapters cannot access Rust storage or arbitrary repository paths.
- [x] Skill promotion and rollback decisions are independently auditable.
- [x] T900 clean-export runtime oracles repeat credential-canary and kernel-isolation checks.
- [x] T938 durable concurrency remediation introduces no credential, adapter, contract, or migration boundary change.
