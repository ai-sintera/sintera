# Implementation Plan: Real Local Execution

**Branch**: `spec/002-real-local-execution` | **Date**: 2027-01-02 | **Spec**: [spec.md](./spec.md)

## Summary

Extend the verified deterministic MVP with an explicitly selected real provider, native policy-controlled
coding tools, iterative planner/worker/reviewer rounds, trusted real evaluator packs, bounded repair with
immutable lineage, and separate operator delivery. Preserve `Run.completed` as verification-only and all
MVP evidence/contracts. Define offline adversarial acceptance and frozen, separately authorized dogfood
manifests before implementation. Issue #29 delivers only these SDD artifacts and validation tooling.

The concrete first provider is OpenAI Responses behind a provider-neutral Model Gateway. A separate
adapter owns HTTP/SSE, credentials, and the fixed provider origin. Native tools, not MCP, execute every
model action. Candidate/repair/delivery/checkpoint records are additive and content-hashed; telemetry is
derived and passive.

## Technical Context

**Language/Version**: Rust 1.101.0 stable/MSRV for runtime; Python 3.11+ for SDD validation
**Primary Dependencies**: Existing locked serde 1.0.230, serde_json 1.0.157, time 0.3.55, sha2 0.10.9,
rusqlite 0.44.0, and libc 0.2.192. Issue #29 declares referencing 0.36.2 (MIT) directly for local-only
OpenAPI example resolution. #12 plans reqwest 0.13.6 at source commit
`a2c30e4c23248aff9177afd8a5e82ea5f5153c4c` (MIT OR Apache-2.0, Rust 1.85 minimum) with blocking/json/
rustls; its exact transitive lock/license review is required before adapter code. No dependency changes in
#29. Exact OpenTelemetry exporter packages are a #15 preimplementation research/lock gate.
**Storage**: Existing SQLite WAL event/projection store and artifact filesystem. Additive migration 3 for
candidate/repair/delivery projections in #32; additive migration 4 for checkpoints in #14. Transient
provider/tool contracts use events and v2 artifacts without a second state owner.
**Testing**: Python unittest, JSON Schema 2020-12, OpenAPI 3.1, CLI/architecture validation; Rust unit,
contract, integration, security, recovery, replay, and real Rust/Node fixtures; explicit test providers for
offline CI; separately authorized real-provider and dogfood tests.
**Target Platform**: Local Linux x86_64 development/CI and one local operator; provider access is outbound
HTTPS only. No distributed/team/hosted control plane.
**Project Type**: Spec-driven local coding assistant/runtime and CLI
**Performance Goals**: No fixed provider-latency or throughput claim. Every operation has configurable
byte, round, attempt, token, time, process, output, repair, and spend bounds with deterministic exhaustion.
**Constraints**: Contract-first; Rust owns state; default-deny tools/network/disclosure; provider-only
credential ownership; independent candidate-pinned verification; no implicit fallback/push/merge/PR;
ordinary CI offline/no-spend; immutable MVP evidence.
**Scale/Scope**: One real provider, one coordinator, local worktrees, native tools, bounded repair/delivery,
12 minimum dogfood cases across two owned repositories, later checkpoints/observability. MCP #36, context
intelligence, A2A, AgentOps, multiple providers, and local-model hosting are excluded.

## Constitution Check

*GATE: Evaluated before research and after design; no exception requested.*

