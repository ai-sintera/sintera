# Evidence: Real Local Execution

**Scope**: Issue #29 specification/architecture/threat-model artifacts and future real-execution evidence
**Status**: Issue #29 design and issue #12 offline implementation, compatibility, budget, and scoped
security evidence passed. Separately authorized G1 execution is tracked as T604 in issue #38 under ADR-008;
it is UNRUN and no live-provider success is claimed. All downstream runtime, security-assembled, and dogfood
checks remain pending. Required remote PR CI is a separate delivery gate.

This file records only executed checks and actual outcomes. A pending section is a planned evidence anchor,
not a pass. Completed MVP evidence remains exclusively in `specs/001-mvp/evidence.md` and is not rewritten.

## Specification and architecture issue #29

### Local SDD validation

- **Command**: `./scripts/validate-sdd`
- **Result**: Passed. Validated 42 contracts across two features: 16 in `001-mvp` and 26 in
  `002-real-local-execution` (24 JSON Schemas plus OpenAPI/CLI). Required artifacts, valid/invalid
  examples, local references, architecture imports/cycles, CLI identities/commands, HTTP examples, and
  FR-001–FR-032 / SC-001–SC-012 task traceability passed without changing any source file.

### Python validator regressions

- **Test-first command**: `uv run --frozen --group sdd python -I -m unittest discover -s tests -v` after
  adding the initial 002 negative tests and before generic two-feature validation.
- **Expected failure**: 13 failures named 002 artifacts/cases that the old MVP-only validator ignored.
  This established live negative coverage; it is not reported as a passing run.
- **Final command**: The same complete unittest discovery after implementation and remediation.
- **Final result**: Passed 53/53 tests in 16.457 seconds. Coverage includes the existing MVP regressions
  plus required 002 documents/contracts/ADRs, malformed schema, valid/invalid examples, OpenAPI local-ref
  examples, CLI v2 identity/commands, architecture drift/import cycle, and unknown task requirements.
- **Intermediate defect**: The first generic implementation used `@dataclass`, which failed under the
  existing Python 3.12 `importlib` test loader. Replacing it with a plain layout class fixed the import;
  the complete suite was rerun rather than counting the intermediate error as success.

### Rust and repository regression gates

- **Commands**: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features --locked
  -- -D warnings`; `cargo check --workspace --locked`; `cargo test --workspace --all-features --locked`;
  locked CLI and SkillOpt fixture builds.
- **Result**: All passed on the pinned Rust toolchain. Clippy reported no issues and the workspace passed
  130/130 tests across 42 suites. The first invocation did not execute because Cargo was absent from
  `PATH`; prepending `/var/lib/bb/.cargo/bin` ran the complete gate successfully.
- **Runtime oracles**: `validate_local_execution.py` passed the T020 run/three trajectories/hashes/
  redaction; `validate_verification.py` passed the T030 evidence/event-chain/candidate/terminal replay;
  `validate_skillopt.py` passed all eight optimizer modes and nine immutable decisions.
- **Other checks**: `uv lock --check`, Python `py_compile`, `bash -n scripts/validate-sdd`, all three Spec
  Kit template resolutions, and Docker actionlint 1.7.12 for both unchanged workflows passed. Spec Kit
  integration status was `OK` with zero modified, missing, or invalid managed files.
- **Direct dependency**: referencing 0.36.2 (MIT) was declared explicitly for local-only OpenAPI example
  resolution; `uv.lock` was regenerated and frozen tests/validation passed. No remote JSON reference is
  retrieved by the validator.

### Scope and MVP preservation review

- **Inspection**: Staged-path review plus `git diff --cached --exit-code origin/main -- specs/001-mvp
  crates migrations verification-packs benchmarks`.
- **Result**: Passed. No production crate, migration, verification pack, benchmark runtime, or completed
  MVP artifact changed. The diff is limited to the new 002 artifact set, target architecture/roadmap,
  versioned CLI meta-schema, SDD validator/tests, and the explicit resolver dependency lock.
- **Whitespace**: `git diff --cached --check` passed on the staged artifact set; it is rerun after final
  evidence/task status edits.

### Defects found and corrected during issue #29

1. Independent schema execution initially found CLI meta-schema v1-only constraints and no versioned raw
   patch output. The meta-schema now supports explicit CLI major versions, `candidate-diff.v1` was added,
   and both v1/v2 manifests validate with feature-specific expected identities.
2. Three numeric-looking YAML hashes parsed as integers. They were quoted and the valid HTTP configuration
   now validates against `run-configuration.v1` through the local reference registry.
3. Cross-artifact analysis found reject-destination, scoped/final security-gate, benchmark pack/seed, and
   constrained-field citation gaps. Delivery now has valid accept/reject and invalid materialized-reject
   examples; FR-029/SC-009 distinguish #34 from post-#14/#15 acceptance; manifests bind per-repository
   packs and nullable case seeds; implementing tasks cite the canonical field index explicitly.
4. Test-first produced 13 expected negative failures. A later dataclass/import regression was corrected
   and the final expanded suite passed 53/53; no failed intermediate result is hidden.
5. An artifact write encountered `ENOSPC`. Only the previously documented temporary
   `.t900-final.o2zEDp` export was inspected and removed, recovering 4.3 GiB; no source or user change was
   deleted. All artifact and verification commands completed afterward.

### Issue #29 verifier decision

- **Verdict**: **PASS locally** for the complete specification/architecture/threat-model artifact set,
  contract/example validation, traceability, and no-production-runtime boundary. This is the implementing
  session's verifier result, not an independent final real-execution verdict.
- **Delivery boundary**: Required PR checks must pass on the exact published head and are reported at the
  pull request. No local result is presented as remote CI success.
- **Scoped Converge**: Ran after T001–T009 implementation against spec/plan/tasks and all eight constitution
  principles. Zero missing, partial, contradicting, or unrequested findings remained; no convergence task
  was appended and downstream T101+ stayed explicitly future scope.

## Provider gateway (issue #12; offline implementation pass, live acceptance in #38)

### Test-first and implementation evidence

- New gateway tests were run before implementation and failed on the absent provider-neutral API. After
  initial implementation, fixture defects were corrected and capability, admission, identity/hash,
  disclosure, stream, structured-output, tool-stop, retry, timeout, token/time/cost budget, and
  priced/unknown-usage tests passed. OpenAI wire tests likewise failed before the adapter existed. Public
  API composition tests failed on missing composition functions, and the CLI no-fallback test failed with
  exit 2 before explicit provider parsing was implemented.
- Convergence found and test-first remediated two defects: direct adapter calls originally lacked their
  own disclosure/policy check (T602), and attempt audit used a local sequence rather than the caller's
  attempt (T603). The direct denied-brief regression proves zero transport calls; the retry audit regression
  proves caller attempt 7 records attempts 7 and 8.
- ADR-007 closes a native continuation gap found during analysis. Optional assistant `tool_calls`, tool
  `tool_call_id`, and the untrusted `model_output` source label preserve native function-call/output
  identity. Omitted optional fields preserve prior canonical bytes; mismatched, duplicate, unanswered, or
  schema-invalid continuation is rejected. The additive schema examples and complete SDD validation pass.

### Executed commands and results

- `cargo fmt --all --check` — passed.
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` — passed with no warnings.
- Final `cargo test --workspace --all-features --locked` after ADR-007 — 159 passed, 1 ignored across
  48 suites. The ignored test is the deliberately unrun G1 live smoke; every executed test passed.
