# Release CI/CD

The release workflow builds the `sintera` CLI for `x86_64-unknown-linux-gnu`.
The current artifact includes
the implemented deterministic local execution, recovery, verification, and
skill-promotion behavior. Production network providers, arbitrary evaluator packs, upstream SkillOpt
distribution, and production model-quality claims remain outside scope.
`.github/workflows/release.yml` runs for `v*` tags and keeps
all quality, reproducibility, and publication decisions attached to one full source revision.

## Release policy and assets

`release.toml` selects the `sintera-cli` package, `sintera` binary, and target. The Cargo workspace
version and changelog must agree with the tag:

- Production: `v<workspace version>`, for example `v0.1.0`. The tag commit must be reachable from
  `origin/main`.
- Rehearsal: `v<workspace version>-rehearsal.<positive integer>`, for example
  `v0.1.0-rehearsal.1`. This may run on a review branch but can never create a release or receive the
  crates.io token.
- Failed-gate rehearsal: append `.gate-failure`, for example `v0.1.0-rehearsal.2.gate-failure`.
  After a successful repeated build, this deliberately exits nonzero before any publication step.

A successful repeated build emits a raw executable, a deterministic `.tar.gz`, `SHA256SUMS`,
`SOURCE_REVISION`, and `RELEASE_NOTES.md`. The notes contain the matching `CHANGELOG.md` section, full
source commit, target, and raw/archive SHA-256 values. Existing releases and assets are never replaced.

## Workflow gates and credential boundary

1. The `quality` job calls `.github/workflows/ci.yml` through `workflow_call`. The same formatting,
   Clippy, workspace tests, lock checks, SDD validation, and Python tests required for a pull request
   must succeed. The custom `Workspace test results` check remains pull-request-only because a reusable
   tag invocation has no pull request payload.
2. The release job checks out the tag with full history and no persisted credentials, selects Rust
   1.101.0, and validates tag/version/source/clean-tree/changelog identity. Production tags must be on
   `origin/main`; rehearsal tags skip only this branch-membership check.
3. `cargo publish --workspace --dry-run --locked` packages and verifies every workspace crate without
   a registry token.
4. `scripts/release.py rehearse` builds the same source twice into separate, new target directories.
   Cargo target caching is disabled for the release job. Both runs use `SOURCE_DATE_EPOCH` from the
   commit, one codegen unit, no incremental state or debug data, stripped symbols, and remapped
   workspace/Cargo paths. Different raw bytes or archive bytes stop the workflow. The gate proves repeat
   builds on the pinned `ubuntu-24.04` CI environment; it does not claim byte identity across different
   host distributions/linkers. Use a fresh CI rehearsal tag, rather than a Debian/macOS local build, for
   an independent comparison with the release hash.
5. Only a production tag proceeds past this point. A preflight requires `CARGO_REGISTRY_TOKEN` before
   creating any release. The token is passed through the environment, never as a command argument, and
   is absent from quality, build, and all rehearsal steps.
6. The pinned `actions/github-script` creates a **private draft**, uploads the five assets, and records
   its release ID. `cargo publish --workspace --locked --no-verify` then uploads the already dry-run
   verified crates without running another build under the registry credential. Only after registry
   success does a final pinned Action make that same draft public.

A failed quality job skips the release job. A failed metadata, package, reproducibility, injected,
registry-preflight, draft, or crate step prevents draft finalization. A draft left by a failed run is
not a public release. Do not add provider credentials to this workflow.

## Local verification

Install the committed Rust toolchain and Python 3.11+; no registry token is needed. From a clean,
committed checkout, create a numeric local rehearsal tag at the current commit and use new temporary
paths:

```bash
source_commit="$(git rev-parse HEAD)"
test_tag="v0.1.0-rehearsal.9001"
git tag "$test_tag" "$source_commit"
work_dir="$(mktemp -d)"
python3 scripts/release.py metadata \
  --tag "$test_tag" --source "$source_commit" --output "$work_dir/metadata.txt"
python3 scripts/release.py rehearse \
  --tag "$test_tag" --source "$source_commit" --output "$work_dir/release"
cargo publish --workspace --dry-run --locked
cat "$work_dir/release/SHA256SUMS"
cat "$work_dir/release/SOURCE_REVISION"
```

