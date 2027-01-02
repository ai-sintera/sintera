# Contracts: Real Local Execution

All JSON instance contracts use JSON Schema 2020-12, exact `schema_version`, `additionalProperties: false`,
valid examples, invalid examples, and `x-sintera` producer/consumer/compatibility/hash metadata. Unknown
major versions fail closed before execution. No schema authorizes an action by itself: canonical domain,
policy, disclosure, approval, candidate, and budget checks remain mandatory.

## Canonicalization and hash rules

- JSON documents use RFC 8785 canonicalization and SHA-256. The hash field named by each contract is
  omitted from its own canonical input. Monetary values are integer micro-USD, never binary floats.
- Artifact hashes cover exact bytes. Repository base/parent/candidate identities are full lowercase Git
  revisions. Request/grant/lineage/event hashes bind all relevant identity and policy fields.
- Raw provider headers, credentials, authorization values, hidden reasoning, and unbounded process output
  are not canonical artifacts. Trajectory/evidence/observability hashes cover normalized redacted content.
- A hash match is necessary but not sufficient. Semantic rules in `data-model.md` and each `x-sintera`
  compatibility note are normative and require runtime/contract tests.

## Contract index

| Contract | Purpose | Primary requirements / owner |
|---|---|---|
| `provider-profile.v1.json` | Fixed OpenAI Responses protocol, exact model/capabilities/optional price | FR-001–FR-005, FR-032 / #12 |
| `disclosure-grant.v1.json` | Operator-authorized provider origin, brief, paths/categories, expiry | FR-006 / #12 |
| `execution-policy.v1.json` | Filesystem, commands, environment, network, approvals, limits, retention | FR-007–FR-013, FR-019 / #12/#13 |
| `run-configuration.v1.json` | Immutable real-run composition and aggregate budgets | FR-001, FR-016, FR-021 / #12 |
| `model-request.v1.json` | Canonical role/round/content/tool/schema request and hash | FR-003–FR-008 / #12 |
| `model-event.v1.json` | Ordered provisional stream events | FR-004 / #12 |
| `model-result.v1.json` | Completed stop/messages/calls/structured output/usage/latency | FR-004–FR-005 / #12 |
| `tool-schema.v1.json` | Versioned native tool definition and side-effect metadata | FR-009 / #13 |
| `tool-call.v1.json` | Canonical action identity, parsed arguments, request hash | FR-009–FR-013 / #13 |
| `tool-result.v1.json` | Prior policy, bounded result, status, diagnostics, artifacts | FR-010–FR-013 / #13 |
| `approval-grant.v1.json` | One-shot expiring exact-action operator decision | FR-013 / #13 |
| `evaluator-pack.v2.json` | Trusted source/command-pinned Rust/Node checks | FR-017–FR-019 / #31 |
| `evaluator-result.v1.json` | Candidate/pack/check/command-pinned redacted outcome | FR-019–FR-020 / #31 |
| `candidate-lineage.v1.json` | Initial/repair parent chain, states, supersession, evidence | FR-022–FR-024 / #32 |
| `candidate-diff.v1.json` | Exact base/candidate patch descriptor and raw-byte hash | FR-024, FR-026 / #33 |
| `repair-decision.v1.json` | Eligibility, redacted feedback, remaining budgets, child | FR-021–FR-023 / #32 |
| `delivery-decision.v1.json` | Separate accept/reject/failed attempt and local materialization | FR-024–FR-027 / #33 |
| `checkpoint.v1.json` | Model/tool/candidate/repair/delivery recovery boundary | FR-028 / #14 |
| `trajectory.v2.json` | Ordered iterative rounds and nullable pre-candidate identity | FR-014–FR-016, FR-028 / #30/#14 |
| `evidence-bundle.v2.json` | Candidate-history, partial-terminal, real checks/review/usage evidence | FR-020–FR-023, FR-028 / #31/#32/#14 |
| `benchmark-manifest.v1.json` | Frozen owned-repository cases, authorization, identities, budgets | FR-031–FR-032 / #35 |
| `benchmark-result.v1.json` | Full-case accounting, independent delivery, ledger, limitations | FR-031–FR-032 / #35 |
| `observability-record.v1.json` | Derived redacted log/span/metric with correlation/duration | FR-030 / #15 |
| `real-execution-events.v1.json` | Real-execution type set using existing event hash-chain semantics | FR-004–FR-032 / all |
| `http.yaml` | Additive loopback API v2 for real runs, inspection, and delivery | FR-001, FR-024–FR-027 / #12/#33 |
| `cli.yaml` | CLI v2 preserving v1 commands and adding candidate/benchmark operations | FR-001, FR-024–FR-027, FR-031–FR-032 |

Reused without modification: `specs/001-mvp/contracts/run.v1.json`, `events.v1.json`, task/lease contracts,
and existing deterministic provider/fixture/evaluator/trajectory/evidence v1 contracts. `Run.completed`
keeps its verified-only meaning. Real runs select v2 evaluator/trajectory/evidence contracts explicitly;
MVP replay continues to select v1.

## Real event payload map

| Event type | Payload validation |
|---|---|
| `model.call.prepared/completed/failed` | Model request/result hash, stop/error, usage/budget identity; no raw stream |
| `tool.call.evaluated/intent_recorded/completed` | Tool call/result and policy/approval hashes in execution order |
| `approval.granted/consumed` | Approval grant hash, request hash, nonce/consumption identity |
| `evaluation.completed` | Evaluator result hash and exact candidate/pack/check identity |
| `candidate.created/verification_completed/superseded` | Candidate lineage event with parent/current/evidence identity |
| `repair.decided` | Repair decision hash, parent/child, remaining budgets |
| `delivery.attempted/decided` | Delivery request/decision hash and destination preconditions |
| `checkpoint.recorded` | Checkpoint hash/sequence/generation/state |
| `benchmark.authorized/budget_recorded` | Manifest hash, authorization/expiry, reservation/actual ledger identity |

## Operator API and CLI

`http.yaml` is OpenAPI 3.1 and additive under `/v2`; it binds to the operator-configured loopback origin,
not a remote multi-user service. Every mutation requires `Idempotency-Key`. Configuration contains secret
references only. Diff/evidence endpoints pin the path revision and return exact artifact hashes.

`cli.yaml` is CLI manifest v2. Existing `execute`, `run`, `status`, `pause`, `resume`, `cancel`, and skill
commands retain their zero/nonzero semantics. `run --provider openai` requires explicit configuration;
without real configuration it never falls back. Candidate accept/reject only affects delivery records.
Benchmark zero requires the declared benchmark gates; failed/unrun cases cannot be hidden by a zero result.

## Stable errors and negative fixtures

The stable code catalog is in `data-model.md`. At minimum, negative tests cover unknown versions/fields/
tools, missing provider configuration/capabilities, invalid stops/JSON/streams, disclosure/network/credential
violations, traversal/link/`.git`/unsafe commands, approval replay/expiry/mutation, evaluator substitution,
candidate/pack mismatch, stale/late generations, corrupt checkpoints, base/destination races, delivery
conflicts, unauthorized live mode, unpriced monetary caps, and budget exhaustion.

Schema invalid examples prove structural rejection. Runtime security and semantic invariants—such as
completed requiring all gates, exactly one matching approval use, benchmark totals recomputing, and no
unknown credential fields being exported—require the implementation tests assigned in `tasks.md`; the
presence of a JSON Schema alone is not evidence of those behaviors.
