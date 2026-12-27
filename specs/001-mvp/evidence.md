# Evidence: Sintera MVP

**Scope**: Executed T000 workflow bootstrap and validation checks
**Verification date**: 2026-12-27

No result below describes an unexecuted runtime check. Runtime build, integration, recovery,
benchmark, and release evidence remains pending in `tasks.md`.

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

## Security checks

- **Inspection**: Resolved the official Spec Kit `v1.5.1` tag to its tag object and source commit;
  read the matching MIT license and exact PyPI license metadata for validation dependencies.
- **Result**: Passed. Versions, source IDs, and licenses match `research.md` and
  `docs/sdd-bootstrap.md`.

- **Inspection and tests**: `yaml.safe_load` is used for YAML; declared evaluator and optimizer
  commands are never executed; JSON/OpenAPI references are restricted to internal or in-repository
  targets; required-file reads reject resolved paths outside the repository.
- **Result**: Passed, including the dedicated outside-repository symlink regression test.

- **Command**: `git diff --cached --check`
- **Result**: Passed. No whitespace errors were reported. Status and file review found no credential
  files, local configuration, registry state, catalog caches, or virtual environment in the index.

## Defects found and corrected during verification

1. The first implementation run exposed a `TypeError` in required-file collection construction and a
   managed `.specify/.gitignore` modification warning. The collection was fixed and additional ignore
   rules moved to root `.gitignore`; the final integration status is `OK`.
2. Three added regression tests initially failed as intended: a duplicate FR, an unknown task FR, and
   an outside-repository symlink were accepted. Definition-aware FR/SC validation and path containment
   checks were added; all 15 tests then passed.

## Known limitations

- No Rust workspace, runtime, provider, optimizer, or release artifact exists in T000. Therefore
  `cargo check`, Rust formatting/lint/tests, runtime security integration, killed-worker recovery,
  candidate hash replay, held-out SkillOpt evaluation, and release rehearsal were not run.
- Static schema and architecture validation does not prove runtime behavior or satisfy SC-004 through
  SC-010.
- The clean export test used the staged Git index and a new empty directory, not a second networked
  clone. The pinned Spec Kit installation itself was tested from its official remote source.
- An independent reviewer verdict for T000 or the complete MVP has not been issued; this evidence is
  an implementing-agent self-check.

## Reviewer decision

- **Verdict**: T000 checks passed and the change is ready for maintainer/independent review; the MVP
  remains active and incomplete.
- **Reviewer**: Implementing agent, self-check only
- **Timestamp**: 2026-12-27 (UTC)
