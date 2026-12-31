# Evaluation Checklist: Sintera MVP

## T000 deterministic validation set

- [x] Every JSON contract has a valid example that is accepted.
- [x] Every JSON contract has an invalid example that is rejected.
- [x] HTTP valid and invalid admission examples are checked against `RunCreate`.
- [x] Missing artifact, missing schema, malformed schema, and traceability drift tests fail as
  specified.
- [x] Validation results and exact commands are recorded in `evidence.md`.

## Later agent and SkillOpt evaluation

- [x] Benchmark manifest pins data splits, seed, skill version, evaluator version, and content hash.
- [x] Deterministic fixture execution requires no external provider credential.
- [x] Baseline and candidate use the same benchmark and declared policy.
- [x] Improving, regressed, unchanged, malformed, and timed-out candidates have explicit outcomes.
- [x] Held-out validation is independent of the optimizer and precedes promotion.
- [x] Rollback restores the exact previous accepted skill hash.
- [x] Recovery and candidate-pinning fixtures meet their 100% stale-result rejection criteria.

T000 did not execute a runtime benchmark or skill optimization. T040 executes the deterministic
benchmark and real-process outcomes above; no production model-quality claim is inferred. T900 independently
reviewed the complete criterion set and rechecked the eight-mode/nine-decision oracle in a clean export.
