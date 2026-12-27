# Sintera SDD Bootstrap

This document records the executable Spec Kit toolchain and the boundary for reusable Sintera
customizations. The constitution itself lives only at `.specify/memory/constitution.md`.

## Pinned toolchain

| Item | Selected value |
|---|---|
| Spec Kit CLI | `specify-cli` 1.5.1 |
| Upstream release | <https://github.com/github/spec-kit/releases/tag/v1.5.1> |
| Git tag object | `98cc4491171b7037b54a6fcfc83e829b958ad5e2` |
| Source commit | `76b80b5f439b7413978c2b28c752a09f92918b3e` |
| Agent integration | `claude` (Claude Code skills mode) |
| Script flavor | `sh` |
| Tested installer | `uv` 0.13.15 |
| Validator runtime | Python 3.11 or newer; exact packages in `pyproject.toml` and `uv.lock` |

Spec Kit and PyYAML/jsonschema are MIT licensed; openapi-spec-validator is Apache-2.0 licensed.
Source and license details are recorded in `specs/001-mvp/research.md`.

## Clean-checkout setup

Run from the repository root:

```bash
uv tool install --force specify-cli \
  --from git+https://github.com/github/spec-kit.git@v1.5.1
specify version
specify integration status
uv sync --frozen --group sdd
./scripts/validate-sdd
```

The expected CLI version is 1.5.1, and integration status must report `claude` with no modified,
missing, or invalid managed files. Python dependencies are installed into the project environment;
no provider credential or runtime service is needed.

A normal clean checkout already contains `.specify/` and `.claude/skills/`: **do not run `specify
init` again**. Doing so is neither required for setup nor a safe way to refresh customized files.

## One-time initialization record

T000 executed the following from the repository root after installing the pinned CLI:

```bash
specify init . --integration claude --force --non-interactive --script sh
```

`--force` was required only because the existing repository already contained documentation and the
initial task list. Existing tracked files were clean before initialization and are preserved. The
command generated `.specify/` project infrastructure, `.claude/skills/speckit-*`, integration
manifests, and the bundled workflow. `.specify/init-options.json` records version 1.5.1 and the
selected integration.

For a future intentional Spec Kit upgrade, create a reviewed branch, update this document and lock
files, inspect the integration diff, run `specify integration upgrade claude` rather than blindly
reinitializing, and repeat all validation. Never use an unversioned upgrade in the bootstrap path.

## Project customization boundary

The active MVP customization is deliberately local:

```text
.specify/
  memory/constitution.md
  templates/overrides/       # full-file, highest-priority project templates
  schemas/                   # architecture and CLI manifest schemas
  extensions.yml             # installed extensions and declarative hook configuration
  extensions/README.md       # reserved reusable-package boundary
```

Project-local overrides replace the core `spec-template`, `plan-template`, and `tasks-template`.
They require stable FR/SC identifiers, exact write paths, tests, acceptance conditions, and executed
evidence. Inspect the active stack with:

```bash
.specify/scripts/bash/resolve-template.sh spec-template --json
.specify/scripts/bash/resolve-template.sh plan-template --json
.specify/scripts/bash/resolve-template.sh tasks-template --json
specify artifact info template:spec-template --json
```

## Future `sintera-sdd` preset and extension

No reusable `sintera-sdd` release or source repository has been selected. It is not installed, no
Sintera hook is enabled, and no unreviewed code is downloaded by bootstrap. The empty `installed`
list in `.specify/extensions.yml` is intentional and is part of the security boundary.

The future packages have separate responsibilities:

| Package | Owns | MUST NOT own |
|---|---|---|
| `sintera-sdd` preset | Stable document templates, command methodology, and reusable composition fragments | Project secrets, local registry state, or implicit executable lifecycle hooks |
| `sintera-sdd` extension | Namespaced commands, validation gates, reviewed scripts, and explicit lifecycle hooks | A second constitution, hidden template overrides, credentials, or automatic promotion decisions |
| This repository's overrides | MVP-specific FR/SC and evidence requirements | Delegation to an unversioned external source |

The reusable preset and extension share the ID `sintera-sdd` but remain separate Spec Kit packages.
A preset namespace alone does not install or enable an extension. Project overrides retain highest
priority after either package is installed.

### Installation contract for a future release

A release becomes installable only after all of the following are committed to this document:

1. Exact package versions and separate reviewed source repository URLs.
2. Immutable source commit IDs and archive SHA-256 hashes.
3. License notices, dependency requirements, and a security review of commands, scripts, and hooks.
4. Expected template priorities and an explicit list of hooks added to `.specify/extensions.yml`.
5. Rollback instructions and successful validation in a disposable initialized fixture project.

To install a reviewed release, download each archive into its own empty temporary directory, verify
its recorded SHA-256, extract and inspect it, then install from the reviewed directories:

```bash
specify preset add --dev /absolute/path/to/reviewed/sintera-sdd-preset --priority 20
specify extension add --dev /absolute/path/to/reviewed/sintera-sdd-extension --priority 20
specify preset list
specify extension list
./scripts/validate-sdd
```

Those paths are deliberately variables, not claims that a release exists. Do not use
`--trust-extension-urls` as a substitute for source and checksum review. Catalog caches,
`.registry`, local configuration, credentials, and generated runtime caches remain uncommitted.
Updates require exact versions and a new reviewed commit; `specify extension update` is not part of
reproducible bootstrap.

## Validation and evidence

```bash
./scripts/validate-sdd
uv run --frozen --group sdd python -I -m unittest discover -s tests -v
```

The first command validates required artifacts, schemas, examples, OpenAPI and CLI contracts,
FR/SC coverage, and architecture references. The second proves negative behavior in an isolated copy
of the artifacts. Actual outputs belong in `specs/001-mvp/evidence.md`; a command not run is not a
passed check.
