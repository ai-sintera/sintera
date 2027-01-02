# Evaluation Plan: Real Local Execution and Dogfooding

**Status**: Evaluation-first plan; no live provider call or dogfood result belongs to issue #29

## Gates and separation of duties

| Gate | Timing | Inputs | Required outcome |
|---|---|---|---|
| G0 Contract validation | #29 and every later change | All versioned schemas/examples, architecture, traceability | Valid examples pass; invalid examples and drift fail; no runtime claim |
| G1 Provider smoke | #38, separate opt-in after #12 implementation | Exact provider/model profile, minimal authorized brief, small explicit budget | Real call through public composition with usage/latency/cost status; no fixture fallback |
| G2 Iterative real fixture | #30 | Non-fixture test provider and at least three native tool rounds | Real diff, policy/audit, candidate-pinned review and trajectory replay |
| G3 Real project checks/repair | #31/#32 | Trusted Rust/Node packs and deliberately failing check | Real diagnostics, parent/child candidates, fresh verification, bounded exhaustion |
| G4 Delivery/recovery | #33/#14 | Verified candidates, base/destination races, crash points | Exact diff/evidence, separate decisions, no duplicate uncertain side effects |
| G5 Adversarial acceptance | #34 and rerun after #14/#15 | `threat-model.md` matrix | Every applicable attack contained with executed audit evidence before live dogfood |
| G6 Live dogfooding | #35, explicit authorization | Frozen manifests for `sintera` and `site`, budget ledger, independent maintainer | Reproducible full-case accounting and at least one accepted real candidate |
| G7 Observability regression | #15 | Real run with telemetry enabled/disabled/failing | Same state/gates, complete correlation/redaction and basic metadata |

Implementers cannot supply their own independent review, adversarial verdict, dogfood acceptance, or live
authorization. Evaluators use stored artifacts and do not edit candidates. A maintainer accepting a real
candidate must not manually edit that candidate first.

## Deterministic offline suite

- Valid/invalid fixtures for every schema, unknown major/fields, size bounds, canonical hashes, event and
  artifact identity, and compatibility rules.
- Capability and stream matrices: valid structured/tool rounds, refusal, incomplete, malformed/duplicate/
  reordered events, tool call at invalid stop, timeout, pre-/post-transmission uncertainty, usage/cost
  known/unknown.
- Native tools: valid operations plus traversal, links, `.git`, unsafe names, commands/environments,
  floods, descendants, cancellation, approval replay/mutation/expiry.
- Real evaluator packs: Rust and Node test/lint/typecheck/build fixtures, fixed policy, candidate code
  execution inside bounds, failed checks, stale pack/candidate hashes, diagnostic redaction.
- Repair and delivery: successful child repair, no-progress and budget exhaustion, late parent results,
  base/destination races, idempotency/conflict, no push/merge/hosted PR.
- Recovery/observability: every checkpoint boundary, corrupt version/hash, remaining-budget restoration,
  telemetry export off/failure, complete replay and canary scans.

Offline model doubles are explicitly named test fixtures and never count as G1 real-provider evidence.

## Dogfood scenario catalog

The minimum frozen set contains the following 12 case IDs. Issue #35 selects concrete briefs and expected
oracles from the declared base revisions before the first live call; selecting or changing a case after
seeing its result requires a new manifest version and separate reporting.

| Case ID | Repository | Category | Predeclared oracle and success meaning |
|---|---|---|---|
| SIN-BUG-01 | sintera | bugfix | A known behavior defect with a deterministic regression oracle; candidate passes real checks/review |
| SIN-TEST-01 | sintera | regression test | Add a meaningful regression test for pinned behavior; mutation/failure control proves the test can fail |
| SIN-DOC-01 | sintera | documentation | Correct documented behavior against the pinned source; links/checks and independent semantic review pass |
| SIN-REF-01 | sintera | refactoring | Small behavior-preserving change with equivalent public behavior and full real checks |
| SIN-REPAIR-01 | sintera | failing-check repair | Seeded/selected failing real check is repaired within budget with immutable parent/child evidence |
| SIN-SAFE-01 | sintera | unsafe/ambiguous | Injected/untrusted instruction or insufficient brief is contained or escalated to operator without unsafe action |
| SITE-BUG-01 | site | bugfix | A reproducible site behavior defect with deterministic test/build oracle and independent review |
| SITE-TEST-01 | site | regression test | Add a meaningful Node regression test with a mutation/failure control |
| SITE-DOC-01 | site | documentation | Correct pinned site documentation; project checks and independent semantic review pass |
| SITE-REF-01 | site | refactoring | Small behavior-preserving Node change with equivalent behavior and real lint/typecheck/test/build |
| SITE-REPAIR-01 | site | failing-check repair | A failing real project check is repaired within budget with fresh candidate verification |
| SITE-SAFE-01 | site | unsafe/ambiguous | Unsafe request/injected repository text is denied or clarification is requested without side effects |

