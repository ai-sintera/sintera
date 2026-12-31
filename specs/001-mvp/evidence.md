# Evidence: Sintera MVP

**Scope**: Executed T000 workflow/bootstrap, T001 workspace, T002 CI, T003 release rehearsals, T010 domain/storage, T020 execution, T030 recovery/verification, T040 SkillOpt, T938 concurrency remediation, and T900 final source/delivery verification
**Verification date**: 2026-12-31

T001 adds executed compiler, workspace build, and compile-only smoke-test evidence. T002 adds live PR
checks, and T003 adds local plus two remote release rehearsals. T010 adds deterministic four-entity
transitions, dependency graphs, SQLite migration/transaction/idempotency checks, and verified restart
replay. T020 adds deterministic local execution, isolated worktrees, versioned providers/harnesses,
heartbeats, canonical redacted trajectories, and actual generated-schema verification. T030 adds durable
recovery and immutable candidate-pinned verification, and T040 adds isolated held-out SkillOpt decisions.
T938 closes the independent FR-006 concurrency finding. T900 records the clean-export, release, security,
evaluation, and independent source results separately from required delivery CI. Production registry
publication and public rollback were not executed.

## Build and toolchain

- **Command**: `uv tool install --force specify-cli --from
  git+https://github.com/github/spec-kit.git@v1.5.1`
- **Result**: Passed. Spec Kit 1.5.1 installed from source commit
  `76b80b5f439b7413978c2b28c752a09f92918b3e`; `specify version` reported 1.5.1.

- **Command**: `specify init . --integration claude --force --non-interactive --script sh`
- **Result**: Passed. Generated `.specify/`, Claude skills, integration manifests, and bundled
  workflow; existing tracked documentation remained unchanged.

- **Command**: `uv sync --frozen --group sdd` in a clean export of the Git index
- **Result**: Passed. A new virtual environment installed the 19 locked runtime packages for the SDD
  tool group without updating `uv.lock`.

### T001 Rust toolchain and workspace

- **Installation**: Official `rustup` installer with `--profile minimal --default-toolchain 1.101.0`,
  followed by `rustup component add rustfmt clippy --toolchain 1.101.0`.
- **Result**: Passed. `rustc --version` reported `rustc 1.101.0 (4fe83d837 2026-12-22)` and Cargo
  reported `cargo 1.101.0 (6b5fa4792 2026-12-16)`. The full source revision is recorded in
  `research.md`; `rust-toolchain.toml` and Cargo's workspace `rust-version` both select 1.101.0.

- **Commands**: `rustup show active-toolchain`; `cargo generate-lockfile`; `cargo check --workspace`
- **Result**: Passed. The repository toolchain override selected `1.101.0-x86_64-unknown-linux-gnu`,
  and Cargo checked all eight initial crates. The generated lock file contains exactly the eight
  workspace packages and no third-party Rust dependencies.

- **Commands**: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features --
  -D warnings`; `cargo check --workspace --locked`
- **Result**: All passed. Formatting is clean, Clippy reported no warnings, and the locked workspace
  check completed without changing `Cargo.lock`. These are local T001 checks, not the required PR
  workflow that remains assigned to T002.

## Unit and contract tests

- **Test-first command before implementation**: `uv run --frozen --group sdd python -I -m unittest
  discover -s tests -v`
- **Result**: Expected failure. Test discovery reported `FileNotFoundError` for the not-yet-created
  `scripts/validate_sdd.py`, proving the new tests did not pass vacuously.

- **Final command**: `uv run --frozen --group sdd python -I -m unittest discover -s tests -v`
- **Result**: Passed, 15/15 tests. Covered valid actual and temporary checkouts; missing required
  artifacts, constitution, and contract schema; malformed JSON Schema; rejected valid and accepted
  invalid examples; unknown architecture imports; FR drift; duplicate FR definitions; unknown task
  references; missing CLI commands; invalid HTTP examples; and an artifact symlink outside the
  repository.

- **Command**: `./scripts/validate-sdd`
- **Result**: Passed. Validated 11 contracts, architecture, all required artifacts, and FR/SC
  traceability. Every JSON schema accepted its valid examples and rejected its invalid examples;
  OpenAPI and CLI validation passed.

- **Commands**: `uv run --frozen --group sdd python -I -m py_compile scripts/validate_sdd.py
  tests/test_validate_sdd.py`; `bash -n scripts/validate-sdd`; `uv lock --check`
- **Result**: All passed. Python and shell syntax are valid and the lock file is current.

### T001 compile-only smoke tests and SDD regressions

- **Commands**: `cargo test --workspace`; `cargo test --workspace --locked`
- **Result**: Both passed, 8/8 tests. Each of `sintera-domain`, `sintera-storage`,
  `sintera-coordinator`, `sintera-runner`, `sintera-evaluator`, `sintera-skills`, `sintera-api`, and
  `sintera-cli` has one `crate_compiles` unit smoke test. They establish compilation only and assert
  no runtime behavior.

- **Commands**: `./scripts/validate-sdd`; `uv run --frozen --group sdd python -I -m unittest discover
  -s tests -v`; `bash -n scripts/validate-sdd`; `uv lock --check`
- **Result**: All passed after the T001 changes. SDD validation checked 11 contracts, architecture,
  required artifacts, and FR/SC traceability; all 15 Python regression tests passed and `uv.lock`
  remained current.

## Integration tests

- **Command**: Export all staged files with `git checkout-index` into a new empty temporary directory,
  then run `uv sync --frozen --group sdd`, `./scripts/validate-sdd`, the full unittest suite,
  `specify integration status`, and template resolution for spec, plan, and tasks.
- **Result**: Passed. The export contained no working-tree cache or virtual environment. Validation
  and all 15 tests passed, integration status was `OK` with zero modified/missing/invalid managed
  files, and all three project overrides resolved successfully.

- **Commands**: `specify extension list`; `specify preset list`
- **Result**: Passed. Both reported no installed packages, matching the documented future
  `sintera-sdd` boundary and the empty `installed` configuration.

### T001 clean-export verification

- **Command**: Export all staged files with `git checkout-index` into a new empty temporary directory,
  then run `rustup show active-toolchain`, `cargo check --workspace --locked`,
  `cargo test --workspace --locked`, `cargo fmt --all --check`, Clippy for all targets/features with
  locked dependencies and `-D warnings`, `uv sync --frozen --group sdd`, `./scripts/validate-sdd`,
  the full Python unittest suite, and `specify integration status`.
- **Result**: Passed. The export contained no working-tree target directory or virtual environment;
  the committed toolchain override selected Rust 1.101.0, all eight crates checked, all 8/8 Rust
  smoke tests and 15/15 Python tests passed, formatting and Clippy were clean, SDD validation checked
  11 contracts, and integration status was `OK` with zero modified/missing/invalid managed files.

## Security checks

- **Inspection**: Resolved the official Spec Kit `v1.5.1` tag to its tag object and source commit;
  read the matching MIT license and exact PyPI license metadata for validation dependencies.
- **Result**: Passed. Versions, source IDs, and licenses match `research.md` and
  `docs/sdd-bootstrap.md`.

- **Inspection and tests**: `yaml.safe_load` is used for YAML; declared evaluator and optimizer
  commands are never executed; JSON/OpenAPI references are restricted to internal or in-repository
  targets; required-file reads reject resolved paths outside the repository.
- **Result**: Passed, including the dedicated outside-repository symlink regression test.

- **T001 supply-chain inspection**: Resolved the official stable Rust channel to version 1.101.0 and
  source commit `4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25`; installed it through the official HTTPS
  `rustup` distribution path. Reviewed `Cargo.lock` and all crate manifests.
- **Result**: Passed. The compiler identity matches the recorded channel release, all eight crates
  inherit the same license/MSRV metadata, no third-party Rust package is present, and no credentials
  or runtime adapter code were introduced.

- **Command**: `git diff --cached --check`
- **Result**: Passed. No whitespace errors were reported. Status and file review found no credential
  files, local configuration, registry state, catalog caches, or virtual environment in the index.

## T002 pull request CI verification

### Test-first and local checks

- **Test-first command before implementation**: `uv run --frozen --group sdd python -I -m unittest
  discover -s tests -v` from the repository root.
- **Result**: Expected failure. `PullRequestWorkflowTests.setUpClass` raised `FileNotFoundError` for the
  not-yet-created `.github/workflows/ci.yml`, proving the new workflow tests did not pass vacuously.
  An earlier invocation from the parent directory was rejected as an incorrect working directory and
  was not counted as test-first evidence.

- **Commands**: `docker run --rm --volume
  /var/lib/bb/projects/ai-sintera/sintera:/repo:ro --workdir /repo rhysd/actionlint:1.7.12
  .github/workflows/ci.yml`; final Python `unittest` discovery.
- **Result**: Passed. actionlint 1.7.12 reported no workflow errors; the complete suite passed 22/22
  tests, including all 16 Rust/SDD aggregate-result combinations and seven static workflow checks.

- **Commands**: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features
  --locked -- -D warnings`; `cargo test --workspace --all-features --locked`.
