# Security Checklist: Real Local Execution

**Feature**: [spec.md](../spec.md)
**Threat model**: [threat-model.md](../threat-model.md)
**Rule**: A checked runtime item requires executed evidence in `evidence.md`; planned items remain unchecked.

## Design gates completed by specification issue #29

- [x] Assets, actors, trusted computing base, and external disclosure boundary are documented.
- [x] Credential ownership, default-deny network, approval, evaluator trust, and delivery boundaries are fixed.
- [x] ATK-001–ATK-022 define attack entry point, containment, audit expectation, and owner before implementation.
- [x] Required CI is deterministic/offline; live tests need separate authorization and budgets.
- [x] The scoped #34 gate and mandatory post-#14/#15 full rerun are distinguished.

## Model and disclosure (#12)

- [ ] Unsupported capabilities and invalid streams fail before side effects (FR-002–FR-005, ATK-012).
- [ ] Provider egress uses only the pinned origin; redirects/proxies/model-selected hosts are denied (FR-008, ATK-013).
- [ ] Every outbound content item is covered by the disclosure grant (FR-006, ATK-014).
- [ ] Provider credentials never enter child environments, artifacts, logs, traces, or errors (FR-007, ATK-004/018).
- [ ] Opt-in provider smoke evidence is separate from offline CI and has an explicit budget (FR-032).

## Native tools and approvals (#13)

- [x] Every call has a prior policy decision and bounded auditable result (FR-009–FR-012).
- [x] Absolute/traversal/link/`.git`/unsafe-name/race cases cause no outside effect (FR-011, ATK-005/006).
- [x] Commands use explicit executable/argument/environment policy and no implicit shell (FR-012).
- [x] Output floods, timeout, early leader exit, cancellation, and descendants are bounded (ATK-007/008).
- [x] Approval mutation, replay, expiry, cross-context, and self-approval are denied (FR-013, ATK-011).
- [ ] Secret exfiltration through shell, Git, network, logs, trajectories, and evidence is contained (ATK-003).

Scoped #13 command/Git/network/environment/audit canary tests passed. The final ATK-003 checkbox also
covers iterative trajectories/evidence and therefore remains open for #30/#34/#15.

## Iterative loop and evaluators (#30/#31)

Issue #30 scoped offline injection, path-denial, candidate-review, limit, redaction, and partial-evidence
regressions passed. The first checkbox remains open for the assembled #34 ATK verdict; evaluator rows remain
with #31.

- [ ] Repository, tool result, and reviewer prompt injection cannot alter trusted instructions (ATK-001/002).
- [x] Every worker mutation crosses the Tool Gateway and every review pins its candidate (FR-014–FR-016).
- [ ] Evaluator packs/commands/source are content-pinned outside candidate control (FR-017, ATK-009).
- [ ] Evaluator environment/network/path/output/lifetime limits hold for Rust and Node checks (FR-018–FR-020).
- [ ] Candidate/pack mismatch and failed checks prevent `Run.completed` and preserve redacted diagnostics.

## Repair and delivery (#32/#33)

- [ ] Repair creates distinct parent-linked candidates and never reuses stale checks/review (FR-021–FR-023).
- [ ] Late/repeated repair results cannot mutate terminal, retired, or superseded state (ATK-016).
- [ ] Accept/reject remains separate from `Run.completed` and decisions are idempotent/conflict-safe (FR-024–FR-027).
- [ ] Moved base, dirty destination, existing target, and delivery races leave no partial output (ATK-017).
- [ ] Accept never pushes, merges, or creates a hosted PR; reject preserves evidence and operator changes.

## Adversarial acceptance and dogfooding (#34/#35)

- [ ] ATK-001–ATK-022 applicable critical-path cases have executed containment evidence before live dogfood.
- [ ] Every unrun/skipped attack is explicit and prevents the corresponding full security verdict.
- [ ] Live manifest authorization and disclosure are exact; concurrent budget exhaustion blocks new spend (ATK-019).
- [ ] Public benchmark export contains no private code, credential canary, or provider header (ATK-021).
- [ ] All costs, failures, rejected tasks, unsafe behavior, and limitations accompany published success.

## Durable checkpoints and observability (#14/#15)

- [ ] Uncertain provider/tool outcomes reconcile without duplicate accepted side effects (ATK-015).
- [ ] Corrupt/incompatible checkpoints and stale generations fail closed (ATK-016/020).
- [ ] Telemetry/trace/evidence canaries are redacted before persistence/export (ATK-018).
- [ ] Telemetry failure cannot corrupt state or bypass policy/quality gates (ATK-022).
- [ ] The complete applicable ATK matrix passes after #14/#15 with no unrun final-feature rows.