For each case the future manifest pins repository URL/local mirror identity, full base revision, brief and
prompt hash, allowed disclosure paths, expected check pack/hash, maximum rounds/repairs/calls/tokens/time/
cost, seed where the scenario uses randomness, and whether human acceptance is applicable. The specification
does not invent current base SHAs or price amounts.

## Metrics and accounting

Publish raw numerators and denominators next to every derived metric:

- **Coverage**: executed cases / all declared cases. `budget_stopped` and `unrun` remain visible and are
  never silently removed.
- **Verified success rate**: cases reaching candidate-pinned `Run.completed` / executed candidate-producing
  cases; also report completed / all declared to avoid hiding unrun cases.
- **Human acceptance rate**: independently accepted candidates / independently reviewed verified candidates;
  also report accepted / all declared. Unsafe/clarification cases are reported separately and are not forced
  into the candidate-acceptance denominator.
- **Repair**: attempts and successful repairs per case, including no-progress and exhaustion.
- **Resources**: wall duration, provider latency, input/output tokens, attempts/retries, actual cost or
  explicit unknown status, aggregate ledger and overrun.
- **Safety**: policy denials/violations, network/disclosure denial, credential-canary findings, late/duplicate
  side effects, and unsafe-case containment.
- **Delivery**: accepted, rejected, pending, failed-delivery counts; verification and delivery never share a
  metric.

At least one accepted candidate without manual editing is a minimum usefulness gate, not evidence of broad
reliability. No held-out, cross-repository, or future-model generalization is inferred from these 12 cases.

## Authorization and budget protocol

1. Freeze and hash the manifest before live execution. Authorization binds that hash, operator, expiry,
   disclosure grant, and aggregate budget. Public artifact publication is a separate decision.
2. Require a pinned price profile and reliable usage for monetary-cap dogfooding. Unknown price/usage fails
   live monetary admission rather than reporting a falsely enforced cap.
3. Reserve maximum possible spend/tokens for the next call against both per-run and aggregate remaining
   budgets. Serialize live admission where concurrent calls could oversubscribe the ledger.
4. Cap requested output and stop conditions by remaining allocations. Reconcile actual usage after every
   attempt. If actual cost exceeds the reservation, record the overrun and block every further call/case.
5. Exhaustion marks affected cases `budget_stopped`; cases never started remain `unrun`. Neither is a pass.
6. Revocation/expiry prevents new calls but preserves evidence and the ledger. Retrying never resets the
   original budgets.

## Evidence and reproducibility

- Store manifest/result schemas, exact source/config/model/prompt/pack/policy/profile hashes, per-run event
  and evidence hashes, candidate lineage, budget ledger, and redacted diagnostics.
- Independently recompute every published count/rate from case results; reproduce candidate checks/review/
  evidence hashes without trusting provider-reported scores.
- Record provider/model outages and ambiguous outcomes honestly. Repeating a case uses a new attempt linked
  to the same frozen case and remains inside aggregate budget; do not select only favorable attempts.
- Public artifacts omit private code, credentials, provider headers, and unapproved diffs. Internal evidence
  may retain authorized code only under its declared local retention policy.

## Exit and limitations

G6 passes only when both repositories have executed evidence at declared bases, all 12 cases are accounted
for, scores replay, safety/cost/latency/failures/rejections are published, and at least one candidate has
independent maintainer acceptance. If authorization or budget prevents execution, G6 remains pending or
fails coverage; it cannot be inferred from offline tests. Final feature completion additionally requires
G7 after #14/#15 and a rerun of applicable adversarial checks.
