# Research: Sintera MVP Foundation

**Date**: 2026-12-27
**Scope**: T000 bootstrap, the contracts needed to review the MVP before runtime implementation, and the T001 Rust toolchain selection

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

## Data boundary changes

T000 adds documentation and validation only; it creates no runtime database and stores no user
content. It defines future boundaries for runs, tasks, leases, events, trajectories, skills,
optimizer input/output, evaluator packs, HTTP, and CLI. Future runtime implementation must keep
credentials outside those persisted contracts and stage optimizer data in an approved directory.
T001 adds only empty Rust module boundaries and compile tests; it does not change those data
boundaries or introduce a storage implementation.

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

No unresolved question blocks T000. Runtime library selection, provider configuration, benchmark
contents, and concrete score thresholds belong to their later implementation tasks and cannot be
inferred from this bootstrap research.