- Focused offline tests cover every required capability rejection before invocation, exact profile/run/
  policy/grant/request hashes, unknown majors/fields, strict structured output, native function arguments,
  malformed/reordered/duplicate/incomplete/flooded streams, no events released before terminal validation,
  pre-transmission-only bounded retry, no ambiguous retry, and per-attempt provider/model/usage/latency.
- `./scripts/validate-sdd` — passed 42 contracts across two features after ADR-007, including both omitted
  and continued native-call examples, architecture imports, and FR/SC traceability.
- `uv run --frozen --group sdd python -I -m unittest discover -s tests -v` — passed 53/53.
- Existing locked CLI/SkillOpt builds and `validate_local_execution.py`, `validate_verification.py`, and
  `validate_skillopt.py` passed, preserving deterministic fixture behavior, candidate-pinned evidence,
  event replay, and all eight optimizer modes.

### Dependency and supply-chain review

- Direct dependency is exactly reqwest 0.13.6 with `blocking`, `json`, and `rustls`, default features off.
  `git ls-remote` verified tag `v0.13.6` at `a2c30e4c23248aff9177afd8a5e82ea5f5153c4c`; crate metadata
  reports Rust 1.85 and MIT OR Apache-2.0, compatible with Rust 1.101.0. Cargo.lock records registry checksum
  `0e0653e9e1f72c9407e6ce9b60f1b71b1a8a1d73ad6ba82a8060205ac785ebe6`.
- `cargo fetch --locked` succeeded. A local manifest inventory reviewed all 137 added registry packages and
  found no missing license declaration. Reported licenses are permissive/project-compatible MIT, Apache-2.0,
  ISC, BSD-3-Clause, Unicode-3.0, Zlib, CC0-1.0/MIT-0, CDLA-Permissive-2.0, and documented combinations;
  the aws-lc and ring combined license expressions were included rather than ignored. No provider SDK was
  introduced. Exact versions remain in `Cargo.lock`.

### Disclosure, credential, and network boundaries

- Public API and direct adapter calls both require exact profile/grant/policy hashes. Brief, repository
  path/category, expiry, and tool/reviewer source denials occur before credential resolution or transport.
  The only endpoint is `https://api.openai.com/v1/responses`; reqwest redirects and ambient proxies are
  disabled, HTTPS is required, and no request model/body field selects a URL, proxy, credential, or redirect.
- `OPENAI_API_KEY` is resolved only inside `OpenAIProvider` at call time. Authorization values are redacted
  from `Debug`; raw HTTP errors/bodies are not copied into model errors. A credential in outbound content
  blocks transmission. Reflected credentials, including a canary split across text deltas, block terminal
  completion; provisional events remain inside the adapter/gateway and cannot reach observers on failure.
