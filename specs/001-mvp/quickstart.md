# Quickstart: Sintera Development

This quickstart covers the T000 development workflow, T001 workspace boundaries, T010 domain and
SQLite storage behavior, the T020 deterministic local execution fixture, and T030 recovery and final
verification. T020's additive `sintera execute` command stops in `verifying`; `sintera run` completes
only after independent checks, review, immutable evidence, and replay. SkillOpt promotion and the final
independent MVP verdict remain later-task boundaries.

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
- Cargo checks all eleven workspace crates without updating `Cargo.lock`.
- The workspace suite passes, including domain/storage behavior, worktree/provider/harness security
  cases, local execution, killed-worker recovery, operator control, independent verification/evidence,
  and CLI fixtures. No external provider credential or service is used.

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
On a clean committed checkout, `cargo publish --workspace --dry-run --locked` verifies all eleven
crates, including the packaged storage migration and the new execution crates.

## Check recovery and operator control

```bash
cargo test -p sintera-coordinator --test recovery --all-features --locked
cargo test -p sintera-storage --all-features --locked
```

The recovery fixture starts and kills a real fixture child, reopens its file-backed SQLite store, expires
the persisted lease, retires the old generation, requeues within budget, rejects late output, and completes
a replacement claim. Variants cover active sessions before/after heartbeat, starting-session expiry,
budget exhaustion, pause/resume, and cancellation with child reaping. Snapshot and verified event replay
must match; no recovered or cancelled task may retain an active lease.

## Execute one deterministic local fixture

Build the CLI, create a new temporary Git repository, and run the additive execution-only command:

```bash
cargo build -p sintera-cli --locked
fixture="$(mktemp -d)"
git -C "$fixture" init --quiet
git -C "$fixture" config user.name Fixture
git -C "$fixture" config user.email fixture@example.invalid
printf 'base\n' > "$fixture/README.md"
git -C "$fixture" add README.md
git -C "$fixture" commit --quiet -m base
target/debug/sintera execute \
  --repository "$fixture" \
  --brief 'Fix the fixture test' \
  --wait
```

Expected results:

- stdout is one `run.v1` JSON document with a full `base_revision`, a new full `candidate_revision`, an
  assigned canonical `worktree_path`, state `verifying`, and null `finished_at`;
- the planner, worker, and reviewer tasks each succeed once with persisted session heartbeats and
  released leases;
- the candidate adds `FIXTURE.md` only inside the run worktree and remains available in the fixture's
  Git object database;
- `.sintera/artifacts/<run-id>/` contains `patch.diff` and three `trajectory-*.json` files. Every
  trajectory references the same candidate and the redacted patch hash;
- the command needs no provider credential and makes no external provider request. Final verification
  is not claimed, so this state is not `completed` and is not the T030.2 immutable evidence bundle.

To exercise credential redaction, supply an explicit fixture-only canary through the approved
`SINTERA_SECRET_*` boundary and include it in the brief. It must be replaced in the run, candidate,
trajectories, patch, and CLI output. Do not use a real credential.

Independently validate actual generated documents and hashes with the locked Python tools:

```bash
uv run --frozen --group sdd python -I scripts/validate_local_execution.py \
  --binary target/debug/sintera
```

This helper creates its own temporary fixture, validates `run.v1` and all three `trajectory.v1`
documents with `jsonschema`, recomputes trajectory and patch SHA-256 values, checks candidate identity,
and scans persisted output for a canary. The same helper runs in required pull request CI. Inspect a
manually created fixture before removing its temporary directory; rollback preserves durable events and
candidate Git objects rather than rewriting them.

## Verify one candidate and replay immutable evidence

Run the complete command against another temporary repository (or the same fixture, which creates a new
run identity):

```bash
target/debug/sintera run \
  --repository "$fixture" \
  --brief 'Fix the fixture test' \
  --wait
```

T030 is synchronous because no background worker service is introduced; `--wait` is accepted for the
stable CLI contract and does not change the terminal semantics. Expected results:

- stdout is `run.v1` in `completed`, with a non-null `finished_at` and the pinned full candidate SHA;
- the distinct reviewer decision and every deterministic check record reference that same SHA;
- `.sintera/artifacts/<run-id>/evidence.json` is a read-only `evidence-bundle.v1` document containing the
  evaluator pack identity/hash, checks, review, four artifact hashes, recovery references, and decision;
- the terminal `verification.completed` event embeds exactly the same bundle. A failed check or
  `changes_requested` review instead produces `verification.failed`, a failed Run, preserved evidence,
  and a nonzero CLI result;
- changing evidence or any referenced artifact makes replay fail. Read-only mode prevents accidental
  writes but is not represented as protection against a malicious filesystem owner; hashes and the event
  copy provide tamper detection.

Run the independent Python oracle and the Rust gate/recovery suites:

```bash
uv run --frozen --group sdd python -I scripts/validate_verification.py \
  --binary target/debug/sintera
cargo test -p sintera-coordinator --test verification --all-features --locked
```

The Python helper invokes actual `sintera run`, validates run/evidence/trajectory/event schemas with
format checking, independently recomputes the complete SQLite hash chain, compares terminal event and
file bundles, verifies pack/source and all artifact hashes, derives the terminal decision, checks
read-only permissions, and scans for a credential canary. The same helper is a required CI step. Only the
built-in deterministic `fixture-checks` pack is supported; arbitrary external evaluator commands and
SkillOpt promotion remain out of scope.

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
2. Read `research.md` and `decisions/ADR-001.md` through `ADR-003.md` for sources and technical decisions.
3. Inspect `architecture.yaml`, `data-model.md`, and `contracts/` before runtime implementation.
4. Use `tasks.md` for dependency order and the verification matrix.
5. Use `evidence.md` to distinguish executed T000–T003, T010, T020, and T030 checks from pending
   SkillOpt evidence and the final independent MVP verdict.

## Roll back the bootstrap

Before T001, revert the T000 commit to return to the prior documentation-only state. After later
tasks land, review and revert their dependencies with the bootstrap; do not delete only the schemas
while dependent code still consumes them.
