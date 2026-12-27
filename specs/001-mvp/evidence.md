# Evidence: Sintera MVP

**Scope**: Executed T000 workflow bootstrap/validation, T001 Rust workspace, and T002 pull request CI checks
**Verification date**: 2026-12-27

T001 adds executed compiler, workspace build, and compile-only smoke-test evidence. Runtime behavior,
integration, recovery, benchmark, and release evidence remains pending in `tasks.md`.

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

- **Status**: Pending initial pull request run and ruleset configuration. No remote CI or enforcement
  result is claimed by this checkpoint.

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

## Known limitations

- At the T000 checkpoint no Rust workspace existed, so its evidence correctly excluded Cargo checks.
  T001 now supplies workspace build and compile-only smoke-test evidence, but no domain behavior,
  runtime command, provider, optimizer, durable storage, or release artifact has been implemented.
- The eight smoke tests prove only that their crates compile. Runtime integration, deterministic
  execution, schema-valid trajectory generation, security boundaries, killed-worker recovery,
  candidate hash replay, held-out SkillOpt evaluation, and release rehearsal were not run and remain
  assigned to later tasks. SC-004 through SC-010 remain unsatisfied.
- Static schema and architecture validation does not prove runtime behavior.
- The T000 clean export test used the staged Git index and a new empty directory, not a second
  networked clone. The pinned Spec Kit installation itself was tested from its official remote source.
- T002 adds the pull request workflow and local regression evidence. Its initial checkpoint does not
  claim a passing remote pipeline or active merge enforcement; the remote section above records the
  actual results after publication. Release CI/CD remains assigned to T003.
- An independent reviewer verdict for T000, T001, or the complete MVP has not been issued; this
  evidence is an implementing-agent self-check.

## Reviewer decision

- **Verdict**: T000 and T001 acceptance checks passed. T002 local implementation checks passed and the
  change is ready for its pull request run; remote CI and ruleset verification remain pending at this
  checkpoint. The MVP remains active and incomplete.
- **Reviewer**: Implementing agent, self-check only
- **Timestamp**: 2026-12-27 (UTC)
