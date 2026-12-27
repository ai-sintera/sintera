# Sintera Constitution

## Core Principles

### I. Rust Owns Runtime and State

The Rust workspace MUST own business rules, the run and task state machines, durable state,
scheduling, recovery, policy enforcement, and release decisions. External processes and adapters
MUST NOT mutate Rust storage directly or duplicate authoritative runtime state. Every state change
MUST be explicit, validated, and recoverable from durable records.

### II. Contracts Precede Integration

Every external provider, tool, evaluator, optimizer, and research integration MUST use a versioned,
documented contract with required fields, valid and invalid examples, compatibility rules, and hash
rules. Unknown major versions MUST fail closed before execution. Contract changes after
implementation begins MUST include an ADR, migration or compatibility note, and updated contract
tests.

### III. Execution and Credentials Stay Isolated

Agents and generated commands MUST remain inside their assigned canonical worktree and declared
filesystem, process, network, and time boundaries. Symlink traversal, path escape, unauthorized
commands, and default network access MUST be denied. Credentials MUST be supplied through an
approved secret boundary and MUST NOT enter trajectories, evidence, optimizer input, logs, or other
persisted artifacts. Executors MUST NOT approve their own output.

### IV. Independent Verification Produces Evidence

Deterministic checks, independent review, evaluator results, and provenance checks MUST be distinct
gates. Review and verification MUST pin the same immutable candidate revision. Every completed
feature MUST record executed checks and outcomes in `evidence.md`; unexecuted checks MUST NOT be
reported as successes. Evidence bundles and published artifacts MUST be immutable and content
hashable.

### V. Evaluation Gates Promotion

A skill or evaluator candidate MUST be compared with a recorded baseline using versioned datasets,
seeds, and evaluator versions. Promotion MUST require held-out validation and an independent gate
decision. An optimizer MUST NOT promote its own candidate, alter evaluator policy, or access data
outside its declared contract. Rejected candidates and their evidence MUST remain auditable.

### VI. Recovery and Rollback Are Designed Up Front

Every feature MUST define timeout, crash, restart, requeue, migration, and rollback behavior relevant
to its scope. Task claims MUST use durable leases and heartbeats; stale work MUST be retired before
retry; late results MUST be rejected; recovery attempts MUST be bounded. Every promoted artifact or
release MUST identify a tested path back to the previous accepted state.

### VII. Requirements and Success Criteria Are Traceable

Every substantial feature MUST define stable `FR-xxx` requirements and measurable `SC-xxx` success
criteria. The architecture manifest, contracts, implementation tasks, tests, and evidence MUST link
to those identifiers. A task without an FR or SC reference MUST NOT enter implementation. Completion
MUST NOT be claimed while a required criterion lacks executed evidence.

### VIII. Tests and Architecture Checks Precede Acceptance

Contract and failing behavior tests MUST precede the corresponding implementation. Unit,
integration, security, recovery, evaluation, and architecture checks MUST be selected according to
the feature's boundaries. The architecture manifest MUST declare modules, ownership, allowed
dependencies, contracts, and requirement coverage; drift or undeclared integration paths MUST block
acceptance.

## Additional Constraints

Substantial features and all changes to contracts, storage, sandboxing, providers, or optimization
MUST use the complete artifact set in `docs/sdd.md`. Small changes MAY use only `spec.md`, `plan.md`,
and `tasks.md` when they cross none of those boundaries. Specifications describe observable behavior;
implementation choices belong in research, plans, contracts, and ADRs.

Sintera owns its domain model and contracts. External research projects are optional,
version-pinned dependencies, and their licenses and upstream revisions MUST be preserved when code
or packaged artifacts are reused. No external runtime or database schema is authoritative for
Sintera.

## Development Workflow

Work follows the gates in `docs/sdd.md`: constitution, research, specification, architecture, data
and contracts, plan, task graph, tests, implementation, verification, evidence, independent review,
and merge. Researchers, implementers, verifiers, evaluators, and optimizers MUST preserve their
separation of duties. A verifier MAY reject incomplete or inconsistent work.

Changes after implementation begins MUST be classified as clarification, contract, scope,
architecture, or evaluation changes. Only clarifications MAY change wording without repeating
affected gates. Acceptance criteria MUST NOT be changed silently after evidence is collected.

## Governance

This constitution supersedes conflicting workflow guidance. Amendments require a documented
rationale, review, an explicit semantic version change, and migration notes for affected artifacts or
processes. MAJOR changes remove or redefine governance incompatibly; MINOR changes add or materially
expand principles; PATCH changes clarify wording without changing obligations.

Every specification, plan, and review MUST identify affected principles and verify compliance.
Exceptions require a written ADR with scope, rationale, expiry or remediation conditions, and
approval; an exception MUST NOT silently weaken credential isolation, independent verification,
held-out promotion, or immutable evidence.

**Version**: 1.0.0 | **Ratified**: 2026-12-27 | **Last Amended**: 2026-12-27
