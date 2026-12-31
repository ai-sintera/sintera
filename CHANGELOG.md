# Changelog

All notable Sintera releases are recorded here. The section matching the Cargo workspace version is
embedded in the tagged GitHub release notes.

## [0.1.0] - 2026-12-27

### Added

- Twelve Rust workspace crates implementing domain/storage, deterministic local execution, durable recovery,
  operator control, candidate-pinned independent verification/evidence, and the `sintera` CLI.
- Immutable Skill Registry and isolated SkillOpt adapter with independent held-out evaluation, promotion,
  rejection, exact-hash rollback, and reproducible decision evidence.
- Dependency-aware scheduling with durable leases and run-wide concurrency limits, canonical isolated worktrees,
  bounded providers/evaluators, Landlock/seccomp isolation, canonical trajectories, and credential redaction.
- Spec Kit project governance, versioned MVP contracts, architecture validation, and evidence gates.
- Required pull request quality checks and reproducible, gated Linux x86_64 release delivery.

### Known limitations

- Runtime evidence uses deterministic local fixtures. Production network providers, arbitrary evaluator packs,
  background/distributed coordination, upstream SkillOpt distribution, and production model-quality claims are
  outside this release's scope.
- No production GitHub release, crates.io upload, registry-failure recovery, or public-release rollback was
  executed as part of MVP verification.