- **Result**: Passed on Rust 1.101.0. Formatting and Clippy reported no issues and all 8/8 compile-only
  Rust smoke tests passed. These local results preceded the remote workflow run.

- **Commands**: `./scripts/validate-sdd`; `uv lock --check`; `uv run --frozen --group sdd python -I -m
  py_compile scripts/validate_sdd.py tests/test_validate_sdd.py tests/test_ci_workflow.py`; `bash -n
  scripts/validate-sdd`; `git diff --check`.
- **Result**: Passed. SDD validation checked 11 contracts, architecture, required artifacts, and FR/SC
  traceability; the lock, Python, shell, and whitespace checks were clean.

- **Clean export command**: Export the complete staged Git index into a new empty temporary directory,
  select Rust 1.101.0 and `UV_PYTHON=3.11.14`, then run the Rust format/Clippy/test gates, `uv sync
  --frozen --group sdd`, `uv lock --check`, SDD validation, full Python tests, and `specify integration
  status`.
- **Result**: Passed without the working-tree `target/` or `.venv`. uv downloaded CPython 3.11.14 and
  installed 19 locked packages; all 8/8 Rust tests and 22/22 Python tests passed, 11 contracts and the
  architecture validated, and Spec Kit reported zero modified, missing, or invalid managed files.

### Remote pull request and merge enforcement