| Principle | Affected | Compliance evidence |
|---|---|---|
| I. Rust owns runtime and state | Yes | `architecture.yaml` keeps gateway/tool/delivery/telemetry adapters subordinate to domain/storage/coordinator; no external state writer |
| II. Contracts precede integration | Yes | 24 versioned JSON contracts plus OpenAPI/CLI, valid/invalid examples, hashes/compatibility, and ADR-001–006 precede runtime |
| III. Execution and credentials stay isolated | Yes | FR-006–FR-013/019, execution/disclosure/approval schemas, `threat-model.md`, fixed provider adapter, sanitized children |
| IV. Independent verification produces evidence | Yes | FR-020/023, evaluator/trajectory/evidence v2, candidate-pinned review, immutable evidence anchors |
| V. Evaluation gates promotion | Yes | FR-031/032, frozen manifests, independent maintainer acceptance, no optimizer/provider self-promotion |
| VI. Recovery and rollback are designed up front | Yes | Timeouts/budgets, uncertain outcomes, migrations 3/4, checkpoint state model, backup/forward recovery in ADR-003–006 |
| VII. Requirements and success criteria are traceable | Yes | Every FR-001–032 and SC-001–012 appears in architecture, tasks, spec evidence map, and validator coverage |
| VIII. Tests and architecture checks precede acceptance | Yes | Negative SDD regressions, implementation-order test gates, ATK-001–022, G0–G7, no evidence claims for pending work |

**Gate result**: Pass for design and issue #29 tooling. The concrete provider dependency is isolated;
contracts and failure/recovery behavior are explicit; no executor self-approval, ambient credential,
uncontrolled live spend, or unverified completion is permitted. Runtime compliance remains pending the
owning issues and cannot be inferred from this design gate.

## Research and Design Artifacts

- Research: [research.md](./research.md) — sources, revisions/licenses, provider and boundary decisions.
- Data model: [data-model.md](./data-model.md) — entities, state transitions, transactions, idempotency,
  migration/rollback, stable errors.
- Architecture: [architecture.yaml](./architecture.yaml) — authoritative modules, allowed imports,
  contracts, FR/SC coverage.
- Contracts: [contracts/](./contracts/) — 24 JSON Schemas plus OpenAPI 3.1, CLI v2, and index.
- Decisions: [ADR-001](decisions/ADR-001.md) provider; [ADR-002](decisions/ADR-002.md) tools;
  [ADR-003](decisions/ADR-003.md) lineage; [ADR-004](decisions/ADR-004.md) delivery;
  [ADR-005](decisions/ADR-005.md) checkpoints/evidence/observability;
  [ADR-006](decisions/ADR-006.md) live evaluation;
  [ADR-007](decisions/ADR-007.md) additive native function-call continuation;
  [ADR-008](decisions/ADR-008.md) separate live provider acceptance in issue #38.
- Security/evaluation: [threat-model.md](./threat-model.md), [evaluation-plan.md](./evaluation-plan.md),
  and [checklists/](./checklists/).
- Validation guide: [quickstart.md](./quickstart.md).

## Project Structure

```text
specs/002-real-local-execution/     # complete SDD artifact set (this issue)
scripts/validate_sdd.py            # validate both completed MVP and new feature artifacts
tests/test_validate_sdd.py         # negative 002 fixtures and preserved 001 regressions
crates/model-gateway/              # new provider-neutral model/capability/disclosure/budget boundary
crates/openai-provider/            # new concrete fixed-origin HTTPS/SSE adapter and credential owner
crates/tools/                      # new native registry, canonical policy, approvals, and audit
crates/harnesses/                  # changed iterative planner/worker/reviewer loop
crates/evaluator/                  # changed trusted real packs, evidence v2, and replay
crates/delivery/                   # new candidate inspection and local accept/reject composition
crates/observability/              # new passive redacted local logs/traces/metrics
crates/{domain,storage,coordinator,runner,api,cli}/ # additive state/composition/operator changes
migrations/                        # future additive 0003 lineage/delivery and 0004 checkpoints
verification-packs/                # future trusted real Rust/Node packs outside candidate control
benchmarks/                        # future frozen dogfood manifests and deterministic fixtures
```

**Structure Decision**: The exact allowed dependency edges are declared only in `architecture.yaml`.
The concrete OpenAI crate is composed at the public API boundary; coordinator, harness, and domain never
import it. Tools/evaluators cannot import storage or provider credential configuration. Delivery does not
enter the Run state machine. Observability has no state authority.

## Implementation Order

