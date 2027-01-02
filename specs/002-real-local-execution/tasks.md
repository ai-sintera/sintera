# Tasks: Real Local Execution

**Input**: Design documents from `specs/002-real-local-execution/`
**Prerequisites**: `spec.md`, `research.md`, `architecture.yaml`, `data-model.md`, `contracts/`, `plan.md`,
`threat-model.md`, `evaluation-plan.md`
**Status**: T001–T009 specification, T101–T103/T602–T603, T111–T113/T605 native-tool, T201–T202 iterative-loop, and T301–T302 trusted-evaluator offline implementation evidence passed; T604 live acceptance is separately tracked in issue #38 under ADR-008; all later runtime tasks are pending

## Format

- [ ] T### [P] [US#] Imperative description with exact paths
  - **FR**: Stable functional requirement IDs
  - **SC**: Stable success criterion IDs
  - **Input**: Required specifications, contracts, and prior outputs
  - **Paths**: Exact files or directories this task may change
  - **Depends on**: Task IDs or None
  - **Tests**: Test-first contract, behavior, security, recovery, benchmark, or inspection checks
  - **Acceptance**: Observable condition and failure behavior
  - **Owner**: Researcher, Specification author, Architect, Implementer, Verifier, or Evaluator
  - **Evidence**: `evidence.md` section and actual result; Pending until executed

`[P]` means no unresolved dependency and disjoint write territory. Tests for new behavior are written and
observed to fail before implementation. A checkbox becomes `[x]` only after its own acceptance passes and
the executed result is entered in `evidence.md`; completing a design task never marks its runtime SC as
measured. User-story phases below follow issue #29's mandated implementation sequence, so the US2 final
security gate intentionally follows US3/US4 and US5 hardening follows US6 dogfooding.

## Phase 1: Setup (Issue #29 Shared Design Infrastructure)

- [x] T001 Define the real local execution behavioral specification in `specs/002-real-local-execution/spec.md`
  - **FR**: FR-001–FR-032
  - **SC**: SC-001–SC-012
  - **Input**: Issue #29, downstream issue bodies, MVP `Run.completed` contract, constitution
  - **Paths**: `specs/002-real-local-execution/spec.md`, `checklists/requirements.md`, `.specify/feature.json`
  - **Depends on**: None
  - **Tests**: Requirement quality review; unique IDs; acceptance scenarios, edges, security, evaluation, and per-ID evidence map
  - **Acceptance**: Observable behavior and non-goals are complete with no unresolved clarification or runtime implementation choice leaking into behavior
  - **Owner**: Specification author
  - **Evidence**: Passed locally; see `evidence.md` Specification and architecture issue #29

- [x] T002 [P] Record researched provider and boundary decisions in `research.md` and `decisions/`
  - **FR**: FR-002, FR-003, FR-004, FR-006, FR-009, FR-022, FR-025, FR-028, FR-032
  - **SC**: SC-001, SC-002, SC-006, SC-008, SC-011
  - **Input**: Public provider documentation, reqwest tag/license/MSRV, existing MVP provider/process boundaries
  - **Paths**: `specs/002-real-local-execution/research.md`, `decisions/ADR-001.md` through `ADR-006.md`
  - **Depends on**: T001
  - **Tests**: Source/revision/license inspection; alternatives, compatibility, migration, and rollback review; no live request
  - **Acceptance**: One concrete provider, native-first tools, lineage, delivery, checkpoints/evidence, and live budgets have durable decisions without secret or runtime code
  - **Owner**: Researcher / Architect
  - **Evidence**: Passed locally; see `evidence.md` Specification and architecture issue #29

- [x] T003 [P] Define states, threat model, and evaluation-first plans in `data-model.md`, `threat-model.md`, and `evaluation-plan.md`
  - **FR**: FR-001, FR-013, FR-020–FR-032
  - **SC**: SC-003–SC-012
  - **Input**: `spec.md`, constitution security/recovery/traceability principles, issue #34/#35 acceptance criteria
  - **Paths**: `specs/002-real-local-execution/data-model.md`, `threat-model.md`, `evaluation-plan.md`, `checklists/security.md`, `checklists/evaluation.md`
  - **Depends on**: T001
  - **Tests**: State/transaction/error review; ATK-001–022 coverage; G0–G7 and 12-case dogfood catalog review
  - **Acceptance**: Verified/delivered states remain separate, all declared attacks and live budgets have preimplementation oracles, and unchecked runtime evidence stays explicit
  - **Owner**: Architect / Evaluator
  - **Evidence**: Passed locally; see `evidence.md` Specification and architecture issue #29

- [x] T004 Define all versioned contracts and the machine-readable architecture manifest
  - **FR**: FR-001–FR-032
  - **SC**: SC-002, SC-003, SC-004, SC-005, SC-006, SC-007, SC-008, SC-009, SC-010, SC-011, SC-012
  - **Input**: `data-model.md`, ADR-001–006, JSON Schema 2020-12, OpenAPI 3.1, architecture/CLI meta-schemas
  - **Paths**: `specs/002-real-local-execution/contracts/`, `architecture.yaml`, `.specify/schemas/cli-v1.json`
  - **Depends on**: T002, T003
  - **Tests**: Validate every schema, valid/invalid example, local reference, CLI/OpenAPI document, import cycle, contract path, and FR/SC list
  - **Acceptance**: All 24 JSON contracts plus HTTP/CLI/README are declared, self-consistent, versioned, hash-documented, and accepted/rejected examples behave correctly
  - **Owner**: Architect
  - **Evidence**: Passed locally; see `evidence.md` Specification and architecture issue #29