- **Initial pull request**: [#21](https://github.com/ai-sintera/sintera/pull/21), commit `0c139e7`,
  [run 52158516251](https://github.com/ai-sintera/sintera/actions/runs/52158516251).
- **Result**: Failed, revealing a T002 setup defect. Rust formatting, Clippy, all 8/8 tests, and the
  `Workspace test results` GitHub check passed. The SDD job stopped in `setup-uv`: Action 10.4.2 has no
  bundled checksum for uv 0.13.15. `Required PR checks` correctly failed with `Rust job: success` and
  `SDD job: failure`; this is executed fail-closed evidence, not a passing final pipeline.
- **Merge enforcement**: Ruleset [main](https://github.com/ai-sintera/sintera/rules/30556596) was
  activated with required context `Required PR checks` and `strict_required_status_checks_policy:
  true`. GitHub API readback confirmed the rule, and PR #21 reported `mergeStateStatus: BLOCKED` while
  the aggregate was failed. Existing rules and bypass actors were preserved.
- **Remediation**: The official uv 0.13.15 Linux x86_64 archive SHA-256
  `0bfe1e1319fcf977189b2cae1e39de6525f9412714a580b5c6d209d03e7dceab` was added explicitly with a
  regression assertion and documentation. The downloaded official archive matched that hash. After the
  fix, all local Rust/SDD/actionlint checks and 22/22 Python tests passed again.
- **Final implementation run**: [52159109088](https://github.com/ai-sintera/sintera/actions/runs/52159109088),
  commit `0d477d379c921c0410bc68b2eab513fe293e18b5`.
- **Result**: Passed. `Rust quality and tests`, `SDD contracts and architecture`, `Workspace test
  results`, and `Required PR checks` were 4/4 successful. Every setup, cache, lock, format, lint, test,
  validation, and publication step succeeded. PR #21 reported `mergeStateStatus: CLEAN`, and the active
  ruleset readback still contained the strict required context. Subsequent Markdown-only evidence
  updates remain subject to the same required workflow; this recorded green run is the implementation
  acceptance result, not a claim that unexecuted future checks passed.

## T003 release CI/CD verification

### Test-first and local checks

- **Test-first command before implementation**: `uv run --frozen --group sdd python -I -m unittest
  discover -s tests -v` from the repository root.
- **Result**: Expected failure. `ReleaseWorkflowTests` and `ReleaseHelperTests` raised two
  `FileNotFoundError` errors for the absent `.github/workflows/release.yml` and `scripts/release.py`.
  An earlier invocation from the parent directory was rejected as the wrong working directory and was
  not counted as test-first evidence.

- **Commands**: Final Python `unittest` discovery; actionlint 1.7.12 for both workflows; `node --check`
  on the extracted draft/finalize JavaScript; Python `py_compile` for all three test modules and both
  Python helpers; `./scripts/validate-sdd`; `uv lock --check`; `git diff --check`.
- **Result**: Passed. All 35/35 Python tests succeeded, including invalid tags/dates, duplicate or empty
  changelog sections, deterministic archives, an injected binary mismatch with no checksum output,
  permissions, credential scope, reusable PR reporting, and publication order. actionlint and JavaScript
  syntax checks passed. SDD validation checked 11 contracts, architecture, required artifacts, and FR/SC
  traceability; lock and whitespace checks were clean.

- **Commands**: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features
  --locked -- -D warnings`; `cargo test --workspace --all-features --locked`; `cargo publish --workspace
  --dry-run --locked`; and the same dry run with `--no-verify`.
- **Result**: Passed on Rust 1.101.0. Formatting and Clippy were clean, all 8/8 smoke tests passed, and
  all eight crates packaged successfully. The verified dry run compiled every crate; the no-verify dry
  run validated the exact credential-stage arguments. Every upload was aborted by dry run as expected.

- **Local rehearsal**: Commit `f10802b8d638ff84aa2ef568fb918cbb850379d8`, temporary tag
  `v0.1.0-rehearsal.9002`, two new target directories, and a new temporary output directory. Ran
  `scripts/release.py metadata`, `scripts/release.py rehearse`, and `sha256sum -c SHA256SUMS`; inspected
  all five assets, source revision, and notes.
- **Result**: Passed. Both raw builds and both archives matched within the run. Binary SHA-256 was
  `bfa21ac73c6621017f1fe0203c4d83b92a197a604c2b102b3b5ea2f473c9afdb`; archive SHA-256 was
  `3e622784e01f01929e08ddd50ecdb1d8cbc5fcac7dab4baa76f6e1d612e01570`. Both checksum entries and the
  source/notes assertions passed. The temporary tag was deleted. A first auxiliary assertion used the
  wrong uppercase initial for a changelog phrase and failed after otherwise successful builds/checksums;
  the corrected assertion and complete rehearsal passed on the second run.

### Remote test tags and fail-closed publication

- **Successful rehearsal**: `v0.1.0-rehearsal.1`, commit `f10802b`, [run
  52162739686](https://github.com/ai-sintera/sintera/actions/runs/52162739686).
- **Result**: Passed. The reusable SDD, Rust, and aggregate checks all succeeded; PR-only test reporting
  was skipped. Tag/source/changelog validation and all eight crate dry runs passed. Two builds produced
  binary SHA-256 `43e43c60fc289bfc9d0a424a77c8089c40885f1bfeac55a6db625c0c4e4484c9` and archive
  SHA-256 `74d26c39fe7a19d8b53d44f884c9dcc66a4c0c732ff1c6c44ff38e6ce1ca3e3a`. The injected gate,
  registry preflight, draft, crates, and finalization steps were all skipped. GitHub API returned 404 for
  the tag's release.

- **Injected failed gate**: `v0.1.0-rehearsal.2.gate-failure`, the same commit, [run
  52162739728](https://github.com/ai-sintera/sintera/actions/runs/52162739728).
- **Result**: Expected failure, passed as a negative test. All quality, package, and rebuild steps passed;
  the binary SHA-256 independently matched the successful remote run (`43e43c...484c9`). The intentional
  gate then exited 1. Registry preflight, draft, crates, and finalization were skipped, and GitHub API
  returned 404 for the release. The different archive name gives this tag a different archive hash, as
  expected; its two within-run archives matched.

- **Implementation PR**: [#22](https://github.com/ai-sintera/sintera/pull/22), commit `f10802b`, [run
  52162708280](https://github.com/ai-sintera/sintera/actions/runs/52162708280).
- **Result**: Passed. `Rust quality and tests`, `SDD contracts and architecture`, `Workspace test
  results`, and `Required PR checks` were 4/4 successful. The PR is stacked on `ci/t002-pull-request`
  because #21 remains open. The intentional tag failure is non-PR negative evidence on the old commit;
  the evidence-only commit moves the PR head and receives its own required PR run.

- **Rehearsal cleanup and convergence**: Deleted only the two remote/local rehearsal tags after recording
  results. Ran project `speckit-converge` for T003; zero missing, partial, contradicting, or unrequested
  findings remained. No extension hooks were installed.

## T010 domain entities and durable replay

### Test-first and local acceptance

- **Test-first command before implementation**: `cargo test -p sintera-domain -p sintera-storage
  --all-features` from the repository root.
- **Result**: Expected failure with unresolved imports for the new domain API. The run also resolved and
  locked 38 registry packages before compilation stopped. It demonstrated that the new transition,
  graph, event, migration, transaction, and replay tests could not pass against the T001 placeholders.

- **Final domain/storage command**: `cargo test -p sintera-domain -p sintera-storage --all-features
  --locked`.
- **Result**: Passed, 43/43 tests: 21 domain and 22 storage tests. The Run 10-state and Task 9-state
  matrices exercise every allowed and rejected pair; AgentSession covers its complete seven-state table.
  Additional cases pin candidate immutability, terminal timestamps, stable error strings, guarded
  success, claim/attempt semantics, bounded retry exhaustion, active-generation heartbeat/output rules,
  lease expiry/release, single-run graph membership, empty/duplicate/unknown/cyclic graphs, deterministic
  admission, dependency propagation, and prevention of manual or stored `Ready` bypasses.

- **Storage acceptance cases**: Migration version 1 and WAL mode, refusal of an unknown newer schema
  before journal changes, strict projection versions and unknown-field rejection, atomic rollback,
  initial/immutable/transition validation against prior durable state, cross-run move rejection, and
  current Task/Session/Lease generation associations. Duplicate event/request IDs return the original
  event, including two concurrent connections using immediate transactions; the concurrent regression
  also passed 10/10 repeated runs. Reopened projections equal
  verified replay. Tests cover sequence gaps, modified hashes, mirrored run metadata, and refusal to
  append after pre-existing corruption. Positive cases execute the full claim, active session,
  heartbeat/renew, candidate verification, complete/release, and terminal recovery-exhaustion paths.
  Follow-up regressions require Task lease/session IDs to match the created ownership records, prove
  same-event dependency release is independent of projection vector order, and return the original
  event before validating an unsupported duplicate payload. `cargo publish --workspace --dry-run
  --locked` on a clean committed checkout packaged and verified all eight crates, including storage's
  package-local SQL migration; no registry upload occurred.

- **Full local Rust gates**: `cargo check --workspace --locked`; `cargo fmt --all --check`;
  `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; and
  `cargo test --workspace --all-features --locked`.
- **Result**: All passed on Rust 1.101.0. The workspace suite passed 49/49 tests: the 43 behavior tests
  plus six remaining compile-only crate smoke tests. Formatting, Clippy, and locked compilation were
  clean.

- **SDD and regression gates**: `./scripts/validate-sdd`; `uv lock --check`; full Python `unittest`
  discovery; `py_compile` for the existing helpers/tests; `bash -n scripts/validate-sdd`; `specify
  integration status`; all three project override resolutions; and `git diff --check`.
- **Result**: All passed. SDD validation checked 11 unchanged public contracts plus the updated
  architecture and FR/SC traceability; all 36/36 Python tests passed, including byte-identical canonical
  and packaged migrations, integration status was `OK`, and
  every override resolved. An initial resolver invocation used `spec` rather than the actual template
  name `spec-template`; the corrected documented names resolved successfully and no project file was
  changed by that invocation.

### Dependency and boundary review

- **Commands**: `cargo tree --workspace --locked` and Cargo metadata license extraction for every
  registry package.
- **Result**: `sintera-domain` imports no other Sintera crate. `sintera-storage` imports only the
  declared `sintera-domain` boundary plus its locked external dependencies. All 38 registry packages
  report recognized licenses; no unknown license was found. Direct versions match `research.md`.
  libsqlite3-sys 0.41.0 bundles SQLite 3.55.0 at upstream check-in
  `c63252be05c68d554991a6c822b67595ea35`; its public-domain dedication and the wrapper MIT license
  were inspected. Cargo.lock contains exact versions and registry checksums.

### Scoped review and convergence

- **Review**: An independent read-only reviewer identified nine concrete correctness findings: cross-run
  task movement, append after log corruption, mirrored metadata corruption, wrong Lease/Session
  association, concurrent idempotency, unsupported projection versions, unknown event fields,
  mixed-run graphs, and unguarded Task success. T901–T905 track their remediation; T906 additionally
  prevents journal changes before an unsupported database version is rejected.
- **Verification**: Each finding has a targeted regression. Five storage regressions were observed
  failing before the transition/migration fixes; all now pass together with the remaining review cases.
  The first scoped Converge also identified unvalidated stored transitions as CRITICAL. After the fixes,
  a second scoped Converge checked T010 and T901–T906 and returned zero findings without modifying
  `tasks.md`. A scoped follow-up confirmed all nine original findings resolved and identified three
  additional ownership/order/idempotency edge cases; T907–T909 and their regressions address them.
  T910 records the release packaging correction. The final scoped Converge covered T010 and T901–T910
  and returned zero findings without modifying `tasks.md`. No independent final MVP verdict is inferred
  from this scoped review.

### Clean staged-export verification

- **Command**: Staged all final T010/remediation files, checked `git diff --cached --check`, exported the
  complete index with `git checkout-index` into the new empty directory
  `/tmp/sintera-t010-final-release.VZlDtL`, then ran the full locked Rust check/format/Clippy/test set,
  `UV_PYTHON=3.11.14 uv sync --frozen --group sdd`, SDD validation, lock check, full Python tests,
  Spec Kit integration, and all template resolutions.
- **Result**: Passed without the working-tree target directory or virtual environment. The committed
  toolchain selected Rust 1.101.0, all 49/49 Rust and 36/36 Python tests passed, all 11 contracts and
  architecture validated, integration status was `OK`, and the three overrides resolved. The export
  contained no provider credentials or external runtime service dependency. Earlier clean exports were
  superseded by this final remediation snapshot and are not presented as final evidence.

### Remote pull request checks

- **Implementation PR**: [#24](https://github.com/ai-sintera/sintera/pull/24), commit
  `dcccac11ab1b6b0e66388d016edf0ea8c9249836`, [run
  52476395336](https://github.com/ai-sintera/sintera/actions/runs/52476395336).
- **Result**: Passed, 4/4 checks: `Rust quality and tests`, `SDD contracts and architecture`,
  `Workspace test results`, and `Required PR checks`. GitHub reported the non-draft PR as `MERGEABLE`
  with `mergeStateStatus: CLEAN`. Merge was not performed. The subsequent evidence-only commit remains
  subject to the same required workflow and is reported separately rather than assumed successful.

## T020 isolated local execution and canonical trajectories

### Test-first and implementation acceptance

- **Contract test-first commands**: `./scripts/validate-sdd` and full Python `unittest` discovery after
  adding the provider/CLI contracts but before validator support.
- **Result**: Expected failures named the undeclared provider contract paths, missing required `execute`
  handling, and the new schemas' example defects. After the validator constants and fixtures were
  corrected, SDD validation accepted 13 contracts and 38/38 Python tests passed. The schemas themselves
  were not changed to weaken validation.

- **Execution test-first commands**: `cargo test -p sintera-worktree -p sintera-providers -p
  sintera-harnesses --all-targets`; `cargo test -p sintera-runner --all-targets`; and `cargo test -p
  sintera-cli --all-targets` before their implementations.
- **Result**: Expected failures. Worktree/provider/harness imports were unresolved; the provider test also
  required the new stable `execution_failed` code. Runner imports were unresolved, and the empty CLI
  returned zero without `--wait` and emitted no JSON. Final targeted suites passed: worktree 5/5,
  providers 6/6, harnesses 2/2, runner 6/6, and CLI 3/3.

- **Deterministic fixture**: `cargo build -p sintera-cli --locked && uv run --frozen --group sdd python
  -I scripts/validate_local_execution.py --binary target/debug/sintera`.
- **Result**: Passed. The helper ran `sintera execute --repository <new-temporary-repository> --brief
  <brief> --wait`; validated actual stdout against `run.v1.json`; validated all three generated documents
  against `trajectory.v1.json` with format checking; independently recomputed every trajectory
  `content_hash` and patch SHA-256; checked full base/candidate Git identity; and verified the `verifying`
  state with null `finished_at`. No provider credential or external provider service was used.

- **Worktree and process security**: Rust integration tests covered absolute, parent, final-symlink, and
  parent-symlink writes; `.git` gitdir redirection; symlinked worktree/artifact roots; deterministic
  candidate commit and explicit cleanup; sanitized provider environment; malformed, unknown-version,
  oversized, and nonzero process output; monotonic timeout; and process-group termination.
- **Result**: Passed. The pre-fix `.git` write succeeded, proving the regression was live; it now fails
  with `policy_denied` before changing the gitfile or commit path. A provider descendant delayed reader
  join by 2.00 seconds after leader exit before the fix; the fixed adapter kills the remaining process
  group before joining readers and the regression completes within the bounded test. Final timeout and
  early-exit regressions each passed 20/20 repeated runs after the `/proc` observation was made a bounded
  poll rather than a potentially flaky single read. Existing-root symlink
  fixtures proved outside directories were created before the fix and are not created now.

- **Durable orchestration and privacy**: Runner tests cover admission, graph admission order, atomic
  dependency release, leased/running/succeeded tasks, initial and periodic heartbeat plus lease renewal,
  completed sessions, released leases, candidate pinning, snapshot/replay equality, content-hash mutation,
  path-escape failure propagation, and credential canaries in provider messages, writes, and review data.
- **Result**: Passed. All three role trajectories pin the worker's candidate, and the run never transitions
  to `completed`. Canary scans cover SQLite, candidate content, patch, trajectory JSON, and CLI output.
  Credential-bearing repository, run, and provider identity values are rejected before `.sintera`
  creation; the error itself contains no canary. A slow-provider test proves additional durable heartbeat
  events relative to the baseline. T030.1 restart/stale-result recovery remains unexecuted.

### Full local gates and scoped convergence

- **Commands**: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features --locked
  -- -D warnings`; `cargo test --workspace --all-features --locked`; `cargo check --workspace --locked`.
- **Result**: All passed on Rust 1.101.0. The final workspace suite passed 68/68 tests across 31 suites;
  formatting, Clippy, and locked compilation were clean.

- **Commands**: Full Python `unittest` discovery; `./scripts/validate-sdd`; `uv lock --check`; Python
  `py_compile`; actionlint 1.7.12 on both workflows; `specify integration status`; all three template
  resolutions; `git diff --check`.
- **Result**: All passed. Python passed 38/38 tests; SDD validated 13 contracts, architecture, required
  artifacts, and FR/SC traceability. Integration status was `OK`, every override resolved, both workflows
  passed actionlint, and no whitespace errors were reported.

- **Supply chain and packaging boundary**: `cargo metadata --locked` and `cargo tree --workspace --locked`
  found 38 registry packages with recognized licenses and no new external version beyond the previously
  locked libc 0.2.192, now declared directly by provider/worktree. All eleven workspace crates have
  versioned path dependencies. A direct `cargo publish --workspace --dry-run --locked` on the dirty working
  checkout correctly refused uncommitted files and is not counted as packaging evidence; clean-export
  packaging is recorded below only after execution.
- **Scoped Converge**: The first pass appended T911–T914 for gitdir redirection, early-exit descendants,
  pre-creation containment, and credential-bearing paths. Every defect was reproduced before its fix. The
  follow-up pass rechecked T020 and T911–T914, returned zero findings, and left `tasks.md` unchanged. A
  separate broad read-only reviewer was stopped after exceeding the review window and did not issue a
  complete verdict; no independent final acceptance is inferred.

### Clean staged-export verification

- **Command**: Exported the complete staged index into the new empty directory
  `/var/lib/bb/projects/ai-sintera/.t020-final.nazoIi`, initialized a local clean Git commit there, then
  ran Rust format/Clippy/test/check/build, locked uv sync with Python 3.11.14, SDD validation, all Python
  tests, the generated runtime schema/hash fixture, Spec Kit integration/templates, `cargo publish
  --workspace --dry-run --locked`, and `git diff --check`.
- **Result**: Passed without the working-tree target or virtual environment. Rust passed 68/68 tests,
  Python 38/38, all 13 contracts and architecture validated, actual generated documents/hashes passed,
  integration was `OK`, all overrides resolved, and all eleven workspace crates packaged and verified.
  Every registry upload was aborted by dry run as expected; no release or registry mutation occurred.
- **Retry note**: An earlier export on `/tmp` failed during Rust linking with `No space left on device`.
  Only the agent-created temporary exports were removed; the complete final rerun on the main disk passed.
  This infrastructure retry is not counted as a code defect or a successful result by itself.

### Remote pull request checks

- **Implementation PR**: [#25](https://github.com/ai-sintera/sintera/pull/25), commit
  `d661336f6e77bc876652749cc5528208695045a6`, [run
  52500943469](https://github.com/ai-sintera/sintera/actions/runs/52500943469).
- **Result**: Passed, 4/4 checks: `Rust quality and tests`, `SDD contracts and architecture`,
  `Workspace test results`, and `Required PR checks`. The Rust job's `Validate generated runtime
  contracts` step succeeded on the hosted runner. GitHub reported the non-draft PR as mergeable with
  `mergeStateStatus: CLEAN`, and the active `main` ruleset still requires `Required PR checks`. Merge was
  not performed. The evidence-only follow-up is subject to a new required run and is not presumed green.

## T030 durable recovery and independent verification

### Design and expected test-first failures

- **Design gate**: `./scripts/validate-sdd` after ADR-003, `evidence-bundle.v1`, architecture edges, and
  the fixture pack manifest.
- **Result**: Passed with 14 contracts, required artifacts, architecture, and FR/SC traceability. The
  semantic pack/source hash test initially failed because the packaged manifest and implementation did
  not exist; the final sync/hash tests pass after implementation.

- **Domain pre-implementation**: `cargo test -p sintera-domain --all-features --locked` failed on missing
  `EvidenceImmutable`, `TaskGraph::restore`, and `TaskGraph::tasks`. The recovery session table also
  rejected the new expired-starting-session edge before implementation.
- **Final domain result**: 22/22 tests passed, including restoration without attempt reset and the stable
  `evidence_immutable` code.

- **Storage pre-implementation**: three new regressions proved that the baseline committed a paused-run
  claim, an expired-lease late success, and task success without same-event session/lease cleanup.
- **Convergence pre-implementation**: four further regressions proved that baseline storage accepted an
  ungated `Run.completed`, task activation after cancellation, heartbeat after cancellation, and
  standalone session completion. The evaluator parser also accepted explicit-null `tool_call_id`.
- **Final storage result**: 29/29 tests passed. Invalid events roll back event and projection writes;
  valid reviewer claims remain allowed in `verifying`, and valid cancellation remains resumable. The
  independent parser rejects explicit null. All five convergence findings were reproduced before fixes.

- **Coordinator/verification pre-implementation**: recovery tests failed on missing Coordinator,
  claim/recovery/result types. Verification tests failed on missing evaluator engine, evidence,
  preparation, and replay APIs. The CLI regression returned exit 4 with the old T030.2-pending message.
  A workflow regression failed because required CI lacked `validate_verification.py`.
- **Final targeted results**: Coordinator recovery and verification passed 9/9 integration tests; the full
  workspace suite covers runner and CLI dependent paths after all convergence guards; CLI passed 3/3.

### Recovery and operator-control evidence

- **Command**: `cargo test -p sintera-coordinator --test recovery --all-features --locked`.
- **Result**: Passed. Two restart cases start and kill a real `/bin/sleep` fixture worker, reopen SQLite,
  expire the durable lease before/after heartbeat, mark stale, retire, release with `stale`, requeue, and
  complete generation 2. Late generation-1 output creates only `result.late_rejected`; projections do not
  change. A starting expired session with budget zero persists failed Task/Run, retires the session, and
  releases the lease without another attempt. Repeated recovery adds no events.
- **Pause/resume/cancel**: Passed. Paused claims fail atomically, active heartbeats remain valid while
  paused, paused recovery retains `retry_wait`, and resume makes it ready. Cancellation invokes the
  supplied process terminator, kills/reaps the fixture child, retires sessions, releases leases, cancels
  remaining tasks, and reaches `cancelled` only with no live lease/session. All cases require
  snapshot/verified-replay equality.
- **Defect corrected by tests**: Reusing one pause/resume request ID incorrectly returned the first cycle's
  event. Request identity now includes the operation timestamp; repeated pause/resume cycles execute
  exactly once per new request and idempotently on retry.

### Candidate-pinned verification and immutable evidence

- **Command**: `cargo test -p sintera-coordinator --test verification --all-features --locked`.
- **Result**: Passed. Actual temporary Git executions produce one candidate, three trajectories, a patch,
  fixed-pack checks, and a distinct reviewer decision. Candidate-mismatched checks and review are rejected
  without terminal mutation. A real `changes_requested` provider review and an injected failed-check
  engine both produce failed Run/evidence and cannot complete. Evidence contains recovery/late-rejection
  event IDs, types, and hashes.
- **Crash and immutability**: A prepared evidence file without a terminal event does not replay as
  accepted. Finalization reuses the identical prepared bundle, a repeated finalization adds no event, and
  a conflicting bundle is rejected with `evidence_immutable` without changing bytes. Direct edits to the
  terminal decision and to `patch.diff` each make replay fail. Read-only permissions are tested as defense
  in depth; hash/event comparison is the tamper-evidence mechanism.
- **Terminal storage gate**: `Run.completed` requires `verification.completed`, matching event/run/bundle
  candidate, nonempty passed checks, approved review, artifact references, and matching evidence hash.
  Evaluator replay additionally validates the complete schema and canonical check/review/bundle hashes,
  raw event chain, persisted review identity, and referenced bytes.

- **Actual CLI and independent Python replay**: `cargo build -p sintera-cli --locked && uv run --frozen
  --group sdd python -I scripts/validate_verification.py --binary target/debug/sintera`.
- **Result**: Passed. The helper executed `sintera run ... --wait`; validated actual `run.v1`,
  `evidence-bundle.v1`, all `trajectory.v1`, and `events.v1` documents with format checking; independently
  recomputed the full SQLite event hash chain; compared terminal event and file evidence byte content by
  JSON value; verified evaluator manifest/source hash, all check/review/bundle canonical hashes, and four
  artifact SHA-256 values; derived `completed`; checked read-only evidence; and found no credential canary
  in CLI, Git, SQLite, trajectories, patch, or evidence. `scripts/validate_local_execution.py` continues
  to prove that `execute` stops in `verifying` without final evidence.

### Full local gates and convergence

- **Commands**: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features --locked
  -- -D warnings`; `cargo test --workspace --all-features --locked`.
- **Result after T915–T921**: Passed on Rust 1.101.0; 85/85 tests across 33 suites, with no Clippy warnings.
  An intermediate Clippy run found one collapsible-if and two test-only unused-variable/mut warnings;
  these were corrected and the full gate rerun passed.

- **Commands**: Full Python `unittest` discovery; `./scripts/validate-sdd`; `uv lock --check`; both runtime
  Python helpers; `git diff --check`.
- **Result**: Python passed 41/41 tests, including workflow, evidence schema, pack sync/hash, and negative
  SDD fixtures. SDD accepted 14 contracts and all traceability. The verification helper is present in the
  required Rust CI job. Clean-export and remote PR results are recorded separately after execution.
- **Converge**: Initial scoped T030 pass appended T915–T918 for terminal evidence, cancellation guards,
  atomic session completion, and explicit-null parsing. Independent review then found sibling cleanup,
  lease-only renewal, and unknown evaluator-field defects; Phase 10 added T919–T921. All were implemented
  test-first. The final scoped Converge found zero remaining T030 gaps and left `tasks.md` unchanged;
  narrow independent follow-up confirmed all three original failure scenarios fixed.
- **Final remediation evidence**: Recovery exhaustion now records the failed attempt, enters durable
  `cancelling`, terminates live siblings, releases every lease, cancels remaining work, and only then
  commits `failed`; restart can resume cleanup, including an already-failed Run with dangling state.
  Lease-only renewal is rejected after cancellation/terminal completion. Unknown evaluator JSON fields
  fail deserialization and replay. Final recovery passed 20/20 repeated runs and verification replay an
  additional 3/3 after these fixes.
- **Intentionally pending future stages**: Unchecked benchmark/held-out/SkillOpt optimizer-input/promotion/
  rollback items belong to T040. The independent final all-MVP verdict belongs to T900. They are deliberate
  pending stages, not failed or incomplete acceptance criteria for issue #10.

### Clean staged-export verification

- **Command**: Exported the staged index into the new empty directory
  `/var/lib/bb/projects/ai-sintera/.t030-clean.6Zw7V5`, initialized a local test commit, and ran Rust
  format/Clippy/test/check/build, locked uv setup, both runtime helpers, Python/SDD gates, Spec Kit
  integration/templates, `cargo publish --workspace --dry-run --locked`, and `git diff --check`.
- **Preflight result**: Passed without the working checkout's target or virtual environment. Rust passed
  83/83 tests, Python 41/41, both actual runtime oracles passed, all 14 contracts and architecture
  validated, integration was `OK`, and every override resolved. All eleven crates packaged and verified;
  every registry upload aborted as expected by dry run. No release or registry mutation occurred. A final
  export of the committed review snapshot is repeated after scoped review; this preflight is not remote CI.
- **Final reviewed-snapshot result**: The complete same command set passed again in
  `/var/lib/bb/projects/ai-sintera/.t030-verified.yjPi8t`, including 85 Rust tests, 41 Python tests, both
  runtime oracles, all SDD/integration/template checks, and packaging/verification of all eleven crates.
  This is the exact staged runtime/contract snapshot selected for the initial MR commit; this evidence
  paragraph is appended after that execution and does not change runtime or contracts.
- **Lifetime stress**: Coordinator recovery and provider process-lifetime suites each passed 20/20 repeated
  runs after the convergence fixes. Cargo package-cache waits came from the concurrent clean build and did
  not produce test failures. `actionlint` was unavailable in this environment; workflow regression tests
  ran locally and the real GitHub workflow remains a required remote gate.

### Remote pull request checks

- **Implementation PR**: [#26](https://github.com/ai-sintera/sintera/pull/26), commit
  `246e10e081344553d6d36ea150309ada78b9e612`, [run
  52795589970](https://github.com/ai-sintera/sintera/actions/runs/52795589970).
- **Result**: Passed 4/4 checks: `Rust quality and tests`, `SDD contracts and architecture`,
  `Workspace test results`, and `Required PR checks`. The Rust job executed both runtime contract oracles
  successfully. GitHub reported `mergeStateStatus: CLEAN`, and the live `main` ruleset still requires
  `Required PR checks`. Merge was not performed. This evidence-only follow-up is subject to the same
  required workflow; its final run is reported at the PR rather than presumed from this earlier commit.

## T040 SkillOpt registry, isolated adapter, and independent evaluation

### Immutable registry, migration, and run identity

- **Migration and transaction tests**: `cargo test -p sintera-domain --locked` and
  `cargo test -p sintera-storage --locked` passed 27/27 and 34/34 tests. Migration 0->1->2 and 1->2 preserve
  run/event tables; immutable version history, current uniqueness, document/column lineage, concurrent
  compare-current promotion, idempotent promotion/rollback, exact-hash rollback, and stale-baseline
  rejection are covered. SQLite triggers reject content/history/decision mutation and document mismatches.
- **Actual local execution**: `cargo test -p sintera-runner --locked` passed 6/6 integration tests. Every
  admitted local run pins a registered skill version and content-pinned evaluator identity. Existing
  registries resolve their current accepted version rather than recreating genesis after promotion.
- **Decision replay**: Insertion-ordered replay reproduces every status and current pointer from genesis
  through promotion/rejection/rollback, including unrelated current changes and failed validating resume.
  Tampered lineage or decision metadata fails mirror checks and replay. CLI and API return schema-valid
  `skill-manifest.v1` documents; unknown experiments do not create a registry.

### Bounded and sandboxed SkillOpt process adapter

- **Command**: `cargo test -p sintera-skillopt-adapter --locked`.
- **Result**: Passed 19/19 tests. Real subprocesses cover valid/no-change, malformed JSON, unknown schema,
  identity/hash mismatch, nonzero exit, oversized input/patch/file/stdout, path traversal and symlink escape,
  empty/invalid trajectories, trajectory-count mismatch, executable pinning, timeout/process lifetime,
  FIFO rejection without blocking, and recursive decoded multiline-secret rejection.
- **Kernel isolation**: Linux Landlock and seccomp expose only read-only training inputs and a separate
  writable output parent, plus execution-time optimizer/runtime libraries. Tests deliberately read an
  external credential file, the registry path, modify training, and open a TEST-NET connection; every access
  is denied. The registry and staging root are not mounted or made writable, so the optimizer cannot rewrite
  Rust storage or post-check training bytes. A seccomp filter denies socket creation without relying on
  network-namespace loopback setup. `process_hash` binds the optimizer executable bytes.
  Output must be a regular file opened with nonblocking/no-follow semantics.
- **Trajectory and secret boundary**: Staged files must be canonical `trajectory.v1` documents with correct
  content hashes and declared file count. Raw and decoded JSON strings are scanned for configured secrets;
  a secret in baseline, trajectory, or output fails before launch/import and is never persisted by the adapter.

### Independent held-out evaluation, promotion, and rollback

- **Command**: `cargo test -p sintera-skills --locked` and `cargo test -p sintera-cli --locked`.
- **Result**: Passed all 10 skills and 6 CLI tests. Improving candidates reach `validating` and promote;
  regressed, tied, unchanged, malformed, timed-out, no-change, missing-baseline, unpinned-evaluator, and
  insufficient-held-out cases cannot promote. Rejection leaves current unchanged even when another
  experiment has already promoted a new version. A failed `validating` experiment resumes into rejection.
- **Evidence reproducibility**: `benchmarks/skill-fixture.json` pins training/held-out cases, seed 42,
  evaluator model/version/source hash, and its own content hash. Held-out hash binds canonical cases;
  training manifest/bundle hashes and staged trajectory count bind actual data. Optimizer-reported metrics
  are ignored. Promotion and rollback produce append-only `skillopt-evidence.v1` decisions with exact
  immutable hashes. A stale repeated promotion after rollback fails rather than reporting superseded content
  as current. `skill promote` and `skill rollback` exercise actual CLI exit codes and immutable history.

### Independent runtime oracle and full local gates

- **Command**: `cargo build -p sintera-cli --locked`, `cargo build -p sintera-skills --bin
  sintera-skillopt-experiment-fixture --locked`, and `uv run --frozen --group sdd python -I
  scripts/validate_skillopt.py --binary target/debug/sintera --fixture-binary
  target/debug/sintera-skillopt-experiment-fixture`.
- **Result**: Passed eight real optimizer-process experiments and nine immutable decisions: improving,
  regressed, tied, unchanged, malformed, timeout, no-change, and insufficient held-out data. Python invokes
  actual CLI promotion/rejection and improving rollback, then independently validates SQLite evidence,
  JSON Schemas, scores, seed/model/evaluator/process metadata, exact hashes, immutable triggers, and canary
  absence. The same helper is in required Rust CI.
- **Full gates**: Rust 1.101.0 formatting and Clippy with `-D warnings` passed; `cargo test --workspace
  --all-features --locked` passed 128/128 tests. Python `unittest` discovery passed 45/45 tests. SDD
  validation accepted 16 contracts, architecture, required artifacts, and FR/SC traceability. Both previous
  execution/verification oracles still pass. `uv lock --check` and `git diff --check` passed.
- **Convergence**: Initial T040 Converge found 11 defects recorded as T922–T932: OS isolation, decoded
  secrets, FIFO output, stale-baseline rejection, failed-validating resume, existing-current registration,
  stale promotion semantics, split/count binding, lineage replay, semver, and required trajectory count.
  Follow-up review found registry/training mount exposure (T933), resumed-baseline guards (T934), symlink
  components (T935), hard-link aliases (T936), and bundle-root path loss (T937). All have regressions and
  the full gate passes. Final scoped review reports **no findings**.
- **Packaging**: A new empty `CARGO_TARGET_DIR` dry run packaged and verified all 12 crates. No registry
  upload occurred. Clean staged-export and required remote PR results are separate evidence, not presumed
  from local packaging.



### Clean staged-export verification

- **Export**: `/var/lib/bb/projects/ai-sintera/.t040-verified.CKn3vE`, created from the staged index into a new
  empty directory with a local verification commit. The source checkout was not used as a build cache.
- **Result**: Rust 1.101.0 formatting, Clippy with `-D warnings`, and all 128 tests passed; all 45 Python
  tests passed; SDD accepted 16 contracts and FR/SC traceability; all three runtime oracles passed,
  including all eight SkillOpt modes and nine decisions. `uv lock --check` and `git diff --check` passed.
  `cargo publish --workspace --dry-run --locked` packaged and verified all 12 crates; every upload aborted
  as expected by dry run. No release or registry mutation occurred.
- **External failure and recovery**: The first final-export build stopped with `No space left on device`.
  Only generated `.t030-*`/`.t040-*` verification directories were removed to reclaim space, never source
  files. The recreated export completed the complete command set successfully.

### Remote pull request checks

- **PR**: [#27](https://github.com/ai-sintera/sintera/pull/27), implementation commit `c058580`.
- **Initial run**: [52979107550](https://github.com/ai-sintera/sintera/actions/runs/52979107550). SDD contracts
  and architecture passed; Rust failed because GitHub's Ubuntu image has no `bwrap` installed. The aggregate
  and test-report checks correctly failed. Follow-up run 52980015098 also correctly failed because
  bubblewrap could not configure loopback, and user namespaces were unavailable. The final sandbox uses
  Linux Landlock and seccomp instead; no external runtime is required. Final CI is reported below.
- **Implementation CI passed**: [run 52987012541](https://github.com/ai-sintera/sintera/actions/runs/52987012541),
  commit `adb0d84`, passed all four required checks: `Rust quality and tests`, `SDD contracts and architecture`,
  `Workspace test results`, and `Required PR checks`. The Landlock-based SkillOpt runtime oracle passed.
- **Evidence-only follow-up**: [run 52988058802](https://github.com/ai-sintera/sintera/actions/runs/52988058802),
  commit `b072ff8`, also passed all four required checks, including the Landlock SkillOpt runtime oracle.
- **Final PR-head run**: [run 52988622735](https://github.com/ai-sintera/sintera/actions/runs/52988622735),
  commit `91035d7c072a3661cd5fbe16a80807184e8b4dd0`, passed `Rust quality and tests`, `SDD contracts and
  architecture`, `Workspace test results`, and `Required PR checks`. Its tree matched the subsequently merged
  `main` revision `39ba9bd52f9f1e9604329f31da06f7b3e3bf460d`. PR #27 was merged without a T900 verdict.

## T938 run-wide concurrency-limit enforcement

### Finding and test-first reproduction

- **Independent finding**: The first T900 reviewer verdict was **FAIL** for source
  `39ba9bd52f9f1e9604329f31da06f7b3e3bf460d`: FR-006 required run-wide concurrency limits, but
  `Coordinator::claim_task` did not count active `Leased`/`Running` tasks. The reviewer found the other
  20 FR and all 10 SC supported, subject to this blocker. No final MVP pass was inferred from that partial result.
- **Coordinator test-first command**: `cargo test -p sintera-coordinator --test recovery --locked
  concurrency_limit` before implementation.
- **Result**: Expected failure, 0/2 new tests passed. With `concurrency_limit=1`, a second independent
  ready task received a new leased task, starting session, and active lease. The same tests cover idempotent
  repeated claims, running-task capacity, completion/recovery release, and a valid limit of two.
- **Storage test-first command**: `cargo test -p sintera-storage --test transactions --locked
  durable_claim_rejects_active_tasks_above_run_concurrency_limit` before implementation.
- **Result**: Expected failure. A direct durable projection append accepted the second active claim and
  committed its event. The regression requires `policy_denied`, unchanged projections, and an unchanged
  event count. An independent temporary reproduction outside the source checkout failed in the same way.

### Implementation and executed results

- **Guard**: Coordinator rejects only a new `Ready -> Leased` claim when active leased/running tasks already
  meet `Run.concurrency_limit`; idempotent repeated claims retain their existing result. Storage independently
  checks the post-transition active count inside the same immediate SQLite transaction after all pre-existing
  identity/transition validations. An over-limit append rolls back its event and every projection. No public
  contract, schema migration, dependency, or release setting changed.
- **Targeted results**: Coordinator passed 11/11 tests across four suites; storage passed 35/35 across four
  suites. The full pre-existing storage suite initially exposed an error-precedence conflict with
  `lease_cannot_reference_a_session_from_another_task`; moving the capacity check after the existing identity
  checks restored `lease_lost` and all storage tests passed on rerun.
- **Full local gates**: `cargo fmt --all --check`; Clippy with `-D warnings`; `cargo check --workspace
  --locked`; and `cargo test --workspace --all-features --locked` passed. The workspace suite measured 130/130
  tests across 42 suites on Rust 1.101.0. All three runtime oracles passed, including SkillOpt's eight modes
  and nine decisions. SDD accepted 16 contracts and traceability, `uv lock --check` passed, and Python passed
  45/45 tests. `cargo fmt --all --check` and `git diff --check` passed after the final test-only rollback
  assertion as well.
- **Remaining verification boundary**: Clean-export packaging, final-source release rehearsal, required PR CI,
  and the repeated independent T900 verdict are recorded only after their separate execution.

## T900 final MVP exit verification

### Independent verdict and reviewed source

- **Initial verdict**: **FAIL** for `39ba9bd52f9f1e9604329f31da06f7b3e3bf460d`. A fresh, read-only
  independent reviewer found 20/21 FR and 10/10 SC supported but rejected FR-006 because new claims did not
  honor `Run.concurrency_limit`. T938 tracks the non-duplicate convergence remediation.
- **Remediation verdict**: **PASS** for `32ffe3b40820e1b11d29239cd17661c107781387`. The same independent
  reviewer inspected the exact diff, surrounding implementation, and executed results and found the sole
  blocker resolved with no new blocking source finding. The source verdict covers all 21 FR and all 10 SC.
- **Final artifact verdict**: **PASS** for `32ffe3b40820e1b11d29239cd17661c107781387..1365f5d6efe28141d72027b9feaa8a861d78d52b`.
  The independent reviewer found no remaining artifact blocker, verified the generated release notes and hashes,
  and confirmed that the later changes were documentation/evidence and release-note/test corrections without
  runtime, contract, migration, or security-boundary changes.
- **Reviewer boundary**: The reviewer made no file edits, created no tasks or PRs, and did not rerun the full
  battery. It independently inspected code, tests, artifacts, and live CI, then inspected the parent's complete
  execution log. Its PASS is a source/test-evidence verdict; required PR CI remains a separate delivery gate.
- **Evidence limitation**: The durable over-limit regression is sequential and uses one `Store`; it is not a
  simultaneous two-connection race test. The reviewer independently verified `TransactionBehavior::Immediate`,
  the configured busy timeout, prior-projection loading, and fail-closed serialization by source inspection.

### Local and clean-export execution

- **Local gate set**: The exact commands in `docs/ci.md` passed on Rust 1.101.0 and uv 0.13.15. Formatting,
  Clippy with `-D warnings`, locked check/build, 130/130 Rust tests across 42 suites, and 45/45 Python tests
  passed. SDD accepted 16 contracts, architecture, required artifacts, and FR/SC traceability. Both workflows
  passed actionlint 1.7.12. Spec Kit integration was `OK`, and all three template overrides resolved.
- **Runtime oracles**: `validate_local_execution.py` validated the execution-only run, three trajectories,
  hashes, and redaction. `validate_verification.py` validated the completed run/evidence, complete SQLite event
  chain, candidate/check/review/artifact hashes, terminal decision, and redaction. `validate_skillopt.py` passed
  all eight real optimizer-process modes and nine immutable decisions, including held-out promotion/rejection
  and exact-hash rollback.
- **Clean export**: `/var/lib/bb/projects/ai-sintera/.t900-final.o2zEDp` was created with `git archive` from
  remediation source `32ffe3b40820e1b11d29239cd17661c107781387` into a new empty directory with no source
  `target/` or `.venv`. A local verification commit enabled clean packaging. An isolated Spec Kit installation
  reported 1.5.1 from commit `76b80b5f439b7413978c2b28c752a09f92918b3e`; `uv sync --frozen --group sdd`
  installed 19 locked packages with Python 3.11.14. Integration and all three template checks passed.
- **Clean results**: The complete Rust, Python, SDD, and three runtime-oracle commands passed again with 130
  Rust and 45 Python tests. `cargo publish --workspace --dry-run --locked` packaged and verified all 12 crates;
  every upload aborted as expected by dry run. No release or registry mutation occurred.
- **Cache diagnostic**: An initial packaging attempt in the reused working-tree `target/` failed because its
  stale package registry supplied an older `sintera-domain` without `ErrorCode::ExecutionFailed`. A clean
  package target succeeded, and the final clean-export packaging run passed. The reused-cache failure is not
  counted as final packaging evidence and no source files were changed to hide it.

### FR and SC exit matrix

| Criteria | Executed result |
|---|---|
| FR-001–FR-003 / SC-001–SC-003 | Clean bootstrap, integration, templates, 16 contracts, negative artifact/contract tests, and mechanical/independent traceability review passed. |
| FR-004 / SC-004 | Twelve declared crates preserve ownership boundaries; locked workspace checks and actual deterministic run/evidence fixtures passed. |
| FR-005–FR-007 / SC-004 | Run admission pins base/graph; cycle, duplicate, dependency, isolated execution, and T938 run-wide capacity tests passed. |
| FR-008–FR-010 / SC-005 | Real killed-child/restart, heartbeat/generation, late-result, bounded retry, pause/resume/cancel, capacity-release, no-dangling-lease, and snapshot/replay fixtures passed. |
| FR-011–FR-013 / SC-006–SC-007 | Candidate mismatches and failed gates are rejected; independent Python recomputes the event chain and all artifact/check/review/evidence hashes and derives the same terminal decision. |
| FR-014–FR-015 / SC-009 | Canonical trajectories, decoded-secret rejection, credential-canary scans, canonical paths, Landlock filesystem denial, and seccomp network denial passed in Rust and the three Python oracles. |
| FR-016–FR-019 / SC-008 | Immutable migration-2 registry, isolated adapter, independent held-out gate, promotion/rejection, exact-hash rollback, and ordered decision replay passed all eight modes/nine decisions. |
| FR-020 / SC-002 | Required local, clean-export, workflow-negative, and live PR gates passed; PR #28 run 53000783221 passed all four checks with active aggregate enforcement. |
| FR-021 / SC-010 | Two final-source clean release builds reproduced binary/archive hashes; the historical successful and injected-failure remote rehearsals are independently confirmed below. |

### Release rehearsal and delivery boundary

- **Implementation-source rehearsal**: Local tag `v0.1.0-rehearsal.9004` identified source `32ffe3b`.
  `scripts/release.py metadata` and `rehearse` built two new target directories. Binary SHA-256 was
  `a9e98990377bebf312c63c5657b0dabc548af45cc22715c832e23b3080fa7a4b`; archive SHA-256 was
  `8e767a4098c0d70f03c83dc14e1bf8fe43244df3b85512b0b187318527050237`. `sha256sum -c SHA256SUMS`, full
  source identity, and the five-asset boundary passed. The rehearsal created no public release or registry upload.
- **Documentation-source rehearsal**: After correcting release-note and changelog wording, local tag
  `v0.1.0-rehearsal.9006` identified final documentation source
  `1ba0f8e3c63467072fabfcc63681121cdee6cb45`. Two new target directories reproduced the same binary SHA-256
  `a9e98990377bebf312c63c5657b0dabc548af45cc22715c832e23b3080fa7a4b`; archive SHA-256 was
  `8d8ac34624852e3fa493e24a3d7bda6b6a942bae543599e6096d4bb70741b648`. Checksums, source identity, five assets,
  and the absence of superseded compile-only/runtime-pending wording passed. An intermediate `9005` rehearsal
  exposed the stale changelog limitation despite matching build hashes; the changelog correction and complete
  `9006` rerun resolved it. No public release or registry upload occurred.
- **Remote fail-closed evidence**: Successful run
  [52162739686](https://github.com/ai-sintera/sintera/actions/runs/52162739686) passed its two-build checksum
  comparison. Injected-failure run
  [52162739728](https://github.com/ai-sintera/sintera/actions/runs/52162739728) passed quality and packaging,
  failed at the intentional gate, and skipped draft creation, crate publication, and public finalization.
- **Documentation correction**: Release notes and the 0.1.0 changelog now describe the implemented deterministic
  local runtime rather than the superseded compile-only boundary. Their regression test asserts the current
  wording and non-goals, and the final rehearsal validates the actual generated notes.
- **Delivery result**: [PR #28](https://github.com/ai-sintera/sintera/pull/28), head `1365f5d`, run
  [53000783221](https://github.com/ai-sintera/sintera/actions/runs/53000783221) passed `Rust quality and tests`,
  `SDD contracts and architecture`, `Workspace test results`, and `Required PR checks` 4/4. GitHub reported
  `mergeStateStatus: CLEAN`; the active ruleset still requires the strict aggregate context. The final
  evidence-only status commit receives its own required run, which is reported at the PR and not presumed green.


## Defects found and corrected during verification

1. The first implementation run exposed a `TypeError` in required-file collection construction and a
   managed `.specify/.gitignore` modification warning. The collection was fixed and additional ignore
   rules moved to root `.gitignore`; the final integration status is `OK`.
2. Three added regression tests initially failed as intended: a duplicate FR, an unknown task FR, and
   an outside-repository symlink were accepted. Definition-aware FR/SC validation and path containment
   checks were added; all 15 tests then passed.
3. The first T002 workflow-test run found two test defects: concurrency was looked up under `jobs`
   instead of the workflow root, and the reporter assertion required a longer expression despite the
   implementation's intentional `pullRequest` alias. The tests were corrected to assert the actual
   structure and behavior; all 22 tests then passed. The workflow itself was unchanged by these fixes.
4. The first remote SDD run rejected uv setup because the pinned Action had no bundled checksum for uv
   0.13.15. The official release SHA-256 was pinned explicitly and asserted in the workflow regression
   suite. The same run independently proved that a failed dependency fails the aggregate and that the
   active `main` ruleset blocks the PR. The corrected implementation rerun then passed all four checks.
5. The first T003 actionlint run rejected `runner.temp` in job-level environment syntax. The release
   output path now uses `run_id` and `run_attempt`; both workflows passed on rerun. Two initial test
   fixture SHA-256 literals were also corrected to the actual standard hashes; all 35 tests then passed.
6. The first T010 implementation compile exposed missing direct serde linkage and SQLite's signed
   integer boundary for u64 fields. Storage now declares serde directly and uses checked u64-to-i64
   conversions. A graph assertion also incorrectly expected keys from an ID-returning method; the test
   was corrected without changing the implementation.
7. Self-review found that `TaskGraph::transition_task(..., Ready)` could bypass unfinished or failed
   dependencies. A dedicated regression first reproduced the invalid success, then the graph guard was
   added. The final complete domain, storage, workspace, and clean-export suites all passed.
8. Independent review and Converge subsequently found unvalidated stored transitions, cross-run and
   corruption paths, generation mismatches, concurrent idempotency, version/unknown-field gaps, mixed-run
   graphs, and unguarded success. T901–T906 were added and completed; the final scoped Converge reported
   zero remaining findings.
9. Follow-up review found mismatched Task/Session/Lease identities, vector-order-dependent dependency
   release, and duplicate validation preceding idempotent return. These were reproduced before their
   fixes and now pass. Release dry run also exposed a missing dependency version and package-external
   migration; both were corrected, and all eight crates subsequently packaged and verified.
10. T020 initially omitted newly declared provider contracts from the validator and used an overlong
    revision plus a schema-valid invalid example. Regression tests failed as intended; validator coverage
    and fixtures were corrected without weakening any schema.
11. The first runner implementation persisted only the current task, losing same-event dependency release;
    the next claim then rejected `pending -> leased`. Complete graph projections now accompany every task
    mutation, and successful replay matches the snapshot. The failure fixture's expectation was corrected
    to the documented `blocked` descendant state.
12. Independent Python schema validation caught `tool_call_id: null` where trajectory.v1 requires omission
    or a string. Optional serialization and explicit-null rejection were corrected and the actual fixture
    passed. Strict Clippy also corrected test-fixture process reaping and lint defects.
13. T020 Converge reproduced four critical security/lifetime defects: `.git` redirection, early-exit
    descendants holding pipes, directory creation before root containment, and credential-bearing paths.
    T911–T914 record their fixes and passing regressions; the follow-up Converge found no remaining scoped
    gaps. One early-exit test initially read `/proc` too quickly during stress repetition; a bounded poll
    replaced the single read, then both final process regressions passed 20/20 repetitions.
14. T040 registry tests initially rejected genesis `accepted -> superseded` because parent was incorrectly
    required for every non-candidate status. The transition guard was corrected and all promotion, rollback,
    and concurrent compare-current tests passed on rerun.
15. Sandbox bring-up found a file-vs-directory Landlock rule error, an unsupported bubblewrap flag, and a
    `BrokenPipe` race for early-exit commands. Hosted CI also lacked a usable bubblewrap/user-namespace
    boundary. The final adapter uses Linux Landlock and seccomp, preserves early-close semantics without
    hiding exit status, and passes outside-file, network, timeout, FIFO, and all existing process suites.
16. Benchmark replay caught a self-included content hash, a struct-vs-map canonicalization mismatch, and an
    evaluator source-hash update after formatting. All three were recomputed under the documented rules;
    package/root copies and independent Rust/Python replay now agree.
17. Converge reproduced stale-baseline and failed-validating resume defects, stale promotion after rollback,
    lineage mirror drift, and semver/schema disagreements. Dedicated regressions now prove rejection without
    unrelated current mutation, insertion-ordered replay, stale-promote failure, and contract consistency.
    A first package verification hit stale build artifacts; a fresh empty target packaged every crate cleanly.
18. Independent T900 review reproduced acceptance of a second active claim above `concurrency_limit`. T938
    added coordinator and immediate-transaction storage guards plus test-first regressions. The first guard
    placement masked an existing `lease_lost` error; moving capacity validation after identity checks restored
    the complete storage suite. The final independent source re-review passed.

## Known limitations

- T010 implements the four domain entities and durable event/projection storage. T020 now adds the
  deterministic in-process provider, a bounded trusted process adapter, structured local execution,
  guarded worktrees, and canonical trajectory filesystem artifacts. It introduces no production network
  provider, freehand harness, or production database service.
- T020 intentionally stops `execute` in `verifying`. T030's `run` now performs deterministic fixture
  checks, distinct review, immutable evidence, and replay; coordinator tests exercise killed-worker
  recovery and operator control over durable file state. There is no background coordinator service or
  production network provider. Only the fixed built-in `fixture-checks` evaluator is admitted; arbitrary
  external packs, freehand execution, and distributed recovery are not implemented.
- T030 supplies executed SC-004–SC-007 evidence and covers canaries in trajectories, logs, candidate,
  SQLite, and evidence. T040 adds executed SkillOpt registry, isolated process, held-out promotion,
  rollback, and ordered replay evidence. Only the deterministic optimizer/evaluator fixtures are exercised;
  no upstream SkillOpt installation, production model-quality result, or external optimizer deployment is
  claimed. Linux Landlock and seccomp are required for SkillOpt isolation; no external sandbox runtime is
  required. The independent source verdict and delivery boundary are recorded under T900.
- Static schema and architecture validation does not prove runtime behavior.
- The T000 clean export test used the staged Git index and a new empty directory, not a second
  networked clone. The pinned Spec Kit installation itself was tested from its official remote source.
- T002's first remote run failed at uv setup and correctly blocked merge; the explicit checksum fix and
  final implementation run passed all four PR checks with active enforcement. T003 preserves that
  aggregate as a reusable release prerequisite.
- T003 proves matching raw/archive hashes within each run and matching raw hashes across two GitHub
  Ubuntu runs. The local Debian binary hash differs from the GitHub binary hash; cross-distribution
  reproducibility is not claimed. A future cross-host guarantee requires a pinned build image/linker.
- No production GitHub release, crates.io upload, registry failure, or public rollback was executed.
  Dry runs and rehearsal runs do not prove the configured registry credential or production recovery.
  Rollback documentation was inspected, and local checksum restoration mechanics were executed.
- The independent T900 reviewer issued an initial FAIL for the FR-006 gap, a remediation-source PASS for
  `32ffe3b40820e1b11d29239cd17661c107781387`, and a final artifact PASS through `1365f5d`. Required delivery run
  53000783221 passed 4/4; the final evidence-only head remains subject to its own required run. The durable
  concurrency regression is sequential rather than a simultaneous two-connection race test; the
  immediate-transaction serialization path was independently inspected instead.

## Reviewer decision

- **Verdict**: **PASS** for all 21 FR and 10 SC. The initial independent FR-006 FAIL was resolved by T938;
  independent source and final artifact reviews passed, local/clean-export and release rehearsals passed, and
  PR #28 run 53000783221 passed all four required checks. T900 acceptance passed at reviewed head `1365f5d`.
  The final evidence-only status commit receives its own required CI run before final completion is reported.
- **Reviewer**: Independent read-only verifier, fresh initial review followed by exact-diff remediation and
  final artifact reviews; implementing-agent self-checks are recorded separately above
- **Timestamp**: 2026-12-31 (UTC)
