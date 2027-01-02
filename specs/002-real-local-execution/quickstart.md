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

## Future opt-in real provider smoke (#12)

Prerequisites are an operator-owned OpenAI credential available to the provider process as
`OPENAI_API_KEY`, an exact reviewed provider/model/price profile, an explicit disclosure grant for a
non-sensitive fixture, and a small authorized budget. Never place the credential in a config file,
command argument, prompt, repository, log, or benchmark artifact.

Planned public composition:

```bash
sintera run --repository /path/to/authorized-fixture \
  --brief 'Make the declared small change' \
  --provider openai --config /path/to/run-configuration.json --wait
```

Expected: a real model call through the Model Gateway, usage/latency/cost status, native tool rounds, and
candidate-pinned verification. Missing configuration/capability/credential/disclosure fails explicitly;
the deterministic fixture is never substituted. This call is skipped/unrun without separate authorization
and is not part of ordinary CI.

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