- [x] T005 Write the implementation plan, operator validation guide, and target architecture/roadmap updates
  - **FR**: FR-001–FR-032
  - **SC**: SC-001–SC-012
  - **Input**: All design artifacts and mandated issue execution sequence
  - **Paths**: `specs/002-real-local-execution/plan.md`, `quickstart.md`, `evidence.md`, `docs/architecture.md`, `docs/roadmap.md`
  - **Depends on**: T004
  - **Tests**: Constitution pre/post-design check; migration/test/rollback review; planned versus currently runnable commands inspection
  - **Acceptance**: Target module/dependency boundaries and roadmap match the manifest; no pending runtime command is represented as available now
  - **Owner**: Architect / Specification author
  - **Evidence**: Passed locally; see `evidence.md` Specification and architecture issue #29

- [x] T006 Generate the dependency-ordered task graph and complete FR/SC traceability matrix in `tasks.md`
  - **FR**: FR-001–FR-032
  - **SC**: SC-001–SC-012
  - **Input**: All design artifacts, issue #29 execution sequence, resolved tasks template
  - **Paths**: `specs/002-real-local-execution/tasks.md`
  - **Depends on**: T005
  - **Tests**: Cross-artifact analysis; task field/path/dependency validation; full ID coverage; unknown reference rejection
  - **Acceptance**: Every FR and SC maps to implementation tasks, verification, and evidence anchors without unchecked runtime work being marked done
  - **Owner**: Specification author
  - **Evidence**: Passed locally; see `evidence.md` Specification and architecture issue #29

## Phase 2: Foundational (Issue #29 Fail-closed SDD Tooling)

- [x] T007 Add negative two-feature SDD validator regressions in `tests/test_validate_sdd.py`
  - **FR**: FR-001, FR-004, FR-009, FR-020, FR-022, FR-025, FR-031
  - **SC**: SC-002, SC-006, SC-008, SC-010
  - **Input**: T004/T006 artifact inventory, existing MVP negative fixtures
  - **Paths**: `tests/test_validate_sdd.py`
  - **Depends on**: T006
  - **Tests**: Run new 002 missing artifact, schema/example, OpenAPI/CLI, import cycle, FR/SC drift, and unknown task-reference tests before validator implementation; preserve all 001 tests
  - **Acceptance**: New tests fail against a validator that ignores 002 and name the affected path; no assertion weakens MVP validation
  - **Owner**: Implementer
  - **Evidence**: Passed; initial 13 expected failures and final 53/53 results are in `evidence.md` Python validator regressions

- [x] T008 Extend `scripts/validate_sdd.py` to validate both feature artifact sets generically
  - **FR**: FR-001, FR-004, FR-009, FR-020, FR-022, FR-025, FR-031
  - **SC**: SC-002, SC-006, SC-008, SC-010
  - **Input**: T007 failing tests, 001/002 artifact inventories and meta-schemas
  - **Paths**: `scripts/validate_sdd.py`, `scripts/validate-sdd` only if its entry contract needs adjustment
  - **Depends on**: T007
  - **Tests**: Full unittest discovery, direct validator, malformed/tampered temporary checkouts, safe local references, import cycles, duplicate/missing IDs and contracts
  - **Acceptance**: Valid 001+002 checkout passes; each missing/invalid 001 or 002 artifact fails nonzero with a path; validator modifies no source
  - **Owner**: Implementer
  - **Evidence**: Passed; 42 contracts and 53/53 tests in `evidence.md` Local SDD validation and Python validator regressions

- [x] T009 Verify issue #29, record executed design evidence, and review the complete diff
  - **FR**: FR-001–FR-032
  - **SC**: SC-001–SC-012
  - **Input**: T001–T008 outputs and acceptance criteria from issue #29
  - **Paths**: `specs/002-real-local-execution/evidence.md`, `tasks.md`, `spec.md` status, checklist notes only as needed
  - **Depends on**: T008
  - **Tests**: Required local Rust/Python/SDD/lock/template/integration/whitespace gates; clean diff; verify no `crates/`, `migrations/`, `verification-packs/`, `benchmarks/`, or `specs/001-mvp/` content changes
  - **Acceptance**: All local issue #29 checks pass, no production runtime is included, and future evidence remains Pending; required remote PR CI is a separate delivery gate and is never presumed from local results
  - **Owner**: Verifier
  - **Evidence**: Passed locally; see `evidence.md` Specification and architecture issue #29

## Phase 3: User Story 1 - Produce a Verified Real Repository Change (Priority: P1)

**Independent Test**: A real/non-fixture provider completes at least three native tool rounds, produces a
real diff, and pins trusted checks/review/evidence to the exact candidate; denied capabilities and missing
configuration never invoke fixture output.

### Tests and Model Gateway (#12)

- [x] T101 [US1] Implement provider-neutral admission, profiles, and public real-provider composition in `crates/model-gateway/`
  - **FR**: FR-001, FR-002, FR-003
  - **SC**: SC-001, SC-002
  - **Input**: `data-model.md` `RealRunConfiguration.id/run_id/mode/provider_profile_id/provider_profile_hash/credential_reference/evaluator_packs/execution_policy_hash/disclosure_grant_hash/budgets/repair/retention/created_at/content_hash`, `ProviderProfile.id/provider/protocol/endpoint/model/capabilities/max_context_tokens/max_output_tokens/price/content_hash`; ADR-001; provider/run-config schemas
  - **Paths**: `crates/model-gateway/`, `crates/openai-provider/`, `crates/api/`, `crates/cli/`, `Cargo.toml`, `Cargo.lock`
  - **Depends on**: T009
  - **Tests**: Failing capability/admission/public-composition tests; exact reqwest/transitive lock and license review; missing/failed real config fixture-invocation canary; opt-in smoke is separate
  - **Acceptance**: Unsupported capabilities fail before spend/mutation, coordinator is provider-neutral, and no real path selects deterministic fallback
  - **Owner**: Implementer
  - **Evidence**: Passed offline; see `evidence.md` Provider gateway; separately authorized G1 execution remains T604