- No raw headers, SSE wire payloads, hidden reasoning, or credentials are added to trajectories/evidence.
  Existing tool/evaluator/process boundaries remain unchanged and were inspected: `BoundedCommand` uses
  `env_clear` with explicit environments, evaluator Git uses the same primitive, and worktree Git also uses
  `env_clear`. Execution-policy network flags remain `allow_tools=false` and `allow_evaluators=false`.
  These are scoped #12 results, not the later assembled ATK-003/004/013/014/018 verdict.
- CLI `--provider openai` without complete configuration returns `provider_not_configured`, creates no
  `.sintera` state, and never invokes the deterministic fixture. A valid real composition stops explicitly
  at the issue-#30 boundary without a provider call; no iterative run is claimed by #12.

### G1 live provider smoke — UNRUN / issue #38

- The `opt_in_real_openai_smoke_through_public_composition` integration test exists in
  `crates/api/tests/real_provider.rs`, is `#[ignore]`, and calls the same public document loader/composition
  and gateway as the operator path. It requires exact unexpired authorization bound to the configuration
  hash and a priced budget of at most one call, 4,096 input tokens, 64 output tokens, 60 seconds, and the
  separately authorized cost ceiling. It asserts exact provider/model, token usage, latency, priced cost,
  and a valid content-hashed `model-result.v1`.
- Presence-only inspection found `SINTERA_OPENAI_SMOKE_CONFIG`,
  `SINTERA_OPENAI_SMOKE_AUTHORIZATION`, and `OPENAI_API_KEY` all absent. No value was requested or printed.
  The test was not run, no real provider request or spend occurred, and G1/SC-001/SC-011 live evidence
  remains pending T604 in issue #38 under ADR-008. Offline/ignored status is not reported as a live pass;
  the scope split permits implementation delivery but not a real-provider acceptance claim.

## Disclosure, credential, and network boundaries (issue #12)

Executed scoped results are recorded above; later iterative/evaluator/adversarial and observability evidence
remains pending #30/#31/#34/#15.

## Native tools (pending #13)

Pending FR-009–FR-013 registry/policy/path/process/approval results and SC-002–SC-005 scoped results.

## Iterative loop and limits (pending #30)

Pending FR-014–FR-016 multi-round real diff, no-fallback, untrusted-context, candidate review, stop limits,
trajectory v2, and SC-001/004/007 scoped results.

## Real evaluator packs and evidence (pending #31)

Pending FR-017–FR-020 trusted Rust/Node checks, evaluator isolation, candidate/evaluator pinning,
redaction, failed-gate, and SC-004/006 scoped results.

## Candidate lineage and bounded repair (pending #32)

Pending FR-021–FR-023 lineage, migration 3, supersession, fresh verification, exhaustion, late-result,
and SC-006/007 results.

## Candidate inspection and delivery (pending #33)

Pending FR-024–FR-027 inspection, delivery decisions, branch/patch atomicity, base/destination races,
retention, no-push/merge/PR, and SC-008 results.

## Adversarial acceptance (pending #34)

Pending FR-029 and ATK-001–ATK-022 applicable critical-path matrix, stable audit reasons, canary scans,
and SC-003/004/005/009 results. The scoped verdict will not claim pending #14/#15 behavior.

## Dogfooding and live evaluation budgets (pending #35)

Pending FR-031–FR-032 frozen manifests, authorization, both-repository cases, reproducible scores,
independent accepted candidate, cost/latency/failure/limitation report, public artifact review, and
SC-010/011 results. No live evaluation has been authorized or run by #29.

## Durable checkpoints (pending #14)

Pending FR-028 migration 4, model/tool/candidate/repair/delivery checkpoints, uncertain outcomes,
corruption, replay, late results, remaining budgets, and SC-007/012 scoped results.

## Observability (pending #15)

Pending FR-030 logs/traces/metrics, correlation, redaction, export/retention, telemetry failure, complete
replay, and SC-012 results.

## Final independent review (pending all implementation issues)

Pending every FR/SC, final complete security matrix after #14/#15, clean-export gates, known limitations,
and independent verdict with exact source/artifact hashes.

## Known limitations

- Issue #12 implements the provider-neutral gateway and one production OpenAI adapter, but not the iterative
  agent loop, native Tool Gateway, real evaluators, repair, delivery, checkpoints, observability, or dogfood.
  Those remain with their downstream issues and are not claimed by the scoped offline evidence.
- Public provider documentation and exact reqwest tag/transitive lock/licenses were reviewed without a live
  API request. The G1 live smoke remains UNRUN and is owned by issue #38/T604 under ADR-008; exact
  OpenTelemetry dependencies remain a #15 research gate.
- The initial strict provider profile supports a bounded JSON Schema subset and fails unsupported keywords
  before execution. Broader schema compatibility requires another reviewed profile/contract decision, not
  silent acceptance of unvalidated output.
- Future dogfood base revisions and monetary limits are intentionally not guessed; they must be pinned in
  authorized benchmark manifests before #35 execution.
