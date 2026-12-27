# Quickstart: Sintera SDD Bootstrap

This quickstart covers the T000 development workflow only. The Rust runtime and the `sintera run`
command are introduced by later tasks and are not yet available.

## Prerequisites

- Git
- `uv` (tested with 0.13.15)
- Python 3.11 or newer, installable through `uv`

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

## Run negative validation tests

```bash
uv run --frozen --group sdd python -I -m unittest discover -s tests -v
```

The tests operate on temporary copies. They prove that missing required artifacts, missing or invalid
contract schemas, bad examples, unknown architecture imports, and FR/SC drift return validation
errors without modifying the checkout.

## Review the feature

1. Read `spec.md` for behavior and non-goals.
2. Read `research.md` and `decisions/ADR-001.md` for sources and technical decisions.
3. Inspect `architecture.yaml`, `data-model.md`, and `contracts/` before runtime implementation.
4. Use `tasks.md` for dependency order and the verification matrix.
5. Use `evidence.md` to distinguish executed T000 checks from pending runtime evidence.

## Roll back the bootstrap

Before T001, revert the T000 commit to return to the prior documentation-only state. After later
tasks land, review and revert their dependencies with the bootstrap; do not delete only the schemas
while dependent code still consumes them.
