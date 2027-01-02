# Quickstart: Validating Real Local Execution

## Current issue #29: validate the design without provider access

From the repository root:

```bash
uv sync --frozen --group sdd
./scripts/validate-sdd
uv run --frozen --group sdd python -I -m unittest discover -s tests -v
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
```

Expected result: both MVP and `002-real-local-execution` artifacts, JSON Schema examples, OpenAPI/CLI
contracts, architecture imports, and FR/SC/task traceability validate; existing Rust regression tests
remain green. No provider credential, network call, or production runtime implementation is needed.

Useful design reading order:

1. [spec.md](spec.md) — observable behavior and FR/SC evidence map.
2. [research.md](research.md) and [decisions/](decisions/) — provider/tool/lineage/delivery decisions.
3. [data-model.md](data-model.md) and [contracts/](contracts/) — identities, states, hashes, and errors.
4. [threat-model.md](threat-model.md) and [evaluation-plan.md](evaluation-plan.md) — preimplementation
   adversarial and dogfood gates.
5. [tasks.md](tasks.md) and [evidence.md](evidence.md) — dependencies and executed versus pending evidence.

## Future offline acceptance after the owning issues implement it

The commands below are contract usage, not currently available runtime instructions. They become runnable
only when the referenced issue and its tests land. Ordinary CI must execute equivalent deterministic
fixtures without credentials or external provider access.

1. Build the workspace and validate all schemas/examples.
2. Run provider compatibility tests with an explicit scripted test provider; verify invalid streams and
   capabilities cause no tool side effect.
3. Run native-tool and evaluator security fixtures; inspect the ATK matrix and canary scans.
4. Execute the non-fixture multi-round coding fixture and independently replay its real repository diff,
   candidate lineage, checks/review, trajectory v2, and evidence v2.
5. Exercise one successful bounded repair and one exhaustion case; verify every child rechecks/reviews.
6. Inspect/accept one candidate as a new local branch, inspect/reject another, and test moved-base/dirty-
   destination conflicts. Confirm no remote/hosted PR changes.
7. Interrupt every checkpoint kind and rerun with telemetry disabled/failing; compare projections and gates.

Expected evidence is organized by the future sections in [evidence.md](evidence.md). Any skipped/unrun
case remains explicit and cannot satisfy a required criterion.

## Issue #12: offline provider gateway and separately authorized live smoke

The provider-neutral gateway and fixed-origin OpenAI Responses adapter are covered by ordinary offline
tests. Public API composition loads `run-configuration.json` plus the reviewed sibling documents
`provider-profile.json`, `disclosure-grant.json`, and `execution-policy.json`. All content hashes and
references must match. Credentials are resolved only when a call is made.

```bash
cargo test -p sintera-model-gateway -p sintera-openai-provider -p sintera-api --all-features --locked
cargo test -p sintera-cli --test execute real_provider_without_configuration --locked
```

The G1 smoke test is `#[ignore]` and never runs in ordinary CI. It requires separate operator
authorization, an operator-owned `OPENAI_API_KEY` available only to the provider process, and two
nonsecret path variables: `SINTERA_OPENAI_SMOKE_CONFIG` for the run configuration and
`SINTERA_OPENAI_SMOKE_AUTHORIZATION` for a JSON authorization containing `configuration_hash`,
`max_cost_micro_usd`, and `expires_at`. The exact configuration must limit the smoke to one provider
call, 4,096 input tokens, 64 output tokens, 60 seconds, and a priced monetary cap no greater than the
authorization. Do not put credential values in any file, command argument, prompt, or log.

After explicit authorization, run only:

```bash
cargo test -p sintera-api --test real_provider \
  opt_in_real_openai_smoke_through_public_composition -- --ignored --exact
```

Expected: one real OpenAI Responses call through public API composition with provider, exact model,
usage, latency, and priced cost metadata. Missing inputs leave G1 explicitly unrun. Live acceptance is
tracked separately in issue #38 (T604, ADR-008); an offline-only #12 delivery must not claim this evidence.
The existing `sintera run --provider openai --config ...` selection uses this same composition. Issue #30
connects it to the iterative runner without adding any deterministic-provider fallback. Issue #31 adds trusted
evaluator finalization; the lower-level `execute_real_iterative` API still intentionally returns `verifying`.

## Issue #13: offline native tools, policy, process, and approval fixtures

Inspect and validate the eight versioned native function definitions without MCP or provider configuration:

```bash
cargo test -p sintera-api --test native_tools --locked
cargo test -p sintera-tools --all-targets --locked
```

The integration fixtures exercise list/read/search/write/patch, fixed Git status/diff, fixed-argv
commands, prior policy and hash-chain audit, exact one-shot approvals, invalid/oversized input,
traversal/link/hard-link/root races, output floods, network and outside-filesystem denial, timeout,
cancellation, and descendant cleanup. They use temporary local repositories and test executables;
they require no provider credential, MCP server, external network, or live spend.

