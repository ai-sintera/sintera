# Research: Sintera MVP Foundation

**Date**: 2026-12-27; T020 execution decisions added 2026-12-29; T030 recovery/evidence decisions added 2026-12-30; T040 SkillOpt decisions added 2026-12-31
**Scope**: T000 bootstrap, the contracts needed to review the MVP before runtime implementation, the T001 Rust toolchain, T002 pull request gates, T003 reproducible release delivery, T010 durable state, T020 local execution, T030 recovery/verification, and T040 SkillOpt integration

## Source inventory

| Source | Revision or version | License | Decision and implementation consequence |
|---|---|---|---|
| `docs/architecture.md` | repository commit `46ce70b4e97934852f2895e9e85564cfaa9dc28c` | MIT, repository `LICENSE` | Use the independent Rust control plane and adapter boundaries. No external runtime schema is reused. |
| `docs/roadmap.md` | same repository revision | MIT | Limit the MVP to local execution, recovery, immutable verification, and SkillOpt promotion. |
| `docs/sdd.md` | same repository revision | MIT | Use the complete feature artifact set and evidence-backed gates. |
| [Spec Kit v1.5.1](https://github.com/github/spec-kit/releases/tag/v1.5.1) | tag object `98cc4491171b7037b54a6fcfc83e829b958ad5e2`; source commit `76b80b5f439b7413978c2b28c752a09f92918b3e` | [MIT](https://github.com/github/spec-kit/blob/v1.5.1/LICENSE) | Pin this release for initialization and Claude integration. Bundled templates match the installed CLI and initialization needs no network after installation. |
| [PyYAML 6.0.5](https://pypi.org/project/PyYAML/6.0.5/) | exact Python package release | MIT | Parse YAML with `safe_load`; never construct arbitrary Python objects from repository YAML. |
| [jsonschema 4.26.0](https://pypi.org/project/jsonschema/4.26.0/) | exact Python package release | MIT | Validate JSON Schema 2020-12 documents and their valid and invalid examples. |
| [openapi-spec-validator 0.7.2](https://pypi.org/project/openapi-spec-validator/0.7.2/) | exact Python package release | Apache-2.0 | Validate the OpenAPI 3.1 HTTP contract independently of the JSON instance contracts. |
| [Rust 1.101.0](https://github.com/rust-lang/rust/releases/tag/1.101.0) | stable release commit `4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25`; channel date 2026-12-24 | MIT OR Apache-2.0 | Pin the T001 toolchain and MSRV to this exact stable release; install `rustfmt` and `clippy` through `rustup`. No Rust source is copied into Sintera. |
| [libc 0.2.192](https://crates.io/crates/libc/0.2.192) | exact crates.io release, already locked transitively by SQLite | MIT OR Apache-2.0 | Declare directly in the provider and worktree crates for Unix process-group signaling and no-follow file opens; never rely on a transitive dependency. |
| [bubblewrap](https://github.com/containers/bubblewrap/) | local system executable 0.12.0; Ubuntu Noble CI package 0.9.0-1build1 | LGPL-2.1+ | Run SkillOpt inside mount, user, PID, IPC, and UTS namespaces with seccomp network denial. No bubblewrap code is vendored. The adapter process hash binds both optimizer and sandbox binaries. CI installs the exact Noble package; its official .deb SHA-256 is `dde30d1f24da50446d647ed504ec8dc5a714f171974d054c70a589b48ba38b48`. |
| [actions/checkout v7.0.1](https://github.com/actions/checkout/releases/tag/v7.0.1) | commit `3d3c42e5aac5ba805825da76410c181273ba90b1` | MIT | Check out the pull request merge revision with persisted credentials disabled. Pin the full commit in CI. |
| [actions/github-script v9.0.0](https://github.com/actions/github-script/releases/tag/v9.0.0) | commit `3a2844b7e9c422d3c10d287c895573f7108da1b3` | MIT | Publish the captured `cargo test` outcome and log as a GitHub check without replacing the required test command or adding a second test runner. |
| [astral-sh/setup-uv v10.4.2](https://github.com/astral-sh/setup-uv/releases/tag/v10.4.2) | commit `36300bab3f61b84e19f32b6bd26b7897f3c7e951`; uv archive SHA-256 `0bfe1e1319fcf977189b2cae1e39de6525f9412714a580b5c6d209d03e7dceab` | MIT | Install uv 0.13.15 with required explicit checksum verification, select Python 3.11.14, and cache locked Python downloads. The Action predates uv 0.13.15 and has no bundled checksum for it. |
| [Swatinem/rust-cache v2.9.3](https://github.com/Swatinem/rust-cache/releases/tag/v2.9.3) | commit `d1527c8f67ef9af357290475d4af4b0fab8f12e0` | LGPL-3.0 | Cache Cargo registry data and `target/` build output after selecting the pinned Rust compiler; do not save failed-job output. |

Python package license identifiers were read from the matching PyPI release metadata. Transitive
versions and hashes are locked in `uv.lock`; no source from these projects is copied into Sintera.

## Decisions

### D1. Pin Spec Kit by an immutable source tag

- **Question**: Which CLI can initialize a reproducible project without relying on a moving package?
- **Decision**: Install `specify-cli` 1.5.1 from the official `v1.5.1` Git tag. The installed source
  commit is recorded above and in `docs/sdd-bootstrap.md`.
- **Consequence**: Developers use the exact bootstrap command rather than an unversioned upgrade.
  Upgrades require a reviewed change to the bootstrap document and generated artifacts.

### D2. Use the Claude integration without changing the core process

- **Question**: Which installed agent integration should own the generated Spec Kit skills?
- **Decision**: Use `--integration claude`, shell scripts, and the default generated skills mode.
- **Consequence**: Commit `.claude/skills/speckit-*` and the integration manifests. The integration is
  an interface to the same workflow, not a second constitution or a separate feature store.

### D3. Keep Sintera customizations local until they stabilize

- **Question**: Should the reusable preset and extension be implemented before their boundary is
  exercised by the MVP?
- **Decision**: Use project-local full-file overrides for the MVP. Reserve `sintera-sdd` as the future
  preset and extension ID, but install neither now. `.specify/extensions.yml` therefore has an empty
  `installed` list and no active Sintera hooks.
- **Consequence**: The override resolver takes precedence and remains inspectable. The future preset
  owns stable templates and methodology; the future extension owns commands, validation, scripts,
  and lifecycle hooks. Activation must follow the installation contract in the bootstrap document.

### D4. Validate artifacts with locked, cross-platform Python tooling

- **Question**: How can a clean checkout validate YAML, JSON Schema, and OpenAPI before a Rust
  workspace exists?
- **Decision**: Add a small Python validator, a `uv`-locked SDD dependency group, and one shell entry
  point. Python 3.11 or newer is required; validation does not import runtime crates or need provider
  credentials.
- **Consequence**: `./scripts/validate-sdd` is the required local and future CI gate. Negative tests
  prove that missing artifacts, invalid schemas, invalid examples, and traceability drift fail.

### D5. Use JSON Schema 2020-12 and OpenAPI 3.1

- **Question**: Can existing contracts be reused instead of defining a Sintera-specific envelope?
- **Decision**: Define independent Sintera contracts. JSON instance contracts use JSON Schema
  2020-12; HTTP uses OpenAPI 3.1; CLI and architecture manifests have their own versioned JSON
  schemas. Every instance schema contains valid and invalid examples and Sintera provenance metadata.
- **Consequence**: Unknown `schema_version` values can fail closed at runtime. External references are
  explicit and do not inherit an upstream runtime's private schema.

### D6. Preserve immutable revision and artifact identity

- **Question**: Which identity prevents stale review or evaluation results?
- **Decision**: Use full hexadecimal Git revisions for base and candidate identity and SHA-256 for
  artifacts. Runs and events carry candidate identity; optimizer and evaluator contracts carry
  version and manifest hashes.
- **Consequence**: Contract tests reject malformed and mismatched identifiers. Runtime tasks must bind
  checks and evidence to one candidate before accepting output.

### D7. Pin the initial Rust toolchain and MSRV to stable 1.101.0

- **Question**: Which compiler should a clean T001 checkout use, and what minimum version can build it?
- **Decision**: Select the official stable Rust 1.101.0 release published on 2026-12-24, source commit
  `4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25`, for both `rust-toolchain.toml` and the workspace
  `rust-version`. Use edition 2024 and resolver 3, which this release supports. Install the minimal
  toolchain plus `rustfmt` and `clippy`.
- **Consequence**: `rustup` automatically selects the recorded compiler in a checkout, while Cargo
  rejects compilers older than the MSRV. T001 uses no third-party Rust crates, so its lock file records
  only the eight workspace packages. Raising or lowering the toolchain/MSRV requires a reviewed change
  and repeated workspace checks.

### D8. Fail closed through one aggregate pull request check

- **Question**: How can all Rust and SDD gates run reproducibly and block merge without exposing
  credentials to pull request code?
- **Decision**: Use `pull_request` on GitHub-hosted Ubuntu 24.04, immutable full-commit Action
  references, the committed Rust toolchain, uv 0.13.15/Python 3.11.14, `--locked`/`--frozen`
  dependencies, and separate Rust and SDD jobs. A third `Required PR checks` job runs for every needs
  result and succeeds only when both are `success`. The `main` ruleset requires that context. Capture
  the exact `cargo test --workspace --all-features --locked` output and create a `Workspace test
  results` check through the scoped GitHub token; do not introduce another test runner. Same-repository
  failures to publish are fatal. Fork pull requests use the ordinary Rust job check and log because
  GitHub deliberately makes their token read-only. Disable persisted checkout credentials and never
  use `pull_request_target`.
- **Consequence**: A failed or cancelled dependency cannot be hidden by skipped steps, the aggregate is
  the single branch-protection context, and old test output cannot replace the required Rust command.
  Cache keys include the lock/toolchain inputs and failed Cargo jobs do not save output. Reverting the
  workflow requires coordinated removal or replacement of the required ruleset context.

### D9. Gate immutable tagged artifacts and two-stage publication

- **Question**: How can the MVP rehearse a release without exposing a registry token or mistaking a
  compile-only CLI for a completed runtime?
- **Decision**: Support only `x86_64-unknown-linux-gnu` and the `sintera-cli` package's `sintera` binary
  in `release.toml`. A production tag is exactly `v<Cargo workspace version>` on `origin/main`;
  `v<version>-rehearsal.<n>` is non-publishing, and its optional `.gate-failure` suffix deliberately
  fails after artifact verification. Make T002 CI reusable through `workflow_call`, but publish its
  custom test check only for a real `pull_request` payload. After the aggregate passes, validate a clean
  tag/source/changelog, run `cargo publish --workspace --dry-run --locked`, and build twice with Rust
  1.101.0 into separate target directories. Set `SOURCE_DATE_EPOCH` from the source commit, disable
  incremental output, strip debug data, remap workspace and Cargo home paths, and compare SHA-256 for
  both raw binaries and deterministic USTAR/gzip archives. Production first verifies token presence,
  uses the already pinned `actions/github-script` to create a private draft and upload the raw binary,
  archive, `SHA256SUMS`, `SOURCE_REVISION`, and notes, then runs `cargo publish --workspace --locked
  --no-verify`, and only then makes the draft public. `--no-verify` avoids running another crate build
  with the registry credential because the dry-run already verified every package. No new Action or
  package dependency is introduced.
- **Consequence**: Quality failure, tag/version/revision mismatch, dirty source, package failure,
  checksum mismatch, injected failure, missing token, or registry failure cannot produce a public
  GitHub release. A registry failure can leave a private draft or partially uploaded immutable crate
  versions; recovery must inspect that state rather than overwrite it. Rehearsals prove repeatability
  and gate blocking but do not prove registry credentials, actual crate upload, or public rollback.
  Rollback preserves tags/assets, demotes the faulty release and yanks only affected crate versions;
  the previous accepted artifact remains the restoration source.

### D10. Pin small Rust domain and SQLite dependencies for T010

- **Decision**: Use exact crate versions `serde 1.0.230` (MIT OR Apache-2.0,
  https://github.com/serde-rs/serde) for entity serialization, `serde_json 1.0.157` (MIT OR Apache-2.0,
  https://github.com/serde-rs/json) for deterministic JSON event payloads, `time 0.3.55`
  (MIT OR Apache-2.0, https://github.com/time-rs/time) for RFC 3339 timestamps, `sha2 0.10.9`
  (MIT OR Apache-2.0, https://github.com/RustCrypto/hashes) for event hashes, and `rusqlite 0.44.0`
  (MIT, https://github.com/rusqlite/rusqlite) with `default-features = false` and `bundled` for the
  SQLite boundary. Cargo.lock records the complete transitive versions and registry checksums.
- **Source and compatibility**: crates.io package metadata records Rust MSRVs of 1.71 for serde and
  serde_json, 1.88 for time, and 1.89 for rusqlite; all are compatible with the pinned Rust 1.101.0.
  The selected rusqlite release uses libsqlite3-sys 0.41.0 (MIT), whose bundled SQLite 3.55.0
  amalgamation identifies upstream check-in `c63252be05c68d554991a6c822b67595ea35` and the SQLite
  public-domain dedication. No upstream source code is copied manually into the repository. All 38
  registry packages in Cargo.lock were inspected through Cargo metadata; none has an unknown license.
  Bundling avoids depending on an arbitrary host SQLite installation.
- **Consequence**: `domain` remains independent of every Sintera crate and owns canonical event hash
  computation. `storage` alone depends on SQLite, applies the checked-in migration before use, enables
  foreign keys and WAL for file databases, and commits each event with its projections. Replay verifies
  sequence continuity, previous hashes, and event hashes before returning reconstructed state. Adding
  or upgrading a direct dependency requires a research/manifest review and a locked full-workspace
  rerun. The storage dependency on domain includes the workspace version as required for publication.
  The canonical root migration and the package-local storage copy are compared byte-for-byte by
  `tests/test_migration_sync.py`, so crate verification never depends on a file outside its package.
  JSON contract schemas remain unchanged; internal projection payloads live inside the existing
  event `data` object and do not alter its envelope version.

### D11. Use a deterministic structured provider and bounded process lifetime for T020

- **Decision**: Define additive `provider-request.v1` and `provider-response.v1` JSON contracts. Requests
  carry only Sintera-owned run/task/session identity, role, harness, brief, revisions, and bounded context;
  responses carry bounded messages, declarative relative writes, and optional reviewer data. Exact schema
  version `1.0`, unknown fields, oversized payloads, role-inappropriate output, and invalid paths fail
  closed. The deterministic fixture provider is in-process and needs neither credentials nor network. A
  trusted process adapter exists for protocol and timeout coverage; its executable and arguments are fixed
  by the caller, its environment is cleared, and it receives only the serialized request on stdin.
- **Lifetime and limits**: Use a monotonic deadline, piped stdin/stdout/stderr, bounded output, a new Unix
  process group, and direct `libc` 0.2.192 signaling to terminate the complete group. Always reap the
  leader and join output readers; never use a shell. Defaults are 30 seconds per provider call, 1 MiB
  stdout, 64 KiB stderr, 64 response messages, 32 writes, 512 bytes per path, and 256 KiB per write. The
  request brief is limited to 32 KiB and context to 64 KiB. No timeout output becomes a candidate.
- **Worktrees and identity**: Resolve the repository and `.sintera/worktrees` root canonically, allocate
  the run-specific path before the initial Run projection, pin a full base revision, and invoke Git without
  a shell, hooks, credential prompts, global configuration, or inherited environment. Reject absolute,
  parent-traversing, and symlink write paths. Commit with fixed non-interactive identity settings, then
  normalize every role trajectory with the resulting candidate revision. Process identity is known before
  the initial AgentSession projection. Keep the worktree for inspection and explicit later cleanup.
- **Trajectory and privacy**: Redact configured secret values before serializing messages, review text,
  patch artifacts, or logs; record rule/count metadata and hash only the redacted canonical representation.
  Persist trajectories and patch artifacts under the run's `.sintera/artifacts` directory, not as a new
  SQLite table. No provider environment or raw response is persisted. Schema validation of actual generated
  trajectories is part of the fixture acceptance command.
- **CLI and verification**: Add `sintera execute --repository <path> --brief <text> --wait` as an
  execution-only additive command returning `run.v1` in `verifying`. Existing `sintera run` retains its
  all-gates-passed zero semantics for T030.2. Reviewer output is data for that later independent gate,
  not self-approval. ADR-002 records the additive contracts and `api -> runner` composition boundary.
- **Consequence**: T020 can prove one no-credential fixture, worktree confinement, heartbeat/lease renewal,
  canonical normalization, credential-canary redaction, and bounded descendant termination. Production
  network providers, freehand execution, final evidence bundles, recovery orchestration, and operator
  pause/cancel remain later work and cannot be inferred from this fixture.

### D12. Use resumable generation recovery and event-anchored evidence for T030

- **Decision**: Implement stale recovery in `coordinator` over the existing SQLite projections and event
  log. Persist stale marking, retirement/release/retry, and ready requeue as separate idempotent steps so
  a restart can continue each one. Keep attempt increments on claims, retire before requeue, and reject
  late results by task/session/lease generation and expiration. Add a direct `starting -> stale` recovery
  edge for a persisted lease that expires before activation. Pause gates claims, resume reconciles
  retry-wait tasks, and cancellation uses a caller-supplied terminator before reporting no active lease.
- **Storage integrity**: Strengthen migration-version-1 projection validation without changing its schema:
  initial claims require active matching session/lease identities and no unreleased earlier task lease;
  successful task completion requires the current active generation and same-event session completion and
  lease release. Expose verified raw run events for audit/evidence replay. Recovery events carry stable
  request IDs and no raw provider output.
- **Verification**: Add `coordinator -> evaluator` and `evaluator -> providers`. Refactor the existing
  T020 process-group implementation into a generic bounded command primitive with explicit environment,
  no shell, canonical working directory, bounded I/O, monotonic timeout, descendant termination, and
  reaping. The built-in `fixture-checks` pack uses only fixed local Git inspection commands. Its root
  manifest is the review source and a byte-identical package-local copy is embedded for released crates;
  a sync test prevents drift. The pack hash covers canonical manifest content excluding `content_hash`,
  a separator, and the built-in check implementation source.
- **Evidence**: Add `evidence-bundle.v1`. Independently parse and hash every trajectory and referenced
  artifact, extract exactly one review from the completed reviewer session, and pin every check/review to
  the run candidate. Write `evidence.json` once with read-only permissions and embed the identical bundle
  in the terminal event. A crash between those operations is reconciled by validating and reusing only an
  equivalent prepared bundle. Replay requires the terminal event and file, verifies the event chain and
  all content hashes, and derives the same completed/failed decision from checks and review.
- **Compatibility and consequence**: No new third-party Rust package is introduced. Reuse exact locked
  serde, serde_json, time, sha2, rusqlite, libc, and the existing Git executable. Existing provider,
  trajectory, run, CLI v1, and migration-version-1 contracts remain unchanged. `execute` keeps its T020
  behavior; the already-declared `run` command gains its promised terminal semantics. Arbitrary external
  evaluator pack loading, production network providers, distributed recovery, and SkillOpt promotion are
  not introduced. ADR-003 records the architecture, additive contract, recovery edge, and rollback rules.

### D13. Use migration 2 and independently recomputed SkillOpt decisions for T040

- **Decision**: Keep Skill/Experiment and their evaluation/decision documents in `domain`, persist them in
  additive SQLite migration 2, and compose workflows in `skills`. Use immediate compare-current
  transactions for promotion/rollback and stable decision identities for idempotency. Do not coerce skill
  experiments into run-scoped Git events. Actual local runs resolve or register the deterministic baseline
  and pin its current accepted version plus the existing evaluator identity before initial admission.
  Rejection remains valid after another experiment supersedes its baseline; no unrelated current version
  changes. Failed validating experiments resume into rejection, and ordered registry replay reproduces all
  statuses/current from immutable decisions.
- **Process boundary**: Add `skillopt-adapter -> providers` for the existing bounded process-group command.
  The adapter takes an exact executable and optimizer identity, stages only canonical relative paths,
  clears the environment, and enforces input/patch/output/timeout limits. Bubblewrap provides mount,
  user, PID, IPC, and UTS namespaces plus a seccomp filter denying socket creation: training inputs are private read-only data bindings, a
  separate output parent is writable and must be empty before launch, the optimizer and runtime libraries
  are read-only, and the staging root/registry/storage paths are not mounted. Hard-link and symlink aliases
  are rejected. `process_hash` binds SHA-256 values of
  both optimizer and bubblewrap. Exact schema versions, required nullable fields, decoded secret strings,
  trajectory hashes/counts, candidate content hashes, and experiment/optimizer identity are validated before
  import. Output must be a regular file opened with nonblocking/no-follow semantics. `max_input_bytes` is
  added before the first adapter implementation.
- **Evaluation**: Add `skill-benchmark.v1` with separate training/held-out cases and hashes, seed,
  minimum held-out size, metric/tie policy, and evaluator identity. Add `skillopt-evidence.v1` with the full
  benchmark, independently recomputed scores, optimizer process metadata, gate failures, and decision
  identities. Held-out manifest hashes bind canonical cases, while training manifest/bundle hashes and
  staged file counts bind actual data. Optimizer metrics are ignored. Storage rechecks the deterministic
  gate before promotion; malformed/timeout rejection can persist without importing a candidate. Rollback
  requires exact prior accepted content and retains every decision. Semver labels and required training
  trajectory count match their published contracts.
- **Dependencies and provenance**: No third-party crate, Action, Python package, external evaluator, or
  upstream SkillOpt distribution is added. Bubblewrap (0.12.0 locally, Ubuntu Noble 0.9.0-1build1 in CI) is
  an explicit system runtime dependency under LGPL-2.1+; no bubblewrap source is vendored. The committed `sintera-skillopt-fixture` executable is
  test infrastructure, not a claim of upstream SkillOpt provenance or model quality. Production integrations
  must separately review and pin their optimizer source, version, license, executable hash, and model.
- **Compatibility and rollback**: Migration 0->1->2 and 1->2 preserve all existing run/event tables. New
  benchmark and decision contracts are additive. Rollback requires a migration-2-compatible reader and
  preserves versions, experiments, and decisions. ADR-004 records architecture and recovery details.

## Data boundary changes

T000 adds documentation and validation only; it creates no runtime database and stores no user
content. It defines future boundaries for runs, tasks, leases, events, trajectories, skills,
optimizer input/output, evaluator packs, HTTP, and CLI. Future runtime implementation must keep
credentials outside those persisted contracts and stage optimizer data in an approved directory.
T001 adds only empty Rust module boundaries and compile tests; it does not change those data
boundaries or introduce a storage implementation. T002 stores the captured cargo test log in a GitHub
check, truncated to the service output limit, and uses the automatic scoped token only for that check.
No provider credential is requested or read. Future tests must keep secrets out of stdout/stderr just as
they must keep them out of other evidence. T003 persists only the CLI bytes, source revision, changelog,
and hashes in release assets; rehearsal output stays in the runner and step summary. The crates token
is present only in the production token-preflight and registry steps, is passed through the environment
rather than command arguments, and is absent from rehearsal and verification jobs.

T010 introduces the first runtime database: migration-versioned SQLite event storage and JSON
projections for the four implemented entities. It stores no provider credentials, optimizer input, or
arbitrary repository content. Internal projection snapshots are carried in the existing event `data`
object, hashed with their envelope, and checked during replay. Skill, Experiment, trajectory, and
optimizer persistence remain later boundaries.

T020 stores the existing run/task/session/lease projections in migration-version-1 SQLite and adds a
filesystem artifact boundary under the fixture repository's `.sintera/artifacts/<run-id>` directory.
Canonical trajectories and redacted patch files carry no environment dump, provider credential, or raw
provider response. Worktrees live under `.sintera/worktrees/<run-id>`. Provider process stdin contains
only the versioned request, and its environment is empty. Candidate commits and refs remain Git data;
rolling back code never deletes the event log or rewrites a recorded trajectory hash.

T030 adds recovery/late-rejection/terminal events and one `evidence.json` filesystem artifact to those
same boundaries. Evidence contains candidate-pinned decisions, hashes, timestamps, and recovery event
references, not raw provider responses, evaluator stderr, environment dumps, or credentials. Fixed Git
check commands receive an explicit non-secret environment and bounded input/output. The event-embedded
bundle and filesystem file remain separate copies for tamper-evident replay; neither may be rewritten to
make a changed candidate or decision appear valid.

T040 adds skill registry projections and append-only decisions to the same local SQLite file through
migration 2. Bubblewrap mounts only read-only training inputs and a dedicated writable output parent; the
staging root and registry/storage paths are not mounted. Socket creation is denied by a seccomp filter.
Optimizer staging
contains only declared redacted baseline/training data and no credential environment. Benchmark and
decision documents retain content/process hashes and independently computed scores, not raw stderr or
inherited environments.
Rejected adapters can leave rejection evidence without candidate content; promotion and rollback never
erase prior evidence or skill content.

## Expected failure modes and measurements

| Failure | Required behavior | Measurement |
|---|---|---|
| Missing artifact or schema | Nonzero validation with the affected path | Negative unit tests and SC-002 |
| Invalid contract or example | Nonzero validation naming the contract | JSON Schema/OpenAPI tests |
| Unsupported contract major | Admission fails before external execution | Later contract tests for FR-017 |
| Cycle or duplicate task key | Plan rejection before execution | Later scheduler tests for FR-006 |
| Stale worker or late result | Retire, bounded requeue, and reject stale generation | Recovery fixture for SC-005 |
| Candidate revision mismatch | Reject review, checks, and evidence | Verification fixture for SC-006 |
| Secret in trajectory or optimizer input | Redact or reject before persistence | Canary fixture for SC-009 |
| Regressed optimizer candidate | Reject without changing current skill | Held-out fixture for SC-008 |
| Rust/SDD job fails or is cancelled | Aggregate required check fails and `main` rejects the result | All needs-result combinations in workflow tests plus live ruleset/PR inspection |
| Fork cannot publish a custom check | Read-only Rust job remains authoritative; no privilege escalation | Workflow permission/fork-path inspection and documentation |
| Release tag/version/source mismatch | Stop before build or publication and name the mismatch | Metadata unit tests and live rehearsal inspection |
| Repeated release builds differ | Stop before draft creation or registry upload | Local and remote SHA-256 comparison |
| Required release gate is injected as failed | Publication is skipped and previous accepted release stays active | `.gate-failure` test-tag run and absent-release API query |
| Registry fails after draft creation | Draft remains private; preserve partial registry state for recovery | Static job-order/condition tests and documented recovery; live registry fault not injected |

No unresolved question blocks T000. Runtime library selection, provider configuration, benchmark
contents, and concrete score thresholds belong to their later implementation tasks and cannot be
inferred from this bootstrap research.
