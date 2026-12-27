# Security Checklist: Sintera MVP

## T000 supply chain and data boundary

- [x] Spec Kit is pinned to an official immutable tag and resolved source commit.
- [x] Validation dependencies have exact versions, lock hashes, and recorded licenses.
- [x] YAML parsing uses `yaml.safe_load`; contract commands are never executed by the validator.
- [x] No `sintera-sdd` package or lifecycle hook is enabled before source and checksum review.
- [x] Catalog caches, registries, local configuration, virtual environments, and credentials are not
  committed.
- [x] Contracts forbid unreviewed fields and identify artifact hashes and schema versions.
- [x] SkillOpt contracts stage redacted artifacts and define size and timeout limits.
- [x] The validator runs without provider credentials and does not read outside the supplied
  repository root.

## T002 pull request automation

- [x] All external Actions are pinned to reviewed full commits with recorded licenses.
- [x] Checkout credentials are not persisted; content access is read-only and only test reporting adds
  `checks: write`.
- [x] No provider secret, `pull_request_target`, or privileged fork execution is configured.
- [x] Failed Cargo jobs do not save cache output; Rust, Python, uv, and dependency versions are locked.
- [ ] The same-repository test report is published through the scoped token on the actual pull request.

## Later runtime security gates

- [ ] Canonical worktree, traversal, and symlink escape tests pass.
- [ ] Command, environment, and network policy tests pass with default network deny.
- [ ] Process timeout and termination tests cover providers, evaluators, and optimizers.
- [ ] Credential canaries are absent from trajectories, logs, evidence, and optimizer input.
- [ ] External adapters cannot access Rust storage or arbitrary repository paths.
- [ ] Review, promotion, and rollback decisions are independently auditable.