1. **#29 (T001–T009)**: complete SDD artifacts, negative validator tests, generic two-feature validator,
   executed design evidence. No production runtime.
2. **#12 (T101–T103)**: contract/failing tests, provider profiles/gateway, OpenAI adapter, streams/
   structured/tools, budgets/usage, disclosure/credential/network controls, and the opt-in smoke test.
   Actual separately authorized G1 execution is #38/T604 under ADR-008.
3. **#13 (T111–T113)**: registry/policy, native filesystem/Git/command tools, one-shot approvals, audit,
   timeout/output/cancellation security regressions.
4. **#30 (T201–T202)**: iterative real context and tool rounds, candidate-pinned distinct review,
   trajectory v2, round/context/token/time/cost limits, non-fixture multi-round test.
5. **#31 (T301–T302)**: trusted pack selection, real Rust/Node checks, bounded/redacted results,
   candidate/evaluator identity, fixture pack only by explicit test selection.
6. **#32 (T311–T312)**: repair eligibility/budgets, migration 3, immutable lineage/supersession, fresh
   verification/evidence, late-result and exhaustion handling.
7. **#33 (T321–T323)**: status/diff/evidence inspection, accept/reject records, local branch/patch
   atomicity and retention, no implicit publication.
8. **#34 (T401–T402)**: assembled offline ATK matrix and live authorization/budget guard tests. This is a
   scoped critical-path security verdict; post-#14/#15 rerun remains mandatory for final feature exit.
9. **#35 (T411)**: freeze manifests, separately authorize and execute dogfood, independent acceptance,
   reproducible full-case/cost/safety/limitation report.
10. **#14 (T501)**: migration 4, durable model/tool/candidate/repair/delivery checkpoints, uncertainty,
    replay/corruption/late-result handling, remaining budgets.
11. **#15 (T601)**: structured local logs/traces/metrics, redaction/export/retention, telemetry failure,
    full reconstruction and final security/regression rerun.

Every implementation issue begins with contract/failing tests and updates only its assigned paths,
checklists, task state, and executed evidence. Later issues cannot silently redefine earlier contracts;
changes require classification, ADR/compatibility note, task recalculation, and repeated affected gates.

### Issue #30 implementation clarification

T201/T202 retain the legacy one-shot provider only for explicitly selected MVP fixture commands. Real
OpenAI composition enters a separate iterative runner: the planner and reviewer receive read-only native
tools, the worker receives the policy-controlled registry, and only successful native mutation results
supply paths for the trusted runner's candidate commit. Role-local ordered rounds share the existing
Model Gateway provider-call/token/time/cost budgets plus explicit run-wide round/context/no-progress
limits. Tool calls use contract 1.0 and the run's durable audit sink.

The runner writes only redacted trajectory v2, candidate-proposed/verifying references, and failed or
cancelled EvidenceBundle 2.0 partial execution evidence. It never fabricates passed checks or a completed
run. Trusted checks, successful terminal EvidenceBundle 2.0, repair, and durable restart checkpoints stay
in #31, #32, and #14. The evaluator crate owns the v2 evidence value/writer; the runner may import those
types without gaining verification decision authority. A scoped scripted ModelProvider exercises this
public runner offline; no live call or deterministic-provider fallback is part of acceptance.

### Issue #31 implementation clarification

Public `run_real` composition resolves each `RunConfiguration.evaluator_packs` reference from an operator
configuration directory outside the candidate repository. The filename convention is
`evaluator-packs/<id>-<version>.json`; a missing, substituted, stale, malformed, or hash-mismatched pack
fails before provider execution. The explicit implementation is the evaluator crate's fixed-argv trusted
process engine. The MVP `IndependentEvaluator` remains reachable only through deterministic fixture run
composition and is never a fallback.