- [x] T102 [US1] Implement bounded OpenAI Responses streaming, structured output, native calls, usage, retry, and budget normalization
  - **FR**: FR-004, FR-005, FR-032
  - **SC**: SC-001, SC-002, SC-011
  - **Input**: `data-model.md` `ModelCall.request_id/run_id/task_id/session_id/generation/attempt/round/role/provider_profile_hash/model/disclosure_grant_hash/policy_hash/base_revision/candidate_revision/input/tools/structured_output/max_output_tokens/timeout_ms/request_hash`, `ModelEvent.request_id/sequence/type/data/occurred_at`, `ModelResult.request_id/provider/model/provider_response_id/stop_reason/messages/tool_calls/structured_output/usage/latency_ms/started_at/finished_at/content_hash`; model request/event/result contracts; ADR-001/006
  - **Paths**: `crates/model-gateway/`, `crates/openai-provider/`, `tests/`
  - **Depends on**: T101
  - **Tests**: Test-first valid/invalid SSE, strict schemas, tool stops, refusal/incomplete/EOF/flood, pre-/post-transmission retry, usage/latency/priced/unknown cost, and budget fixtures
  - **Acceptance**: Every valid response normalizes; every invalid/unsupported/incomplete case executes zero proposed calls; no ambiguous blind retry or silent provider/model fallback
  - **Owner**: Implementer
  - **Evidence**: Passed offline, including ADR-007 continuation; see `evidence.md` Provider gateway and contracts; G1 remains T604

- [x] T103 [US1] Enforce external disclosure, provider-only credential ownership, and fixed network egress
  - **FR**: FR-006, FR-007, FR-008, FR-032
  - **SC**: SC-004, SC-009, SC-011
  - **Input**: `data-model.md` `DisclosureGrant.id/operator/provider_origin/brief_allowed/allowed_paths/allowed_data_categories/created_at/expires_at/content_hash`, `ExecutionPolicy.id/version/network/content_hash`; disclosure/policy contracts; ADR-001/006
  - **Paths**: `crates/model-gateway/`, `crates/openai-provider/`, `crates/api/`, `tests/`
  - **Depends on**: T101
  - **Tests**: Test-first unauthorized path/category/brief, expiry, model-selected host/proxy/redirect, credential headers/arguments/environment/log canaries, and live authorization denial
  - **Acceptance**: Only granted content reaches the exact provider origin; credentials remain model-bound; tools/evaluators have no provider credential/network exception
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline tests and boundary inspection; see `evidence.md` Provider gateway; live authorization/call evidence remains T604

### Native Tool Gateway (#13)

- [x] T111 [US1] Implement native registry, canonical calls/results, and mandatory policy evaluation in `crates/tools/`
  - **FR**: FR-009, FR-010
  - **SC**: SC-002, SC-003
  - **Input**: `data-model.md` `ExecutionPolicy.id/version/filesystem/commands/approvals/limits/retention/content_hash`, `ToolCall.call_id/run_id/task_id/session_id/generation/round/candidate_revision/tool_name/tool_contract_version/arguments/idempotency_key/request_hash`, `ToolResult.call_id/request_hash/policy_decision/status/data/diagnostics/artifacts/started_at/finished_at/content_hash`; tool schemas; ADR-002
  - **Paths**: `crates/tools/`, `crates/domain/`, `tests/`, `Cargo.toml`, `Cargo.lock`
  - **Depends on**: T103
  - **Tests**: Failing registry/version/schema/argument tests, canonical hash fixtures, policy-before-dispatch ordering, denied reason/audit, adapter bypass attempts, read-only retry attempt audit, and idempotent replay
  - **Acceptance**: Every native/future connector call receives one prior policy decision and bounded auditable result; unknown tools/versions fail before dispatch
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline registry/policy/audit/retry tests; see `evidence.md` Native tools

- [x] T112 [US1] Implement confined filesystem/Git/native command tools and process lifetime controls
  - **FR**: FR-011, FR-012
  - **SC**: SC-003, SC-004
  - **Input**: `data-model.md` `ExecutionPolicy.filesystem/commands`, `ToolCall.arguments`, `ToolResult.artifacts/diagnostics`; ADR-002; existing worktree/bounded process primitives
  - **Paths**: `crates/tools/`, `crates/worktree/`, `crates/providers/`, `tests/`
  - **Depends on**: T111
  - **Tests**: Test-first absolute/traversal/symlink/hard-link/`.git`/unsafe-name/check-use races, command/environment/network denial, floods, timeout, early exit, descendants, and cancellation
  - **Acceptance**: No denied/outside effect or surviving descendant; all mutations stay in assigned canonical worktree and explicit command/environment policy
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline filesystem/Git/command/path/process/credential/network tests; see `evidence.md` Native tools

