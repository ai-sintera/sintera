# Research: Real Local Execution

**Date**: 2027-01-02
**Scope**: Contract-first architecture for issues #12, #13, #30–#35, #14, and #15. Issue #29 performs
research and writes no production runtime code and no live provider requests.

## Source inventory

| Source | Revision or version | License / boundary | Decision and implementation consequence |
|---|---|---|---|
| `specs/001-mvp/` and PR #28 | merged `origin/main` revision `bd775bd09371ac909b55af513874668460bbcb19` | MIT; completed MVP evidence | Reuse Rust domain/storage/coordinator, event log, worktrees, bounded process lifetime, candidate-pinned review, and immutable evidence. Do not rewrite `Run.completed`, fixture contracts, or MVP evidence. |
| GitHub issues #12, #13, #30–#35, #14, #15, #36 | issue bodies read 2027-01-02 | project requirements | Preserve the mandated implementation order. Native tools precede MCP; checkpoints and full observability follow the first proven real loop. |
| [OpenAI Responses API reference](https://developers.openai.com/api/reference/resources/responses) | public documentation read 2027-01-02 | external proprietary service; no source copied | Select one concrete provider, OpenAI, and one protocol profile, `openai_responses_v1`, at fixed origin `https://api.openai.com`. Treat all responses as untrusted. |
| [OpenAI function calling](https://developers.openai.com/api/docs/guides/function-calling) | public documentation read 2027-01-02 | same | Translate canonical tool definitions to function tools, accumulate streamed argument deltas per call, parse completed JSON, return an output for every continued call, and validate against Sintera schemas before dispatch. |
| [OpenAI Structured Outputs](https://developers.openai.com/api/docs/guides/structured-outputs) | public documentation read 2027-01-02 | same | Use supported `json_schema` response formats and strict function schemas where the selected model supports them. Schema conformance never replaces Sintera domain, refusal, incomplete-output, or policy validation. |
| [OpenAI streaming responses](https://developers.openai.com/api/docs/guides/streaming-responses) | public documentation read 2027-01-02 | same | Treat text and tool deltas as provisional until `response.completed`; handle `response.failed`, `response.incomplete`, `error`, and interrupted EOF separately. Never execute a provisional tool call. |
| [OpenAI quickstart](https://developers.openai.com/api/docs/quickstart) | public documentation read 2027-01-02 | credential documentation | Use `POST /v1/responses` with `Authorization: Bearer` resolved only inside the provider adapter. No credential value appears in configuration artifacts or child environments. |
| [OpenAI SDK library inventory](https://developers.openai.com/api/docs/libraries) | public documentation read 2027-01-02 | supply-chain boundary | Rust is not listed among official SDKs; only a community Rust library is listed. Avoid an unreviewed community provider SDK and use documented HTTPS at the isolated adapter boundary. |
| [reqwest 0.13.6](https://docs.rs/reqwest/0.13.6/reqwest/) and [blocking Response](https://docs.rs/reqwest/0.13.6/reqwest/blocking/struct.Response.html) | tag `v0.13.6`, source commit `a2c30e4c23248aff9177afd8a5e82ea5f5153c4c`; `rust-version = 1.85.0` | `MIT OR Apache-2.0` per its tagged Cargo.toml | Planned direct HTTP dependency for #12. Use `blocking`, `json`, and `rustls`; blocking `Response: Read` supports bounded incremental SSE parsing without adding an async runtime to the existing synchronous provider boundary. Disable redirects and ambient proxies and pin the exact dependency/transitive lock before implementation. |
| Existing serde 1.0.230, serde_json 1.0.157, time 0.3.55, sha2 0.10.9, rusqlite 0.44.0, libc 0.2.192 | exact versions already locked in the MVP | licenses recorded in `specs/001-mvp/research.md` | Reuse for contracts, timestamps, hashes, migrations, and process isolation. No second serialization, database, or process-lifetime stack. |
| [referencing 0.36.2](https://github.com/python-jsonschema/referencing) | exact Python package release, already locked transitively by jsonschema | MIT per installed package `License-Expression` | Declare directly for issue #29's local OpenAPI example resolver. Build an in-repository resource registry only; never retrieve remote references during validation. |
| OpenTelemetry protocol and Rust crate selection | deferred to #15 design lock before code | not introduced by #29 | The observability contract and local/no-export semantics are fixed now. Exact exporter dependency/version is a #15 pre-implementation research gate; basic metadata cannot depend on exporter availability. |

No external source code is copied in this task. The only newly selected package is the planned reqwest
dependency above; `Cargo.toml` and `Cargo.lock` remain unchanged until #12. A clean implementation must
review and lock every transitive package and license before enabling the provider adapter.

## Decisions

### D1. One isolated OpenAI Responses adapter behind a provider-neutral gateway

- **Decision**: Select OpenAI as the first production provider and `openai_responses_v1` as the only
  initial wire protocol. The exact model identifier and reviewed capability/price profile are pinned at
  admission. There is no default model alias, automatic model/provider fallback, arbitrary base URL, or
  OpenAI-compatible shim claiming compatibility without a separate reviewed profile.
- **Rationale**: The existing roadmap names an OpenAI-compatible direction, while issue #12 requires a
  concrete production provider. Responses provides the required streaming, structured output, and native
  function calling through one endpoint. A separate `openai-provider` crate isolates HTTP, credentials,
  SSE, and wire types from the model gateway and coordinator.
- **Alternatives considered**: A generic configurable OpenAI-compatible endpoint was rejected because it
  makes capability, disclosure, and network review ambiguous. A community Rust SDK was rejected for the
  first boundary because OpenAI does not verify its correctness/security. Multiple providers and local
  model hosting are explicit non-goals.
- **Consequence**: Switching providers later requires a new adapter/profile and contract compatibility
  evidence, not coordinator changes. Missing credentials or a failed real provider never invokes the
  deterministic fixture. Required CI uses explicit test doubles and performs no network/spend.

### D2. Normalize model streams and validate before action

- **Decision**: Introduce `model-request.v1`, `model-event.v1`, and `model-result.v1`. Canonical requests
  carry role, identities, round, authorized content, tool definitions, structured schema, policy and
  disclosure hashes. Events are transient ordered input; results contain only completed text/structured
  output/tool calls and usage metadata. ADR-007 adds optional canonical continuation identities so a
  continued OpenAI round contains native function calls and matching outputs rather than untyped text.
  Persist normalized/redacted trajectories, not raw wire responses, headers, credentials, or hidden
  provider reasoning.
- **Rationale**: Provider streaming must not become an execution side channel. The harness needs one
  deterministic state machine across providers and test doubles.
- **Alternatives considered**: Executing completed argument deltas before the final tool-use result was
  rejected; persisting provider-native payloads as canonical history was rejected because compatibility
  and redaction would depend on a vendor schema.
- **Consequence**: Unknown majors, duplicate/reordered terminal events, malformed JSON, excess bytes,
  invalid stops, refusals, and incomplete streams fail before tool dispatch. Retry after ambiguous
  transmission is disabled by default; only a provably pre-transmission failure can use the bounded
  automatic retry policy. Other retries require a new explicit decision and remaining budget.

### D3. Put disclosure and credentials at the model boundary

- **Decision**: `disclosure-grant.v1` binds destination origin, brief permission, allowed repository
  path/data categories, expiry, and operator identity. `provider-profile.v1` and `run-configuration.v1`
  contain secret references, never values. The adapter resolves `env:OPENAI_API_KEY` or a future approved
  local secret resolver only at call time. Tools/evaluators receive cleared/minimal environments.
- **Rationale**: A real provider necessarily receives authorized code context, but that must not become
  ambient repository disclosure or credential availability.
- **Alternatives considered**: Always sending the whole repository and relying on output redaction were
  rejected. Redaction remains defense in depth, not authorization.
- **Consequence**: Local-only denies real provider admission. Provider egress uses an exact configured
  origin, no model-selected URL/proxy/redirect, and tool/evaluator network denial. Public dogfood evidence
  has a separate publication decision even when provider disclosure was allowed.

### D4. One native Tool Gateway with canonical policy and one-shot approval

- **Decision**: Add `tools` and canonical `execution-policy.v1`, `tool-schema.v1`, `tool-call.v1`,
  `tool-result.v1`, and `approval-grant.v1`. List/read/search/write/patch/Git inspection/diff and explicit
  command tools share the same policy decision, audit, timeout, output, credential, and network boundary.
  Approvals bind a canonical request hash, run/session/generation/candidate/policy, expiry, and nonce.
- **Rationale**: Native tools are sufficient for the real coding loop and avoid an MCP trust/discovery
  dependency. A single canonical hash prevents approval/replay ambiguity.
- **Alternatives considered**: A model-selected shell with an allowlisted command string was rejected;
  executables and argument constraints are structured and no implicit shell is used. Per-adapter policy
  was rejected because it creates bypass paths.
- **Consequence**: Every call, including approved calls, is checked at dispatch and again at the
  execution boundary to close check/use substitution. MCP #36 can later adapt into the same call/result
  contract without receiving ambient authority.

### D5. Trusted evaluator packs and candidate-pinned real checks

- **Decision**: Add `evaluator-pack.v2` rather than overloading the MVP fixture pack. Packs live outside
  candidate control, pin implementation/source and command identity, declare fixed executable/argument/
  environment/resource policy, and deny network in the initial path. `evaluator-result.v1` binds pack,
  command, candidate, redacted diagnostics, and output hash. Rust and Node fixtures exercise real checks.
- **Rationale**: Candidate-controlled test/build configuration can execute code but must not choose the
  evaluator's authority. Verification needs richer diagnostics than the fixed MVP Git checks.
- **Alternatives considered**: Reading arbitrary commands from a candidate repository or model output was
  rejected. Reusing `evaluator-pack.v1` was rejected because its single command shape cannot represent
  trusted multi-check project policy and explicit source identities.
- **Consequence**: Candidate changes to package scripts or build files run only with the pack's fixed
  authority. Failed/denied/timeout checks cannot produce `Run.completed`; diagnostics remain bounded and
  useful for eligible repair.

### D6. Immutable candidate lineage and bounded repair use new records

- **Decision**: `candidate-lineage.v1` and `repair-decision.v1` record base, parent, sequence, candidate
  state, supersession, feedback, budget, and evidence identity. Every repair creates a new full revision;
  all checks and review rerun. Migration 3 adds append-only candidate/repair projections and delivery
  decision storage while preserving run/event history. Existing `run.v1` remains the current-run summary.
- **Rationale**: One mutable `candidate_revision` cannot represent repair history, and a mutable evidence
  bundle cannot preserve superseded candidates.
- **Alternatives considered**: Appending attempt numbers to review records while reusing one candidate was
  rejected; overwriting only the latest evidence was rejected; encoding delivery into candidate state was
  also rejected.
- **Consequence**: Late/repeated results cannot mutate retired/terminal state. Superseded candidates and
  their evidence remain inspectable. Only the current, non-superseded, fully verified candidate permits
  the existing coordinator-owned `Run.completed` transition.

### D7. Delivery is a separate operator decision

- **Decision**: `delivery-decision.v1` records accept/reject attempts and successful decisions, evidence
  hash, destination preconditions, request idempotency, and materialized branch/patch identity. It never
  adds a run state. Acceptance requires completed verification, unchanged base/expected destination, and
  current evidence; it emits only a local branch or patch.
- **Rationale**: Verification and human intent are different gates. A rejected candidate can belong to a
  completed (verified) run without contradiction.
- **Alternatives considered**: `Run.accepted`, automatic merge, and mutation of the terminal evidence
  bundle were rejected. They would break MVP semantics and immutable evidence.
- **Consequence**: Failed accept attempts are auditable but do not consume the one allowed final delivery
  decision. Successful decisions are idempotent and conflicting decisions fail. Cleanup removes only
  explicitly disposable worktree state; push/merge/hosted PR remain outside the feature.

### D8. Event-anchored checkpoints, trajectory v2, evidence v2, and passive telemetry

- **Decision**: Add `checkpoint.v1` and migration 4 in #14. Persist intent before side effects, completion
  after outcome reconciliation, original remaining budgets, and generation/idempotency identity in the
  same transaction family as run events. `trajectory.v2` supports pre-candidate rounds and model/tool
  references; `evidence-bundle.v2` supports failed/cancelled partial runs and candidate history.
  `observability-record.v1` is derived/redacted local data, never authoritative state.
- **Rationale**: Existing trajectory/evidence v1 assume a candidate and one terminal verification path;
  real iterative execution needs explicit uncertain outcomes and multiple candidates.
- **Alternatives considered**: Blind retry after restart was rejected for mutating tools and ambiguous
  billed calls. Making telemetry a run gate was rejected. Changing v1 schemas in place was rejected.
- **Consequence**: Read-only idempotent calls may retry within original budgets; uncertain mutations fail
  or remain unresolved unless their exact effect is proven. Corrupt checkpoints fail closed. Telemetry
  export disabled/failure cannot change quality or policy decisions.

### D9. Offline adversarial acceptance precedes separately authorized live dogfooding

- **Decision**: Freeze the threat matrix in `threat-model.md` and benchmark semantics in
  `evaluation-plan.md`, `benchmark-manifest.v1`, and `benchmark-result.v1`. Required CI is deterministic,
  offline, and credential-free. Live manifests pin repositories/revisions/cases/provider/model/prompts/
  packs/policy/disclosure/price and per-run/aggregate budgets. Unpriced profiles cannot enforce or claim
  a monetary cap.
- **Rationale**: Security and practical usefulness must be evaluated before broad claims, without making
  ordinary development depend on credentials or uncontrolled spend.
- **Alternatives considered**: Live tests in required CI and post-hoc benchmark case selection were
  rejected. Counting skipped cases as failures or successes was rejected in favor of explicit `unrun`.
- **Consequence**: #34 blocks #35 until the full attack matrix passes. Results distinguish verification
  and human acceptance, account for every case, publish limitations and costs, and require at least one
  independent maintainer-accepted candidate without manual editing.

## Data boundary changes

| Boundary | MVP | Real local execution |
|---|---|---|
| Model input | deterministic role request | authorized real brief/repository context with disclosure hash; no credentials |
| Model output | declarative fixture writes/review | untrusted streamed text, structured output, and native calls normalized before action |
| Tools | bounded internal fixture operations | native registry with prior policy, optional one-shot approval, canonical audit |
| Evaluation | one built-in fixture pack | trusted content/source-pinned real Rust/Node packs outside candidate control |
| Candidate | one immutable current candidate | immutable parent-linked initial/repair candidates with independent evidence |
| Terminal run | verified `completed` or failure | unchanged verification semantics; delivery is a separate durable record |
| Recovery | task/session/lease recovery | versioned model/tool/candidate/repair/delivery checkpoints and uncertain outcomes |
| Evidence | one terminal bundle | v2 candidate-history and partial evidence; delivery appends separate evidence |
| Telemetry | basic provider/tool metadata | redacted local logs/traces/metrics with optional explicit export; no authority |
| Live evaluation | none | separately authorized frozen manifests and aggregate/per-run budget ledgers |

## Expected failure modes and measurements

- Capability/version/schema/refusal/incomplete-stream failures: count pre-side-effect rejection and valid
  fixture acceptance in the compatibility matrix (SC-002).
- Disclosure/network/credential failures: scan canaries and denied attempts across process environments,
  artifacts, logs, traces, and public benchmark output (SC-004/SC-009).
- Path/process/approval failures: measure outside effects, surviving descendants, and replay/mutation
  denial (SC-003/SC-005).
- Candidate/repair failures: replay lineage and prove no stale evidence reuse or terminal mutation
  (SC-006/SC-007).
- Delivery races: compare base/destination/evidence hashes before/after failed and successful decisions
  (SC-008).
- Practical usefulness: report per-case raw counts, verified and accepted denominators, repairs, time,
  tokens, priced or unknown cost, limitations, and policy violations for both repositories (SC-010/11).
- Diagnosability: reconstruct every external call and projection with telemetry enabled, disabled, and
  failing (SC-012).

All runtime measurements remain pending their owning implementation issues. No live provider call,
benchmark, or production runtime result is claimed by this research.
