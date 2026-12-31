# Pull request CI

`.github/workflows/ci.yml` runs for opened, synchronized, reopened, and ready-for-review pull
requests. A new head cancels the superseded run for that pull request. T003 also exposes the same jobs
through `workflow_call`; `.github/workflows/release.yml` invokes them before any tagged release build.
A reusable invocation uses its run ID for concurrency and skips only the pull-request-specific custom
test check because no pull request payload exists. All Rust, SDD, and aggregate gates still run. The
workflow changes no runtime behavior and needs no provider credentials.

## Required checks

| Job | GitHub check | Commands and behavior |
|---|---|---|
| `rust` | `Rust quality and tests` | Installs Rust 1.101.0 plus pinned uv/Python, restores Cargo caches, runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and `cargo test --workspace --all-features --locked`. It then builds the CLI and executes all three runtime oracles. `validate_local_execution.py` validates the execution-only run and three generated trajectories against JSON Schemas, recomputes SHA-256, and scans for a credential canary. `validate_verification.py` runs `sintera run`, validates `evidence-bundle.v1`, verifies the complete SQLite event hash chain and terminal event/file equality, replays every artifact/check/review/bundle hash, and checks read-only evidence and redaction. `validate_skillopt.py` runs eight real optimizer-process experiments plus CLI promotion/rollback, independently replays scores and decision hashes from SQLite, and checks immutable triggers, bubblewrap mount/network isolation, and credential isolation. The Rust job installs Ubuntu Noble `bubblewrap=0.9.0-1build1`; local verification uses 0.12.0. Evidence binds both optimizer and sandbox executable hashes. |
| `sdd` | `SDD contracts and architecture` | Installs uv 0.13.15 and Python 3.11.14, runs `uv lock --check`, `./scripts/validate-sdd`, and `uv run --frozen --group sdd python -I -m unittest discover -s tests -v`. The validator covers contracts, examples, the architecture manifest, and FR/SC traceability. |
| `required` | `Required PR checks` | Runs after both dependencies for every result. It succeeds only when both results are exactly `success`; `failure`, `cancelled`, and `skipped` fail closed. |

The repository's `main` ruleset must require **`Required PR checks`** with its up-to-date branch policy.
Requiring only the custom test report is insufficient because fork tokens are intentionally read-only;
the aggregate check is the single merge gate. Inspect the live configuration with:

```bash
gh api repos/ai-sintera/sintera/rulesets/30556596
```

The configured `required_status_checks` rule must contain context `Required PR checks`. Do not remove
that context while the workflow remains the FR-020 delivery gate.

## Test results as GitHub checks

The Rust job captures the exact required cargo test command with `tee`. `actions/github-script` then
publishes a **`Workspace test results`** check on the pull request head, including its conclusion and
up to the last 60,000 log characters. The complete output remains in the Rust job log. A separate step
restores a failed cargo test exit status after publication, so successful reporting cannot hide a test
failure.

For a same-repository pull request, failure to publish this report fails the job. For a fork pull
request GitHub downgrades the token to read-only, so the ordinary Rust job check and its complete log
are the report; the workflow never escalates to `pull_request_target`. `Required PR checks` remains
mandatory in both cases.

## Determinism, caching, and credentials

- Every external Action is pinned to a full reviewed commit. Versions, commits, licenses, and the
  selection rationale are recorded in [`specs/001-mvp/research.md`](../specs/001-mvp/research.md).
- Rust is exactly 1.101.0 with `clippy` and `rustfmt`; Cargo commands use `--locked` wherever
  dependencies are resolved. `Swatinem/rust-cache` caches Cargo registry data and `target/`, including
  workspace build output, and does not save failed-job output.
- uv is exactly 0.13.15 with required archive checksum verification, Python is exactly 3.11.14, and
  Python packages come from `uv.lock` through `--frozen`. The workflow pins the official
  `uv-x86_64-unknown-linux-gnu.tar.gz` SHA-256 explicitly because the selected Action release predates
  this uv release. The uv cache is keyed by `uv.lock`.
- Checkout does not persist credentials. Top-level token access is `contents: read`; only the Rust job
  adds `checks: write` for the test report. No `secrets` value, provider token, runtime service, or
  privileged pull request trigger is used.
- Jobs have explicit timeouts of 20, 15, and 5 minutes. Cache restoration is an optimization, never a
  substitute for locked dependency resolution or a passing gate.

## Reproduce locally

From the repository root, with `rustup` and `uv` installed:

```bash
rustup show active-toolchain
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo build -p sintera-cli --locked
cargo build -p sintera-skills --bin sintera-skillopt-experiment-fixture --locked
uv run --frozen --group sdd python -I scripts/validate_local_execution.py --binary target/debug/sintera
uv run --frozen --group sdd python -I scripts/validate_verification.py --binary target/debug/sintera
uv run --frozen --group sdd python -I scripts/validate_skillopt.py --binary target/debug/sintera --fixture-binary target/debug/sintera-skillopt-experiment-fixture

uv lock --check
./scripts/validate-sdd
uv run --frozen --group sdd python -I -m unittest discover -s tests -v
```

When `actionlint` is available, also run:

```bash
actionlint .github/workflows/ci.yml
```

The Python suite statically checks the workflow and executes the aggregate result script for every
combination of Rust and SDD outcomes. Local results do not replace the remote pull request checks.

## Rollback

Revert the workflow, its regression tests, and this documentation together. In the same reviewed
operation, remove or replace the `Required PR checks` context in the `main` ruleset. Removing only the
workflow leaves an intentionally unsatisfiable gate; removing only enforcement silently weakens
FR-020. Keep the T001 Rust workspace and T000 SDD validator unless their own reviewed rollbacks are
requested.