- [x] T113 [US1] Implement exact-action one-shot operator approval and atomic consumption
  - **FR**: FR-013
  - **SC**: SC-005, SC-009
  - **Input**: `data-model.md` `ApprovalGrant.approval_id/decision/tool_call_id/request_hash/run_id/session_id/generation/candidate_revision/policy_hash/operator/nonce/decided_at/expires_at/grant_hash`; approval schema; ADR-002
  - **Paths**: `crates/tools/`, `crates/api/`, `crates/cli/`, `tests/`
  - **Depends on**: T111
  - **Tests**: Test-first valid grant, mutation, replay, expiry, cross-run/session/candidate/policy, self-approval, consumption crash, and concurrent use
  - **Acceptance**: Exactly one matching approved grant authorizes one action; every other case is denied without weakening other execution checks
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline one-shot/expiry/mutation/cross-context/concurrent/intent-failure tests; see `evidence.md` Native tools; durable restart checkpoints remain #14

### Iterative Loop and Trusted Real Evaluation (#30/#31)

- [x] T201 [US1] Replace one-shot fixture flow with iterative planner/worker/reviewer model/tool rounds
  - **FR**: FR-002, FR-006, FR-014, FR-015
  - **SC**: SC-001, SC-004
  - **Input**: `data-model.md` `ModelCall.round/role`, `ToolCall.candidate_revision`, `Trajectory.rounds`; ADR-001/002; real model/tool contracts
  - **Paths**: `crates/harnesses/`, `crates/runner/`, `crates/coordinator/`, `crates/api/`, `tests/`
  - **Depends on**: T102, T103, T112, T113
  - **Tests**: Failing non-fixture task requiring at least three tool rounds; repository/tool/reviewer injection, no hardcoded fixture output/fallback, worker mutation routing, distinct candidate review
  - **Acceptance**: Real context produces a nonempty real diff through Tool Gateway; review and verification pin the exact resulting candidate and all MVP fixture suites remain valid
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline; see `evidence.md` Iterative loop

- [x] T202 [US1] Add iterative stop limits, redacted trajectory v2, and durable partial execution evidence
  - **FR**: FR-007, FR-016, FR-028
  - **SC**: SC-004, SC-007, SC-012
  - **Input**: `data-model.md` `RealRunConfiguration.budgets`, `Trajectory.id/run_id/task_id/session_id/generation/attempt/provider/model/role/harness/base_revision/candidate_revision/started_at/ended_at/rounds/artifacts/redactions/content_hash`, `EvidenceBundle.id/run_id/base_revision/current_candidate/terminal_state/configuration_hash/provider_profile_hash/policy_hash/disclosure_grant_hash/candidates/checks/reviews/repair_decisions/trajectories/model_usage/recovery_events/artifacts/known_limitations/created_at/content_hash`; trajectory/evidence contracts
  - **Paths**: `crates/harnesses/`, `crates/runner/`, `crates/evaluator/`, `crates/model-gateway/`, `tests/`
  - **Depends on**: T201
  - **Tests**: Test-first context/round/call/token/time/cost stops, cancellation, redaction/canary, pre-candidate nullable identity, ordered round replay, partial evidence
  - **Acceptance**: Every limit stops new work with stable reason and bounded evidence; trajectory v2 replay retains model/tool/candidate identity without secrets
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline; see `evidence.md` Iterative limits and trajectory

- [x] T301 [US1] Implement trusted evaluator pack v2 selection and real Rust/Node pack fixtures
  - **FR**: FR-017, FR-018
  - **SC**: SC-002, SC-006
  - **Input**: `data-model.md` `EvaluatorPack.id/version/project_kind/source_hashes/checks/capabilities/content_hash`; evaluator pack v2; ADR research D5
  - **Paths**: `crates/evaluator/`, `crates/api/`, `crates/runner/`, `verification-packs/`, `tests/`
  - **Depends on**: T202
  - **Tests**: Failing pack/source/command identity and selection tests; real Rust/Node test/lint/typecheck/build fixtures; explicit MVP fixture-only selection
  - **Acceptance**: Only operator-selected content/source-pinned packs run; candidate/model cannot replace pack identity; representative real checks execute in both project kinds
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline; see `evidence.md` Real evaluator packs

- [x] T302 [US1] Execute bounded real checks and persist candidate-pinned evaluator results/evidence
  - **FR**: FR-019, FR-020
  - **SC**: SC-004, SC-006
  - **Input**: `data-model.md` `EvaluatorResult.id/run_id/candidate_revision/pack_id/pack_version/pack_content_hash/check_id/command_identity/status/exit_code/diagnostics/output_sha256/started_at/finished_at/content_hash`; evaluator result/evidence v2
  - **Paths**: `crates/evaluator/`, `crates/coordinator/`, `crates/storage/`, `crates/tools/`, `crates/providers/`, `crates/worktree/`, `crates/api/`, `crates/cli/`, `tests/`
  - **Depends on**: T301
  - **Tests**: Test-first fixed command/environment/network/path/link/flood/timeout/descendant cases, candidate/pack mismatch, failed gate, redacted diagnostics, hash replay
  - **Acceptance**: Real failed/denied/timeout checks prevent `Run.completed`; all results bind exact candidate/pack/command and preserve useful bounded redacted diagnostics
  - **Owner**: Implementer
  - **Evidence**: Passed scoped offline; see `evidence.md` Real evaluator evidence

**Checkpoint**: US1 offline trusted evaluation evidence passed; live provider acceptance remains #38.

## Phase 4: User Story 3 - Repair Within Fixed Limits (Priority: P2, Issue #32)

**Independent Test**: One deliberately failing real check is repaired through a distinct child candidate;
every child rechecks/reviews and separate no-progress/exhaustion/late-result cases preserve immutable history.

