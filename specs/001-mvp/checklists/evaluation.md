# Evaluation Checklist: Sintera MVP

## T000 deterministic validation set

- [x] Every JSON contract has a valid example that is accepted.
- [x] Every JSON contract has an invalid example that is rejected.
- [x] HTTP valid and invalid admission examples are checked against `RunCreate`.
- [x] Missing artifact, missing schema, malformed schema, and traceability drift tests fail as
  specified.
- [x] Validation results and exact commands are recorded in `evidence.md`.

## Later agent and SkillOpt evaluation

- [ ] Benchmark manifest pins data splits, seed, skill version, evaluator version, and content hash.
- [ ] Deterministic fixture execution requires no external provider credential.
- [ ] Baseline and candidate use the same benchmark and declared policy.
- [ ] Improving, regressed, unchanged, malformed, and timed-out candidates have explicit outcomes.
- [ ] Held-out validation is independent of the optimizer and precedes promotion.
- [ ] Rollback restores the exact previous accepted skill hash.
- [ ] Recovery and candidate-pinning fixtures meet their 100% stale-result rejection criteria.

T000 does not execute a runtime benchmark or a skill optimization. Those checks remain pending and
must not be inferred from static contract validation.