Command v1 deliberately supports only operator-configured executable/fixed arguments and an empty
model-supplied `arguments` object. Dynamic JSON-to-argv mapping is denied until separately reviewed.
`MemoryAudit` is an offline fixture sink. Issue #30 real iterative composition supplies a separate durable
control-plane `AuditSink` using the same run event store. Durable crash/restart checkpoints and the assembled
ATK verdict remain #14/#34 rather than being inferred from these scoped tests.

## Issue #30: offline iterative planner/worker/reviewer execution

Run the non-fixture scripted provider integration suite:

```bash
cargo test -p sintera-runner --test iterative --locked
```

The seven ordinary offline cases cover a real three-worker-tool-round Git diff plus planner/reviewer rounds,
durable scheduler/lease/event replay, candidate-pinned independent review, worker path denial, repository and
model prompt-injection labels, explicit provider failure without fixture fallback, round/context/token/time/
no-progress/cancellation stops, redacted canonical model/tool results, and immutable failed/cancelled partial
EvidenceBundle 2.0. No case contacts OpenAI or requires a credential.

Successful execution returns `Run.verifying` with trajectory v2 files, `patch.diff`, a candidate record, and a
review bound to that exact revision. Pre-candidate planner/worker trajectories retain a nullable candidate;
the reviewer trajectory contains the resulting candidate. The runner never fabricates trusted checks or a
completed EvidenceBundle. Callers needing the scoped result directly use `execute_real_iterative`; public
`run_real` and the CLI continue through issue #31 trusted checks. Failed and cancelled execution writes
read-only `partial-evidence.json` and embeds the identical value/hash in the terminal run event.

## Issue #31: offline trusted Rust/Node evaluator packs

Run the real project and terminal evidence fixtures:

```bash
cargo test -p sintera-evaluator --test real_packs --locked -- --test-threads=1
cargo test -p sintera-coordinator --test real_verification --locked -- --test-threads=1
cargo test -p sintera-api --test real_provider \
  public_run_composition_selects_only_exact_external_content_pinned_packs --locked -- --exact
```

The Rust fixture executes offline locked Cargo test, Clippy, check, and build. The Node fixture executes real
Node test, syntax lint, public-interface typecheck, and build commands. Each check receives a fresh detached worktree at
the candidate SHA and is removed afterward; uncommitted content in the worker worktree is not evaluated.
Fixtures require the local pinned Rust toolchain (including Clippy) and Node, but no package download,
provider credential, external network, or provider spend.

Operator configuration selects packs by exact `id`, semantic `version`, and SHA-256 `content_hash`. Beside
`run-configuration.json`, provide `evaluator-packs/<id>-<version>.json` and its declared source files. This
directory must be outside the candidate repository and contain no symlink substitution. The manifest pins
each absolute executable's SHA-256, fixed arguments, normalized working directory, explicit environment,
`network=deny`, timeout, and output bytes. Unsupported commands, credential/loader environment entries,
absolute/traversal paths, missing or modified sources, and hash mismatches fail before provider execution.
For Rust packs, `TMPDIR=target` is the sole fixed relative temporary-directory setting; the evaluator resolves
it to the fresh check worktree's canonical `target` directory. No other environment path substitution exists.

Every result records run/candidate/pack/check/command identity, status, nullable exit code, bounded redacted
diagnostics, raw-output SHA-256, timestamps, and its own content hash. Coordinator finalization writes
read-only `evaluation-<check-id>.json` plus `evidence-v2.json` and embeds the identical bundle in the terminal
verification event. A failed, denied, timed-out, or cancelled required check produces `Run.failed` with
preserved diagnostics. Repeated finalization replays the exact artifacts without rerunning checks. The v1
`fixture-checks` engine additionally requires the explicit deterministic fixture identity on the Run and is
never a real evaluator fallback.

## Future live dogfooding (#35)

First run the complete applicable offline adversarial matrix. Then freeze one manifest per evaluation
plan with exact `sintera`/`site` bases, all 12 cases, prompts, packs, policy/disclosure, price profile, and
aggregate/per-run budgets. Authorization must name the manifest hash and expiry.

Planned offline validation and separately authorized execution:

```bash
sintera benchmark validate /path/to/benchmark-manifest.json
sintera benchmark run /path/to/benchmark-manifest.json --authorize-live /path/to/live-authorization.json
```

Expected: budget reservation before each call, no call after exhaustion/revocation, explicit case accounting,
and replayable [benchmark-result.v1](contracts/benchmark-result.v1.json). A result is not practically
successful until both repositories have executed evidence, all cases are accounted for, limitations/costs/
failures are published, and at least one candidate is independently maintainer-accepted without manual
editing. Public artifact disclosure requires its own review.