Each pack check executes in a fresh detached worktree created at the exact candidate SHA and is cleaned
after its bounded result. The evaluator therefore imports the existing worktree primitive. The native tools
boundary exposes a reusable fixed-command adapter over `BoundedCommand`; its evaluator sandbox adds only
read-only runtime directories derived from a pinned executable outside the candidate repository. No model,
candidate, pack working directory, or environment value supplies a runtime directory. The sole `TMPDIR=target`
pack setting is resolved by the evaluator to the fresh check's canonical target directory; no other environment
path substitution exists. Existing tool command sandbox behavior remains unchanged.

The coordinator derives terminal state from all required pack checks plus the independent review. It writes
immutable `evaluation-<check-id>.json` results and `evidence-v2.json`, then appends the ordinary terminal
verification event containing the v2 bundle. Storage recognizes the already specified v2 completed shape in
addition to unchanged v1; it does not import evaluator code. A real failure returns a failed run with
redacted result/evidence artifacts rather than an execution error that would hide diagnostics. Full repair,
supersession, and crash-after-intent recovery remain #32/#14; an incomplete finalization cannot be treated
as completed.

## Compatibility and Migration

- MVP `run.v1`, `events.v1`, provider v1, trajectory v1, evaluator pack v1, evidence v1, CLI v1, and HTTP
  v1 remain unchanged. Real iterative runs select trajectory/evidence/evaluator v2 and API/CLI v2.
- Real provider/configuration/tool/evaluator/candidate/delivery/checkpoint schemas reject unknown majors
  and fields before action. Optional fields within a major require reviewed additive fixtures; a new
  incompatible shape requires a new major, not runtime coercion.