Run the normal local gates and static workflow checks as well:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
uv lock --check
./scripts/validate-sdd
uv run --frozen --group sdd python -I -m unittest discover -s tests -v
actionlint .github/workflows/ci.yml .github/workflows/release.yml
```

Delete only the local rehearsal tag after the inspection: `git tag -d "$test_tag"`.

## Remote test-tag rehearsal

After pushing the review branch, choose an unused numeric suffix. Pushing these tags is the requested
SC-010 rehearsal; they do not publish anything:

```bash
source_commit="$(git rev-parse HEAD)"
success_tag="v0.1.0-rehearsal.1"
failure_tag="v0.1.0-rehearsal.2.gate-failure"
git tag "$success_tag" "$source_commit"
git tag "$failure_tag" "$source_commit"
git push origin "$success_tag" "$failure_tag"
```

Open both `Release` runs. The first must pass quality, packaging, and repeated build, print matching
hashes in the step summary, and skip all production steps. The second must pass the same build and then
fail at `Inject the requested rehearsal gate failure`; every publication step must be skipped. Confirm
that neither tag has a release:

```bash
gh api repos/ai-sintera/sintera/releases/tags/$success_tag  # expected HTTP 404
gh api repos/ai-sintera/sintera/releases/tags/$failure_tag  # expected HTTP 404
```

After recording run URLs and results, remove only these rehearsal refs locally and remotely:

```bash
git push origin --delete "$success_tag" "$failure_tag"
git tag -d "$success_tag" "$failure_tag"
```

Deleting a rehearsal ref does not alter the source commit or any published release. Use fresh numeric
suffixes for another rehearsal so run identity remains unambiguous.

## Production release

Before the first production tag, a maintainer must configure a scoped crates.io token as the GitHub
Actions secret `CARGO_REGISTRY_TOKEN`. It should have publish permission only for the intended Sintera
crates and must be rotated/revoked according to registry policy. The workflow fails preflight when it is
absent. Confirm the previous successful release and its checksum before proceeding.

After the reviewed release commit is on `main`, create exactly the version tag and inspect the run:

```bash
git fetch origin main
source_commit="$(git rev-parse origin/main)"
version="$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')"
git tag "v$version" "$source_commit"
git push origin "v$version"
gh run list --workflow release.yml --limit 5
```

Do not tag a pull request head or use a rehearsal suffix for production. A successful run publishes the
draft only after crates.io succeeds. Verify the source, all five assets, and crate versions before
announcing it. This task's rehearsal does not execute or claim this production step.

## Failure recovery and rollback

### Private draft or partial registry upload

If draft creation/upload fails, leave the draft private and inspect the failed run. If crate upload
fails, inspect every workspace package/version on crates.io before retrying; some immutable versions may
already exist. Do not blindly rerun `--workspace`, and never replace an uploaded asset to make a retry
look clean. Complete only the missing crate versions with reviewed `cargo publish -p <crate> --locked
--no-verify` commands, verify the draft assets against `SHA256SUMS` and `SOURCE_REVISION`, then publish
the existing draft. If the release should not proceed, delete only the confirmed private draft with
`gh release delete <tag> --yes` (without `--cleanup-tag`) and yank any newly published faulty crate
versions as below. Keep the failed run as evidence.

### Return to the previous accepted release

Never rewrite a tag or mutate a published asset. Identify the faulty release and the previous accepted
release, download the previous raw binary/archive and its `SHA256SUMS`, and verify them in a new empty
directory:

```bash
previous="v<previous-version>"
faulty="v<faulty-version>"
mkdir "$previous-rollback"
cd "$previous-rollback"
gh release download "$previous" --repo ai-sintera/sintera \
  --pattern 'sintera-*' --pattern 'SHA256SUMS' --pattern 'SOURCE_REVISION'
sha256sum -c SHA256SUMS
git ls-remote https://github.com/ai-sintera/sintera.git "refs/tags/$previous"
```

The recorded source and hashes must match the prior accepted evidence. Demote the faulty GitHub release
to prerelease and make the verified previous release latest (these commands change release visibility,
not artifact bytes):

```bash
gh release edit "$faulty" --repo ai-sintera/sintera --prerelease
gh release edit "$previous" --repo ai-sintera/sintera --latest --prerelease=false
```

Yank every faulty workspace crate version that was actually published, for example:

```bash
cargo yank -p sintera-cli --version <faulty-version>
cargo yank -p sintera-domain --version <faulty-version>
# Repeat for the other affected workspace crates; do not yank the previous accepted version.
```

Yanking prevents new dependency selection; it cannot recall downloaded packages or installed binaries.
Operators restore the previous verified artifact above. If a crate was yanked in error, a maintainer can
use `cargo yank --undo` only after reviewing the same evidence. Record the release IDs, source commits,
hashes, affected crates, commands, and observed results in `evidence.md`.

### Roll back this automation

Revert `release.yml`, `release.toml`, `scripts/release.py`, the release tests, and this document together;
retain published tags/assets for audit. Remove the release job's registry secret only after any active
production run finishes. Keep `workflow_call` in `ci.yml` if another reviewed caller still needs it, and
keep the `Required PR checks` ruleset context unchanged. Rolling back automation never substitutes for
returning users and registry consumers to the previous accepted artifact.