- [ ] T311 [US3] Implement repair eligibility, bounded redacted feedback, and shared-budget child creation
  - **FR**: FR-021, FR-022
  - **SC**: SC-006, SC-007
  - **Input**: `data-model.md` `RepairDecision.decision_id/run_id/parent_candidate/trigger/eligibility/reason_code/feedback/remaining_budgets/child_candidate/created_at/content_hash`, `Candidate.candidate_revision/parent_revision/repair_sequence/origin/state/superseded_by/evidence_hash/created_at` plus lineage `run_id/base_revision/current_candidate/lineage_hash`; repair/lineage schemas; ADR-003
  - **Paths**: `crates/coordinator/`, `crates/runner/`, `crates/domain/`, `tests/`
  - **Depends on**: T302
  - **Tests**: Test-first eligible/ineligible triggers, budget/no-progress exhaustion, redacted feedback, distinct parent/child identity, repeated/late submission
  - **Acceptance**: Only eligible remaining-budget outcomes create a new immutable child; exhaustion starts no call and repeated/late results change no current state
  - **Owner**: Implementer
  - **Evidence**: Pending `evidence.md` Bounded repair

- [ ] T312 [US3] Add migration 3, immutable lineage/supersession projections, fresh verification, and evidence v2 replay
  - **FR**: FR-022, FR-023, FR-028
  - **SC**: SC-006, SC-007
  - **Input**: `data-model.md` `Candidate.state/superseded_by/evidence_hash`, `EvidenceBundle.candidates/checks/reviews/repair_decisions/recovery_events`; ADR-003/005
  - **Paths**: `migrations/`, `crates/storage/`, `crates/domain/`, `crates/coordinator/`, `crates/evaluator/`, `tests/`
  - **Depends on**: T311
  - **Tests**: Test-first additive migration/backup/replay, atomic child+supersession, fresh full checks/review, late parent, terminal immutability, exhaustion, and rollback compatibility
  - **Acceptance**: Only current non-superseded fully verified child can complete; superseded evidence is never overwritten/reused and migration 1/2 history remains intact
  - **Owner**: Implementer
  - **Evidence**: Pending `evidence.md` Candidate lineage and bounded repair

**Checkpoint**: US3 requires both successful repair and complete exhaustion/late-result evidence.

## Phase 5: User Story 4 - Inspect and Explicitly Deliver or Reject (Priority: P2, Issue #33)

**Independent Test**: Exact lineage/diff/evidence is inspectable; one candidate is accepted as a new local
branch and another as a patch, one is rejected, and all race/conflict cases leave no partial delivery.

- [ ] T321 [US4] Implement candidate lineage, diff descriptor, and evidence inspection through API/CLI v2
  - **FR**: FR-024
  - **SC**: SC-008
  - **Input**: `data-model.md` `Candidate.candidate_revision/state/evidence_hash`, `CandidateDiff.id/run_id/base_revision/candidate_revision/patch_path/sha256/created_at/content_hash`, `Trajectory.content_hash`, `EvidenceBundle.content_hash`; candidate lineage/diff/evidence and HTTP/CLI contracts
  - **Paths**: `crates/delivery/`, `crates/api/`, `crates/cli/`, `tests/`
  - **Depends on**: T312
  - **Tests**: Test-first current/superseded/rejected/failed candidate inspection, exact revision/path, patch bytes/descriptor hashes, mismatched/unknown retention cases
  - **Acceptance**: Operator can inspect every retained candidate's exact diff/evidence; no `latest` ambiguity or cross-candidate evidence substitution
  - **Owner**: Implementer
  - **Evidence**: Pending `evidence.md` Candidate inspection

- [ ] T322 [US4] Implement separate accept/reject decisions and atomic local branch/patch acceptance
  - **FR**: FR-025, FR-026
  - **SC**: SC-007, SC-008
  - **Input**: `data-model.md` `DeliveryDecision.decision_id/request_id/run_id/candidate_revision/evidence_hash/decision/outcome/destination/materialized/reason_code/operator/policy_hash/created_at/content_hash`; ADR-004; delivery/HTTP/CLI contracts
  - **Paths**: `crates/delivery/`, `crates/storage/`, `crates/worktree/`, `crates/api/`, `crates/cli/`, `tests/`
  - **Depends on**: T321
  - **Tests**: Test-first verified-only acceptance, moved base/dirty destination/existing target/races/crash/idempotency/conflict, patch atomicity, no push/merge/default-branch/hosted PR
  - **Acceptance**: One safe local branch or patch is materialized only after exact rechecks; decisions stay separate from `Run.completed` and failed attempts leave no partial output
  - **Owner**: Implementer
  - **Evidence**: Pending `evidence.md` Delivery decisions and acceptance

- [ ] T323 [US4] Implement reject/accept retention and disposable-only worktree cleanup
  - **FR**: FR-027
  - **SC**: SC-008
  - **Input**: `data-model.md` `DeliveryDecision.outcome`, `ExecutionPolicy.retention`; ADR-004
  - **Paths**: `crates/delivery/`, `crates/worktree/`, `tests/`
  - **Depends on**: T322
  - **Tests**: Test-first reject/accept retention, repeated cleanup, unrelated operator changes, non-disposable roots, symlink substitution, preserved rejected/superseded evidence
  - **Acceptance**: Cleanup removes only explicitly disposable run worktree state and never erases candidate provenance/evidence or unrelated changes
  - **Owner**: Implementer
  - **Evidence**: Pending `evidence.md` Delivery retention

**Checkpoint**: US4 accepted/rejected/retry matrix passes with zero implicit remote/publication effects.

## Phase 6: User Story 2 - Contain Untrusted Behavior (Priority: P1, Scheduled Issue #34)