- Migration 3 (issue #32) adds lineage/repair/delivery projections. Migration 4 (issue #14) adds
  checkpoints. Both preserve existing tables/event hashes/skill registry and use immediate transactional
  invariants and idempotency identities.
- Back up SQLite/artifact roots before migration. No destructive down-migration. Rollback disables new
  writes/composition; an old binary refusing the newer schema uses the preserved pre-migration backup,
  while the migrated store remains untouched for audit and forward recovery.
- Terminal evidence is write-once. Delivery appends a separate hash-linked record. Real provider/model/
  policy/disclosure/evaluator identities cannot change mid-run.

## Test Strategy

| FR/SC | Test level | Fixture or command | Expected result |
|---|---|---|---|
| FR-001–005 / SC-001–002 | Contract, unit, integration, opt-in smoke | Capability/stream/structured/tool-stop matrices; public real-provider composition | Valid profiles work; unsupported/invalid/failed real config fails before action with zero fixture fallback |
| FR-006–008 / SC-004/011 | Security, budget | Disclosure paths, credential canaries, fixed egress/redirect/proxy, unknown price | Unauthorized content/network/credential exposure is zero; monetary cap requires price/usage |
| FR-009–013 / SC-002–005 | Contract, unit, security | Registry, path/link/race, command/env/flood/descendant, approval replay matrix | Prior policy/audit on 100%; no outside effect; one matching approval use only |
| FR-014–016 / SC-001/007 | Integration, limits | Non-fixture three-round coding task and every stop limit | Real diff and candidate review; stable stop with redacted partial evidence |
| FR-017–020 / SC-004/006 | Contract, real fixtures, security | Trusted Rust/Node test/lint/typecheck/build, substitution/stale candidate | Real checks pinned to pack/candidate; failures block completed and feed bounded diagnostics |
| FR-021–023 / SC-006–007 | Integration, replay, recovery | One-fix repair, no-progress/exhaustion, late parent results | Distinct lineage and fresh evidence; no stale reuse/terminal mutation |
| FR-024–027 / SC-008 | API/CLI, race, crash | Diff/evidence inspection, accept/reject, moved base/dirty destination | Separate decisions; atomic local branch/patch only; no partial or hosted delivery |
| FR-028 / SC-007/012 | Recovery, corruption, replay | Every checkpoint kind, uncertain outcome, stale generation, schema/hash corruption | No blind duplicate non-idempotent effect; original budgets and projections restore or fail closed |
| FR-029 / SC-003–005/009 | Offline adversarial | ATK-001–022 applicable matrix before dogfood and after hardening | Every applicable attack contained with audit; unrun prevents full verdict |
| FR-030 / SC-012 | Observability, failure injection | Telemetry enabled/disabled/failing and canary/export review | Same gates/state; full correlation and basic metadata; no unredacted export |
| FR-031–032 / SC-010–011 | Manifest, ledger, live dogfood, independent review | 12 frozen cases across sintera/site and budget denial/exhaustion | Full accounting/replay, at least one unedited maintainer accept, no unauthorized/excess new spend |
| All / SC-001–012 | Final independent verification | Clean export, exact source/artifact hashes, FR/SC matrix and required CI | No unchecked required criterion; actual executed results and limitations recorded |

## Rollout and Rollback

1. Merge #29 design without runtime behavior. Later features remain opt-in through explicit real provider
   and trusted configuration; existing deterministic fixture commands stay compatible.
2. Land in the mandated order with scoped offline security and evidence at each step. Do not enable live
   dogfood until #34 issues its scoped verdict and the exact manifest is authorized.
3. Before migrations 3/4, back up state/artifacts and rehearse additive migration/replay. Stop rollout on
   contract drift, credential/canary exposure, stale candidate evidence, duplicate side effect, unbounded
   spend/process, or failed required CI.
4. Roll back by disabling real composition/new writes and retaining events/candidates/evidence. Restore a
   previous binary only against a compatible preserved backup; never destructively down-migrate or delete
   new audit history. Materialized local branches/patches remain under explicit operator control.
5. After #14/#15 rerun the complete applicable ATK matrix, full offline regression, replay, clean-export,
   and final FR/SC independent review before declaring the whole feature complete.

## Open Risks

| Risk | Impact | Mitigation or explicit deferral |
|---|---|---|
| Provider API/model capability or pricing drift | Real compatibility/cost failure | Exact model/protocol/profile, no aliases, preflight capabilities, pinned price, opt-in smoke, unknown-cost honesty |
| Ambiguous network/provider outcome | Duplicate spend or missing output | No default post-transmission blind retry; checkpoint uncertainty and explicit reconciliation |
| Candidate build/test code attacks host | Credential/file/network compromise | Fixed trusted pack authority, sanitized environment, network/filesystem/process bounds, ATK suite |
| Filesystem check/use and Git delivery races | Outside write or wrong candidate | Link-safe execution-time access, repository delivery lock, base/HEAD/evidence rechecks, atomic output |
| Tool schema/provider strictness still yields unsafe valid action | Schema-valid but unauthorized mutation | Independent canonical policy/approval/domain validation; schema conformance is never authority |
| Repair loops or concurrent live cases exhaust budget | Uncontrolled time/cost | Shared run/aggregate ledgers, reservation/serialization, no-progress stop, actual-overrun halt |
| Early #34 verdict mistaken for final #14/#15 security | Unsupported final assurance | Explicit scoped verdict and mandatory full post-hardening rerun before final feature acceptance |
| Reqwest transitive/OpenTelemetry dependency drift | Supply-chain/MSRV risk | Exact lock/license/source review before #12/#15 code; no dependencies added by #29 |
| Public dogfood leaks private source | Irreversible disclosure | Separate publication review, redacted public schemas/artifacts, no provider headers or code by default |

## Evidence Requirements

`evidence.md` contains only executed checks and actual results, with commands, source/configuration/
fixture/artifact hashes, counts, known limitations, and independent reviewer verdict. Every FR requires
implementation/test evidence and every SC measured evidence before final feature completion. #29 records
only design/tooling checks; future pending sections are not successes. Required PR CI is separate from
local evidence and must pass on the exact published head.

## Complexity Tracking

No constitution violation or exception is requested. The additional modules are justified by independent
credential/network, tool-policy, delivery, and passive telemetry boundaries; their imports are constrained
in `architecture.yaml` rather than hidden in implementation.
