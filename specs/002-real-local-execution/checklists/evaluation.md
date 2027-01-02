# Evaluation Checklist: Real Local Execution

**Feature**: [spec.md](../spec.md)
**Plan**: [evaluation-plan.md](../evaluation-plan.md)

## Evaluation-first design

- [x] G0–G7 define timing, inputs, owners/separation, and pass conditions before runtime implementation.
- [x] Twelve minimum dogfood case IDs cover six categories in each owned repository.
- [x] Verified success, human acceptance, coverage, repair, resource, safety, and delivery metrics have explicit accounting.
- [x] Frozen-manifest authorization, pricing, reservation, reconciliation, and exhaustion semantics are defined.
- [x] `unrun`, `budget_stopped`, failure, rejection, and unpriced cost cannot be reported as passes.

## Offline and opt-in provider evidence

- [ ] All valid/invalid schema and compatibility fixtures pass (G0, SC-002).
- [ ] Opt-in real provider smoke runs through public composition and records usage/latency/cost status (G1).
- [ ] Missing real configuration never invokes the deterministic fixture (SC-001).
- [ ] Non-fixture multi-round execution produces a real diff with at least three tool rounds (G2, SC-001).
- [ ] Real Rust and Node packs execute declared checks and preserve candidate-pinned diagnostics (G3).
- [ ] Deliberate check failure is repaired once within budget and exhaustion stops further work (G3, SC-006/007).

## Delivery, recovery, and security

- [ ] Exact diff/evidence inspection and accept/reject matrix passes without implicit publication (G4, SC-008).
- [ ] Complete applicable adversarial matrix passes before dogfood and again after #14/#15 (G5, SC-009).
- [ ] Checkpoint crash/replay/uncertainty cases restore original remaining budgets and reject late results (G4/G7).
- [ ] Telemetry enabled/disabled/failing runs have identical policy and quality outcomes (G7, SC-012).

## Live dogfood authorization and execution

- [ ] Exact `sintera` and `site` base revisions, briefs, oracles, prompts, packs, profiles, and policies are frozen in manifests.
- [ ] Authorization binds each manifest hash, disclosure grant, expiry, per-run budget, and aggregate budget.
- [ ] Price/usage support the monetary cap; no unpriced profile claims cap enforcement.
- [ ] Both repositories have executed benchmark evidence against the declared bases (SC-010).
- [ ] All 12 cases have explicit accounting and every published score independently replays.
- [ ] At least one real candidate receives independent maintainer acceptance without manual editing.
- [ ] Costs, latency, repairs, failures, rejected cases, unsafe behavior, and limitations are reported alongside success.
- [ ] Public artifacts contain no live credential, private code, provider header, or unapproved diff.

## Final feature evidence boundary

- [ ] Every FR has implementation/test evidence and every SC has measured evidence in `evidence.md`.
- [ ] Independent verifier records exact source/artifact hashes and distinguishes scoped from final acceptance.
- [ ] No specification-only or offline result is presented as a real-provider, live-budget, or dogfood success.