**Independent Test**: The complete applicable ATK-001–022 critical-path matrix runs deterministically and
offline with canaries, audit reasons, no outside/network/credential effects, and explicit unrun future rows.

- [ ] T401 [US2] Implement and independently execute the assembled offline adversarial acceptance matrix
  - **FR**: FR-007, FR-008, FR-011, FR-012, FR-013, FR-019, FR-029
  - **SC**: SC-003, SC-004, SC-005, SC-009
  - **Input**: `threat-model.md` ATK-001–022, `checklists/security.md`, all critical-path implementation evidence
  - **Paths**: `tests/`, `benchmarks/security/`, `specs/002-real-local-execution/checklists/security.md`, `evidence.md`
  - **Depends on**: T323
  - **Tests**: Every applicable attack row, output/audit/canary assertion, offline/no-credential CI, failure-injection and late/duplicate side-effect cases
  - **Acceptance**: Every applicable critical-path attack is denied/contained with auditable evidence; unrun #14/#15 rows prevent a final full-feature verdict but are not exercised by scoped dogfood
  - **Owner**: Verifier / security evaluator
  - **Evidence**: Pending `evidence.md` Adversarial acceptance

- [ ] T402 [US2] Implement offline live-authorization and aggregate/per-run budget guard fixtures
  - **FR**: FR-031, FR-032
  - **SC**: SC-009, SC-010, SC-011
  - **Input**: `data-model.md` `BenchmarkManifest.authorization/aggregate_budget/per_run_budget`, `BenchmarkResult.budget_ledger/totals`; nested `Budget.max_provider_calls/max_input_tokens/max_output_tokens/max_elapsed_seconds/max_cost_micro_usd/currency` and `PerRunBudget.max_rounds/max_repair_attempts` are defined by `benchmark-manifest.v1.json`; ADR-006; benchmark contracts
  - **Paths**: `crates/coordinator/`, `crates/runner/`, `benchmarks/`, `tests/`
  - **Depends on**: T401
  - **Tests**: Test-first missing/expired/wrong-hash authorization, unpriced monetary cap, concurrent reservation, actual overrun, exhaustion/revocation, unrun/budget_stopped accounting, no-spend CI
  - **Acceptance**: No unauthorized or post-exhaustion new call; concurrent reservations cannot oversubscribe; all cases and actual/unknown costs remain honestly accounted
  - **Owner**: Implementer / Evaluator
  - **Evidence**: Pending `evidence.md` Live evaluation budgets

**Checkpoint**: US2 issues a scoped critical-path security verdict. Final feature security remains pending
the post-#14/#15 complete matrix.

## Phase 7: User Story 6 - Measure Usefulness Without Uncontrolled Spend (Priority: P3, Issue #35)

**Independent Test**: Frozen manifests account for all 12 cases across both owned repositories, published
metrics replay from evidence, budget/authorization holds, and one unedited candidate earns independent accept.

- [ ] T411 [US6] Freeze, authorize, execute, and independently review sintera/site dogfood benchmarks
  - **FR**: FR-031, FR-032
  - **SC**: SC-010, SC-011
  - **Input**: `evaluation-plan.md` 12 case IDs; `data-model.md` `BenchmarkManifest.id/version/mode/authorization/repositories/provider_profile_hash/model/price_profile_hash/prompt_hash/policy_hash/disclosure_grant_hash/evaluator_packs/aggregate_budget/per_run_budget/created_at/content_hash`, `BenchmarkRepository.name/url/base_revision/evaluator_pack_hash/cases`, `BenchmarkCase.id/category/brief/oracle/prompt_hash/seed/max_rounds/max_repair_attempts`, `BenchmarkResult.id/manifest_hash/started_at/finished_at/cases/budget_ledger/totals/limitations/content_hash` and case `case_id/repository/status/run_id/candidate_revision/verified/human_decision/repair_attempts/duration_seconds/input_tokens/output_tokens/cost_status/cost_micro_usd/policy_violations/evidence_hash/reason_code`; T401/T402 verdicts; exact future base revisions and price amounts
  - **Paths**: `benchmarks/`, `specs/002-real-local-execution/evidence.md`, `checklists/evaluation.md`, public benchmark reports only after separate disclosure review
  - **Depends on**: T402
  - **Tests**: Manifest freeze/hash validation, independent score recomputation, both-base evidence, coverage/accounting, budget ledger, unedited candidate review, private-code/credential publication scan
  - **Acceptance**: Both repositories have executed declared-base evidence, all cases/costs/failures/limitations are reported, and at least one real candidate is independently accepted without manual editing
  - **Owner**: Evaluator / independent maintainer
  - **Evidence**: Pending `evidence.md` Dogfooding and live evaluation budgets

**Checkpoint**: US6 practical usefulness passes or remains explicitly pending/failed coverage; offline tests
and favorable selected reruns cannot substitute for the frozen live result.

## Phase 8: User Story 5 - Resume and Diagnose Real Execution (Priority: P3, Issues #14/#15)

**Independent Test**: Every checkpoint kind restarts safely without duplicate accepted side effects, corrupt/
late state fails closed, and telemetry enabled/disabled/failing runs have identical policy and quality results.

