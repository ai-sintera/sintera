# Quickstart: Sintera Development

This quickstart covers the T000 development workflow, T001 workspace boundaries, and T010 domain and
SQLite storage behavior. Agent execution and the `sintera run` command are introduced by later tasks
and are not yet available.

## Prerequisites

- Git
- `uv` (tested with 0.13.15)
- Python 3.11 or newer, installable through `uv`
- `rustup`, used to install the exact toolchain committed in `rust-toolchain.toml`

## Prepare a clean checkout

```bash
uv tool install --force specify-cli \
  --from git+https://github.com/github/spec-kit.git@v1.5.1
specify version
uv sync --frozen --group sdd
specify integration status
./scripts/validate-sdd
```

Expected results:

- `specify version` reports CLI 1.5.1.
- Integration status is `OK`, the default integration is `claude`, and managed files are intact.
- SDD validation prints the number of checked contracts and exits zero.

Do not rerun `specify init` on an initialized checkout. The generated project state and local template
overrides are already committed.

## Check the Rust workspace

The workspace is pinned to stable Rust 1.101.0, which is also its MSRV. With `rustup` installed, the
committed `rust-toolchain.toml` selects that compiler and installs the `rustfmt` and `clippy`
components when a Cargo command needs them.

```bash
rustup show active-toolchain
cargo check --workspace --locked
cargo test --workspace --locked
```

Expected results:

- `rustup show active-toolchain` reports `1.101.0` for the host platform.
- Cargo checks all eight initial crates without updating `Cargo.lock`.
- The workspace suite passes, including domain/storage tests and the original crate smoke tests. No
  agent execution fixture or provider behavior is executed.

## Check domain transitions and durable replay

```bash
cargo test -p sintera-domain --all-features --locked
cargo test -p sintera-storage --all-features --locked
```

These tests exercise every documented Run, Task, AgentSession, and Lease edge, graph rejection and
readiness rules, bounded attempts, and stable error codes. Storage tests create isolated temporary
SQLite databases and cover migration version 1, WAL mode, atomic rollback, repeated event/request IDs,
close/reopen replay, sequence gaps, and modified event hashes. No provider credential or external
service is used. Replay fails closed on corruption; tests never rewrite an event log to make it valid.

Migration rollback is code- and data-aware: before real data exists, revert the T010 code and remove
the new local database. After event data exists, preserve the database and restore compatible code or
follow an explicit backup/recovery procedure rather than deleting the audit log.

For the release packaging boundary, keep `migrations/0001_initial.sql` and
`crates/storage/src/initial_migration.sql` byte-identical; the Python regression suite compares them.
On a clean committed checkout, `cargo publish --workspace --dry-run --locked` verifies all eight crates,
including the packaged storage migration.

## Run negative validation tests

```bash
uv run --frozen --group sdd python -I -m unittest discover -s tests -v
```

The tests operate on temporary copies. They prove that missing required artifacts, missing or invalid
contract schemas, bad examples, unknown architecture imports, and FR/SC drift return validation
errors without modifying the checkout. The same suite also checks the pull request workflow's required
commands, immutable Action revisions, cache settings, permissions, and fail-closed aggregate result.

## Reproduce pull request CI locally

Run the exact Rust and SDD gates documented in [Pull request CI](../../docs/ci.md) before opening a
pull request. GitHub publishes the final `Required PR checks` result and the separate workspace test
report; local success is not a substitute for those remote checks.

## Review the feature

1. Read `spec.md` for behavior and non-goals.
2. Read `research.md` and `decisions/ADR-001.md` for sources and technical decisions.
3. Inspect `architecture.yaml`, `data-model.md`, and `contracts/` before runtime implementation.
4. Use `tasks.md` for dependency order and the verification matrix.
5. Use `evidence.md` to distinguish executed T000–T003 and T010 checks from pending runtime evidence.

## Roll back the bootstrap

Before T001, revert the T000 commit to return to the prior documentation-only state. After later
tasks land, review and revert their dependencies with the bootstrap; do not delete only the schemas
while dependent code still consumes them.