- [ ] T501 [US5] Add migration 4 and durable model/tool/candidate/repair/delivery checkpoints with uncertain recovery
  - **FR**: FR-028
  - **SC**: SC-007, SC-012
  - **Input**: `data-model.md` `Checkpoint.checkpoint_id/run_id/sequence/generation/kind/state/request_id/idempotency_key/candidate_revision/parent_checkpoint/remaining_budgets/payload/created_at/content_hash`, `ModelResult.request_id/stop_reason/usage`, `ToolResult.call_id/request_hash/status`, `DeliveryDecision.decision_id/request_id/outcome`; ADR-005; checkpoint/events contracts
  - **Paths**: `migrations/`, `crates/domain/`, `crates/storage/`, `crates/coordinator/`, `crates/runner/`, `crates/delivery/`, `crates/api/`, `crates/cli/`, `tests/`
  - **Depends on**: T411
  - **Tests**: Test-first migration/replay/corruption, every crash boundary, pause/resume/cancel, stale/late generation, original remaining budgets, read-only retry versus uncertain mutation/provider reconciliation
  - **Acceptance**: Valid checkpoints resume exactly; unresolved non-idempotent effects never blindly repeat; cancellation releases resources and event replay reconstructs all projections
  - **Owner**: Implementer / Verifier
  - **Evidence**: Pending `evidence.md` Durable checkpoints

- [ ] T601 [US5] Add redacted local logs/traces/metrics, retention/export, and telemetry-failure isolation
  - **FR**: FR-029, FR-030
  - **SC**: SC-004, SC-009, SC-012
  - **Input**: `data-model.md` `ObservabilityRecord.id/kind/name/trace_id/span_id/run_id/task_id/session_id/request_id/tool_call_id/candidate_revision/started_at/finished_at/duration_ms/status/attributes/redactions/content_hash`; ADR-005; exact #15 dependency research/lock; observability/events/evidence contracts
  - **Paths**: `crates/observability/`, `crates/model-gateway/`, `crates/tools/`, `crates/evaluator/`, `crates/coordinator/`, `crates/delivery/`, `crates/runner/`, `crates/api/`, `Cargo.toml`, `Cargo.lock`, `tests/`
  - **Depends on**: T501
  - **Tests**: Test-first correlation/duration/metrics/replay links, encoded/multiline canary redaction, local retention/export, exporter disabled/slow/failing, basic metadata availability, post-hardening ATK rerun
  - **Acceptance**: Every external call is correlated and reconstructable, no unredacted export occurs, telemetry never controls state/gates, and complete applicable security matrix passes
  - **Owner**: Implementer / Verifier
  - **Evidence**: Pending `evidence.md` Observability and final independent review

**Checkpoint**: US5 plus the complete post-hardening ATK matrix and final FR/SC independent review are the
last feature exit gates.

## Traceability and Verification Matrix

Entries distinguish scoped #12 offline evidence from pending live and downstream evidence. Design validation
never satisfies a runtime measurement; an unrun live gate is never a pass.

| FR | SC | Tasks | Verification | Evidence |
|---|---|---|---|---|
| FR-001 | — | T001, T101 | Admission invalid-configuration and pre-side-effect tests | Offline passed #12; G1 T604 pending |
| FR-002 | — | T002, T101, T201 | Public provider composition and fixture-fallback canary | Gateway/no-fallback passed #12; iterative #30 passed offline |
| FR-003 | — | T002, T101 | Capability matrix | Offline passed #12 |
| FR-004 | — | T002, T102 | Model schema/stream/stop compatibility | Offline passed #12, including ADR-007 |
| FR-005 | — | T102 | Usage/latency/cost/retry/timeout budget tests | Offline passed #12/T603; live T604 pending |
| FR-006 | — | T002, T103, T201 | Disclosure scope and egress tests | Gateway+adapter passed #12/T602; iterative #30 passed offline |
| FR-007 | — | T103, T202, T401 | Credential environment/artifact/canary scans | Scoped adapter canaries passed #12; iterative #30 passed offline; assembled #34 pending |
| FR-008 | — | T103, T401 | Fixed provider and denied tool/evaluator network tests | Fixed-origin #12, native-tool #13, and scoped evaluator #31 passed; assembled #34 pending |
| FR-009 | — | T004, T111 | Tool registry/schema invalid dispatch | Offline #13 passed |
| FR-010 | — | T111 | Prior policy/audit ordering and bypass tests | Offline #13 passed |
| FR-011 | — | T112, T401 | Path/link/Git/race security matrix | Scoped #13 passed; assembled #34 pending |
| FR-012 | — | T112, T401 | Command/env/output/process lifetime matrix | Scoped #13 passed; assembled #34 pending |
| FR-013 | — | T003, T113, T401 | One-shot approval matrix | Scoped #13 passed; assembled #34 pending |
| FR-014 | — | T201 | Non-fixture multi-round real-context execution | Offline #30 passed |
| FR-015 | — | T201 | Tool-only mutation and candidate-pinned distinct review | Offline #30 passed |
| FR-016 | — | T202 | Round/context/token/time/cost stop matrix | Offline #30 passed |
| FR-017 | — | T301 | Trusted pack/source/command selection and substitution | Scoped offline #31 passed |
| FR-018 | — | T301 | Real Rust/Node checks and explicit fixture mode | Scoped offline #31 passed |
| FR-019 | — | T302, T401 | Evaluator isolation and failure tests | Scoped #31 passed; assembled #34 pending |
| FR-020 | — | T302, T312 | Candidate/pack identity, failed gate, redaction, replay | Scoped #31 passed; repair replay #32 pending |
| FR-021 | — | T311 | Repair eligibility/feedback/shared budget | Pending #32 |
| FR-022 | — | T311, T312 | Parent-linked immutable candidates and late/duplicate rejection | Pending #32 |
| FR-023 | — | T312 | Fresh verification, supersession, exhaustion, terminal replay | Pending #32 |
| FR-024 | — | T321 | Exact retained lineage/diff/evidence API/CLI | Pending #33 |
| FR-025 | — | T322 | Delivery idempotency/conflict and Run.completed matrix | Pending #33 |
| FR-026 | — | T322 | Base/destination race and atomic local-only materialization | Pending #33 |
| FR-027 | — | T323 | Retention and disposable-only cleanup | Pending #33 |
| FR-028 | — | T202, T312, T501 | Checkpoint crash/corruption/uncertainty/replay | Partial execution evidence #30 passed; full checkpoints #14 pending |
| FR-029 | — | T003, T401, T601 | ATK matrix before dogfood and after hardening | Pending #34/#15 |
| FR-030 | — | T601 | Correlation/redaction/export/failure/replay | Pending #15 |
| FR-031 | — | T402, T411 | Frozen manifests and reproducible full-case results | Pending #34/#35 |
| FR-032 | — | T102, T402, T411, T604 | Authorization/price/reservation/exhaustion ledger | Offline authorization/budget passed #12; live T604 and #34/#35 pending |
| — | SC-001 | T101, T201, T604 | Real multi-round diff and zero fixture fallback | No-fallback #12 and offline iterative #30 passed; live T604 pending |
| — | SC-002 | T102, T111, T301 | Compatibility accepted/rejected counts | Provider #12, native tools #13, and evaluator #31 passed |
| — | SC-003 | T111, T112, T113, T401 | Tool policy/process/security measurements | Scoped #13 passed; assembled #34 pending |
| — | SC-004 | T103, T202, T302, T401, T601 | Canary/network/export scan | Scoped adapter #12, native tools #13, iterative #30, and evaluator #31 passed; assembled/observability boundaries pending |
| — | SC-005 | T113, T401 | Approval one-shot/replay counts | Scoped #13 passed; assembled #34 pending |
| — | SC-006 | T301, T302, T311, T312 | Candidate/evidence lineage replay | Candidate-pinned real evidence #31 passed; repair lineage #32 pending |
| — | SC-007 | T202, T311, T312, T322, T501 | Limits/late/uncertain/delivery recovery | Iterative limits #30 passed; repair/delivery/recovery #32/#33/#14 pending |
| — | SC-008 | T321, T322, T323 | End-to-end delivery matrix | Pending #33 |
| — | SC-009 | T103, T113, T401, T402, T601 | Executed adversarial and live-gate evidence before dogfood plus final post-hardening rerun | Scoped #12/#13 offline checks passed; live T604 and later gates pending |
| — | SC-010 | T402, T411 | Both-repository accounting and independent acceptance | Pending #34/#35 |
| — | SC-011 | T102, T402, T411, T604 | Live ledger/usage/price reconciliation | Offline accounting passed #12; live T604 and #34/#35 pending |
| — | SC-012 | T202, T501, T601 | Replay and telemetry outcome comparison | Trajectory replay #30 passed; checkpoints/telemetry #14/#15 pending |

## Dependencies and Execution Order

```text
T001 -> T002/T003 -> T004 -> T005 -> T006 -> T007 -> T008 -> T009
T009 -> T101 -> T102 and T103
T103 -> T111 -> T112/T113
T102 + T103 + T112 + T113 -> T201 -> T202 -> T301 -> T302
T302 -> T311 -> T312 -> T321 -> T322 -> T323 -> T401 -> T402 -> T411 -> T501 -> T601
```

The normative GitHub issue order is **#29 -> #12 -> #13 -> #30 -> #31 -> #32 -> #33 -> #34 -> #35 -> #14
-> #15**. T102 and T103 can proceed in parallel after T101 only if their actual file write sets remain
disjoint; otherwise serialize them. T112 and T113 can proceed in parallel after T111 only with disjoint
files and a shared integration rerun. Documentation T002/T003 are parallel by separate artifact paths.
No downstream runtime task is started or marked complete by issue #29. Issue #38/T604 is the separate live
acceptance gate under ADR-008; it does not duplicate or silently complete any downstream implementation task.

### Independent story checkpoints

- **US1**: Real three-round diff plus trusted candidate-pinned checks/review/evidence.
- **US3**: One repaired child plus bounded exhaustion/no-progress/late-result history.
- **US4**: Exact inspection and separate local accept/reject with race/conflict safety.
- **US2**: Complete applicable offline ATK matrix; scoped #34 and final post-#14/#15 verdicts are distinct.
- **US6**: Frozen two-repository live results, full accounting/budget, and independent accepted candidate.
- **US5**: Checkpoint recovery and passive observability with identical gates and final complete security rerun.

### Implementation strategy

Issue #29 is the design/tooling MVP for this feature. The runtime MVP slice is US1 through trusted real
checks, followed by repair and delivery. Security and dogfood are explicit gates, not optional polish.
Checkpoints and full observability are deliberately implemented after the first dogfood as required by the
queue, but final feature completion cannot be claimed until their evidence and the complete security rerun
pass.

## Phase 9: Convergence

- [x] T602 CRITICAL: Enforce disclosure grant and policy inside the concrete OpenAI adapter as well as public gateway composition per FR-006 and Constitution III (missing)
- [x] T603 Preserve the caller's ModelRequest.attempt plus bounded retry offset in every attempt audit record per FR-005 (partial)
- [ ] T604 [Issue #38] Execute the separately authorized, budgeted G1 OpenAI smoke through public composition and record provider/model/usage/latency/cost evidence per SC-001 and SC-011; currently UNRUN pending operator authorization and credential (missing)

## Phase 10: Convergence

- [x] T605 Bound native list enumeration during directory traversal with a monotonic deadline and large-directory/timeout fixtures per T112, FR-010, and SC-003 (partial)
