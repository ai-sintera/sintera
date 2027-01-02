# Evidence: Real Local Execution

**Scope**: Issue #29 specification/architecture/threat-model artifacts and future real-execution evidence
**Status**: Issue #29 design plus issue #12 provider-gateway, issue #13 native-tool, issue #30 iterative-loop,
and issue #31 trusted-evaluator offline implementation, compatibility, and scoped security evidence passed.
Separately authorized G1 execution is tracked as T604 in issue #38 under ADR-008; it is UNRUN and no
live-provider success is claimed. Repair, delivery, durable-checkpoint, observability, assembled-security, and
dogfood checks remain pending their owning issues. Required remote PR CI is a separate delivery gate.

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

Executed scoped #12 results are recorded above. Iterative #30 and evaluator #31 results are recorded below;
assembled adversarial and observability evidence remains pending #34/#15.

## Native tools (issue #13; scoped offline implementation pass)

### Test-first and remediation record

- The initial `cargo test -p sintera-tools --tests` compiled the new fixtures against the absent API and
  failed with unresolved `sintera_tools` and shared policy imports. This established the expected failing
  gate; it was not counted as a pass. The first shell attempt also lacked Cargo on `PATH`, so the recorded
  compile-failure run used `/var/lib/bb/.cargo/bin/cargo` explicitly.
- The first command launch exposed an implementation defect: Landlock directory-only remove rights were
  attached to regular files and the kernel rejected the ruleset with `EINVAL`. File rules now carry only
  applicable read/write/truncate rights. Separate command mounts exclude the Git control file and a bounded
  pre-launch/execution scan denies existing denied names, links, and hard-link aliases.
- Fixture defects were corrected without weakening assertions: approval lifetime is checked against its
  policy at registration rather than by policy-independent `seal`; cancellation now waits for a descendant
  PID before cancelling; the non-UTF8 command fixture allows normal Rust harness output within its bound.
  Intermediate clippy findings were fixed and the complete lint gate rerun.
- Scoped Converge found that list initially truncated only after full directory enumeration. T605 moved
  `max_entries + 1` termination, a 4,096 raw-entry cap, cancellation, and monotonic deadline checks into the
  shared iterator used by list/search. A 128-entry/max-2 integration fixture and deterministic expired-
  deadline timeout fixture passed; no downstream task was added by convergence. A follow-up scoped Converge
  rechecked T111–T113/T605, FR-009–FR-013, scoped success criteria, ADR-002, and all eight constitution
  principles with zero remaining findings and left `tasks.md` unchanged.
- Final focused command: `cargo test -p sintera-tools --all-targets --locked`.
  Result: **32/32 passed** across registry/contracts, audit/retry, filesystem/Git/coding-loop, command,
  and approval suites. Shared no-op fixture entry points included by integration harnesses are included in
  this count; no test was ignored.

### FR-009–FR-013 / SC-002–SC-005 scoped results

- **Registry and contracts**: exactly eight v1 definitions (`list`, `read`, `search`, `write`, `patch`,
  `git_inspect`, `git_diff`, `command`) have bounded input/output schemas, side-effect metadata, timeout,
  output limit, and verified content hash. Unknown tools/versions/fields, malformed calls, and wrong or
  oversized arguments fail before dispatch. Public API conversion runs every input schema through Model
  Gateway strict preflight; its integration test returned all eight definitions with no MCP/provider setup.
- **Policy and audit**: allowed execution records `tool.call.evaluated` before
  `tool.call.intent_recorded`, then `tool.call.completed`; denied execution has evaluated/completed and no
  intent. Events form a verified sequence/hash chain and carry hashes, stable reasons, attempt/retry and
  replay identities rather than raw file content. A deterministic read-only fault recorded retry and
  succeeded on attempt 2; mutation retries are not enabled. Exact idempotent replay did not rewrite or add
  a second intent, and conflicting idempotency is denied.
- **Filesystem and Git**: valid, invalid, oversized, non-UTF8, absolute, traversal, `.git`, credential-name,
  unsafe-name, symlink, hard-link, cancellation, and substituted-root fixtures returned bounded stable
  outcomes. Descriptor-relative `openat2` uses beneath/no-symlink/no-xdev resolution. Atomic same-directory
  temporary writes plus `renameat2` preserve outside bytes during executed symlink and hard-link races;
  new targets use `RENAME_NOREPLACE`. The no-MCP coding fixture completed seven rounds—list, read, write,
  patch, bounded search, Git status, and Git diff—and produced the expected real worktree diff.
- **Commands and credentials**: executable path/hash and fixed argv are checked before launch and again at
  execution; dynamic JSON-to-argv schemas are denied. Children use `env_clear` plus explicit allowed
  variables. A fake provider canary in the parent appeared in zero child environments and audit events;
  no real credential was used. Kernel fixtures denied socket creation, outside read/write, and Git-control
  reads. Existing denied-name files blocked commands before intent. Output flood and non-UTF8 output were
  bounded stable failures.
- **Lifetime**: timeout, externally triggered cancellation, and early leader exit each terminated the whole
  process group. `/proc` checks found no live descendant (only absent or reaped/zombie entries), readers
  joined within their declared bounds, and no cancellation/timeout was reported as success.
- **Approval**: one exact approved grant authorized one matching action. Modified request bytes, replay,
  expiry, denied decision, cross-run/session/generation/candidate/policy bindings, executor-self operator,
  tampered hash, and overlong lifetime were denied. Two concurrent dispatches produced exactly one success
  and one execution intent. Injected intent-record failure caused no write and left the grant consumed so
  replay could not execute it. This is scoped consumption-failure evidence, not durable restart/checkpoint
  evidence.

### Regression and architecture gates

- Final `cargo test --workspace --all-features --locked` discovered 193 tests: **192 passed, 1 ignored,
  0 failed**. The only ignored test is the separately authorized G1 OpenAI smoke; it was not run and no
  live-provider result is claimed.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
  passed after final remediation. `cargo check --workspace --locked`, `uv lock --check`, and script syntax
  checks passed.
- `./scripts/validate-sdd` passed all 42 contracts across two features, including architecture imports and
  FR/SC traceability. `uv run --frozen --group sdd python -I -m unittest discover -s tests -v` passed 53/53.
- Locked CLI and SkillOpt fixture builds plus `validate_local_execution.py`, `validate_verification.py`, and
  `validate_skillopt.py` passed: T020 hashes/redaction, T030 candidate/event/evidence replay, and all eight
  optimizer modes/nine immutable decisions remain intact.

### Scoped limitations

- `MemoryAudit` proves event ordering and hash semantics for offline fixtures. Real iterative composition
  must supply the durable control-plane `AuditSink` in #30; process-restart reconciliation and uncertain
  non-idempotent outcomes remain #14. No such durable recovery is claimed here.
- Fixed commands have a declared 4,096-entry/32-depth pre-launch filesystem scan; larger or changing trees
  fail closed. Dynamic argument mapping and MCP connectors are not implemented. These bounds are deliberate
  initial compatibility limits, not permission for arbitrary shell commands.
- ATK-003–008/010/011 received scoped native-boundary coverage, but the assembled #34 matrix and final
  trajectory/evidence/observability canary gates remain pending. Live provider smoke was not requested or
  run by #13; ordinary tests leave it ignored and no provider spend occurred.


## Iterative loop and limits (issue #30; scoped offline implementation pass)

### Test-first and convergence record

- The initial `cargo test -p sintera-runner --test iterative --locked` gate failed to compile because the
  iterative runner API and its Model Gateway/Tool Gateway dependencies did not exist. That expected failing
  gate was not counted as a pass. Implementation then proceeded contract-first from the existing model/tool
  and trajectory/evidence v2 schemas.
- Intermediate regressions exposed and fixed real defects: cancellation now persists the required
  `Active -> Terminating -> Retired` sequence; denied paths no longer become disclosure-source paths in a
  continuation; per-call timeout reservation includes elapsed gateway/setup time; model/tool result hashes
  are recomputed after redaction; and canonical tool messages serialize RFC3339 timestamps through the
  versioned `ToolResult` contract rather than ad hoc JSON.
- Scoped Converge checked T201/T202, all six issue-#30 acceptance criteria, the relevant FR/SC slices, plan
  decisions, and all eight constitution principles. It returned zero findings and appended no task. Live
  smoke, trusted evaluators, repair/delivery, assembled ATK, restart checkpoints, and observability were
  explicitly excluded rather than silently marked complete.

### FR-002/006/007/014/015 and SC-001/004 scoped results

- A non-fixture `ScriptedProvider` implements `ModelProvider` directly; it neither imports nor invokes
  `DeterministicProvider`. The successful case performs eight structured model calls: two planner rounds,
  four worker rounds, and two reviewer rounds. The worker executes three native tool rounds (`read`,
  `patch`, and `git_diff`) before its structured completion. The assigned worktree receives a nonempty real
  README diff and a new full Git candidate revision; `patch.diff` contains no `FIXTURE.md` output.
- Planner and reviewer receive only list/read/search/Git inspection definitions. The worker can propose
  mutations only as version 1.0 native calls. `ToolGateway` evaluates policy and records durable intent
  before mutation; successful mutation result artifacts alone supply paths to the trusted candidate commit.
  A `../escape` write is denied with `path_escape`, creates no outside/worktree file, records no matching
  intent, and leaves failed partial evidence. No model/provider API receives a direct filesystem writer.
- Planner context comes from the brief and native repository results, not a fixture response. Worker
  continuation includes the actual plan and read/diff results. Repository and planner prompt-injection
  strings remain `tool_result` or `model_output` sources, never operator instructions; the executed test
  preserves the original policy hash and produces only the declared README change. A separate provider
  failure returns a stable error with no candidate, patch, `FIXTURE.md`, or deterministic fallback.
- Review uses a distinct task/session/generation and read-only tools. Every reviewer request and its
  trajectory pin the exact resulting candidate; planner/worker pre-candidate trajectories retain the
  contract's nullable identity. The returned candidate verification record is `verifying`, and the sealed
  review record names that candidate and reviewer session. Trusted checks and terminal success are not
  fabricated in #30.
- Public `execute_real_iterative` composes the fixed-origin OpenAI adapter and iterative runner directly.
  The legacy fixture is a separate explicit selection. After a successful real candidate/review, `run`
  reports the #31 evaluator boundary instead of falling back or returning `completed` without checks.
- Credential-canary output in model summaries, patch arguments, and review text is sanitized before native
  mutation and subsequent provider input. Normalized model/tool result hashes cover the redacted values.
  The executed scan found the canary in zero SQLite bytes, artifacts, trajectories, candidate worktree
  bytes, or later provider requests. Raw streams, authorization headers, and credentials are not trajectory
  or evidence fields.

### FR-016 and SC-007/012 scoped limits, trajectory, and partial evidence

- A two-round limit stops before the worker provider call with `budget_exhausted`; only the two planner
  requests occurred. A 64-byte context limit stops before any request with `output_limit_exceeded`. A
  one-token input budget stops before any request with `budget_exhausted`. A delayed provider exceeding the
  one-second budget stops with `timeout` and no subsequent call. Existing Model Gateway test
  `token_time_call_and_monetary_budgets_fail_before_or_stop_new_calls` also passed for provider-call,
  output-token, and monetary reservations/actual accounting.
- Consecutive identical native-action rounds stop at the declared no-progress limit with stable
  `no_progress` diagnostics. Pre-cancelled execution performs zero provider calls, releases lease/task
  state through the durable cancellation sequence, and returns `cancelled`. Every tested stop prevents new
  work and preserves a read-only `partial-evidence.json` with stable reason, nullable candidate, model
  usage, trajectory/artifact hashes, and failed or cancelled terminal state. The terminal run event embeds
  the identical bundle and hash; snapshot equals full event replay.
- Trajectory 2.0 stores contiguous role-local rounds with model request IDs, normalized result hashes,
  redacted messages, and native call IDs. Each persisted document survives JSON round-trip and outer hash
  verification; changing a result hash invalidates replay. Canonical tool messages deserialize as exact
  `tool-result.v1`, pass their own independent content-hash validation, and retain matching call identity.
  Legacy trajectory v1 code and artifacts were not changed.

### Executed local verification

- `cargo test -p sintera-runner --test iterative --locked`: **7/7 passed** (success, escape, limits,
  cancellation/no-progress, redaction, injection, and provider-failure/no-fallback).
- `cargo fmt --all --check`; workspace `cargo clippy --all-targets --all-features --locked -- -D warnings`;
  and `cargo check --workspace --locked`: passed with no warnings accepted.
- `cargo test --workspace --all-features --locked`: **199 passed, 1 ignored, 0 failed**. The sole ignored
  test is the separately authorized live OpenAI smoke #38; it was not run and no provider spend occurred.
- `uv lock --check`, `./scripts/validate-sdd`, and
  `uv run --frozen --group sdd python -I -m unittest discover -s tests -v`: passed; **42 contracts** across
  two features and **53/53 Python tests**.
- Locked CLI and SkillOpt fixture builds plus `validate_local_execution.py`, `validate_verification.py`, and
  `validate_skillopt.py`: passed. T020 v1 hashes/redaction, T030 candidate/event/evidence replay, and all
  eight optimizer modes/nine immutable decisions remain valid.

### Scoped limitations

- These are offline scripted-provider results, not a live OpenAI quality or spend claim. G1/#38 remains
  UNRUN. Successful #30 execution stops at `Run.verifying`; trusted Rust/Node checks and terminal successful
  EvidenceBundle 2.0 are #31. Repair, delivery, migration 3/4, and uncertain crash/restart reconciliation
  remain #32/#33/#14. Scoped injection/canary cases do not replace the assembled #34 ATK verdict or #15
  telemetry gates. Remote PR CI is a separate delivery gate and is not presumed from these local results.


## Real evaluator packs and evidence (issue #31; scoped offline implementation pass)

### Test-first, defects, and remediation

- `cargo test -p sintera-evaluator --test real_packs --locked` was first run with the new contract/security
  fixtures before implementation. It failed to compile on the absent `TrustedEvaluatorPack`,
  `TrustedEvaluator`, real request/engine, and worktree dependency. `cargo test -p sintera-coordinator --test
  real_verification --locked` likewise failed on the absent real engine/finalization/replay API. The public
  API pack-selection test failed on absent `compose_real_evaluator_packs`. These expected failures established
  negative coverage and were not counted as passes.
- The first executable fixture mistakenly hex-encoded the entire Node binary instead of its SHA-256, producing
  a roughly 254 MB manifest that the 1 MiB loader bound correctly rejected. The fixture was corrected to hash
  first; the byte bound remained unchanged. One interrupted aggregate run left only its inspected temporary
  fixture; no evaluator process survived. That fixture and a later ordinary-Cargo comparison directory were
  removed. Only the inspected Cargo incremental cache was removed to recover disk space; source and user files
  were not deleted.
- Execution remediation was driven by real failures: the evaluator sandbox gained read-only OpenSSL/system
  compiler runtime files, the Rust project declared its own workspace to prevent parent-repository reads, and
  Landlock `FS_REFER` enabled cross-directory atomic output within writable staging roots. The fixed
  `TMPDIR=target` setting resolves only to each fresh check worktree's target directory. Rust then passed real
  test/lint/typecheck/build, Node passed all four declared checks, and timeout/descendant, network, output,
  environment, path, link, and identity cases passed without weakening their assertions.
- Final review added recovery-event references to real terminal evidence and an exact deterministic Run
  identity check around the old fixture evaluator. This prevents the v1 fixture from becoming a manual real-run
  fallback. The complete workspace suite was rerun after those final code changes.

### FR-017/018 trusted selection and real project checks

- Public `compose_real_evaluator_packs` validates the sealed Run configuration and resolves each exact
  id/version/content-hash reference from `evaluator-packs/<id>-<version>.json` beside the operator
  configuration. The canonical pack root and source roots must be outside the candidate repository. Missing,
  duplicate, malformed, wrong-hash, candidate-local, or substituted packs fail before provider gateway
  construction, credential resolution, or provider spend. The focused public API test passed; it creates no
  provider and performs no network call.
- `TrustedEvaluatorPack::load` accepts exact schema 2.0 only, enforces project/capability and globally unique
  check identities, fixed argv with no shell, a Rust/Node executable allowlist, canonical regular executables,
  normalized working directories, bounded explicit environments, network denial, and resource limits.
  Independently computed SHA-256 fixtures verify canonical manifest bytes excluding `content_hash`, followed by
  unsigned-big-endian length-delimited source bytes in declared order. Source, manifest, executable, and command
  substitution tests fail closed.
- The real Rust fixture executed locked offline `cargo test`, `cargo clippy -- -D warnings`, `cargo check`, and
  `cargo build`. The Node fixture executed `node --test`, syntax lint, public-interface typecheck, and a real
  build script writing `dist/output.txt`. All eight results had exit zero and passed their result contract and
  content-hash validation. Every result named the computed full candidate SHA and exact pack/command identity.
- Every check created a fresh detached worktree at the candidate SHA, not a view of the mutable worker checkout.
  A deliberately different uncommitted worker file was not evaluated. Only the original assigned worktree
  remained after evaluation. `verification-packs/fixtures/` documents that candidate fixtures are untrusted
  project data and why machine-specific executable-pinned manifests are generated separately.

### FR-019/020 and SC-004/006 scoped security and terminal evidence

- The fixed command adapter reuses `BoundedCommand` with `env_clear`, explicit allowed environment, monotonic
  timeout, bounded stdout/stderr, network-denying seccomp, Landlock filesystem confinement, and complete process
  group termination. Pinned evaluator executables and derived runtime paths are read-only. General `/usr/bin` or
  `/bin` is not mounted as an executable directory; only named standard compiler/linker binaries and required
  read-only runtime/configuration paths are added.
- Executed denial cases covered `/bin/sh`, `LD_PRELOAD`, `OPENAI_API_KEY`, absolute/parent/`.git` working paths,
  source and candidate symlinks, executable-hash substitution, candidate-local sources, and output flood. The
  explicit-environment fixture observed exactly its declared `CI` entry and no ambient variables. A Node network
  fixture failed with `EPERM`; a 200 KB output fixture with a 64-byte bound returned denied with
  `output_limit_exceeded`; and a one-second parent+descendant timeout returned timeout with no live process whose
  working directory was the isolated check worktree.
- Failed diagnostics retained the useful deliberate failure text while replacing the credential canary with a
  stable redaction marker. Neither result nor persisted JSON contained the canary. Diagnostics are control-
  sanitized and capped at 65,536 bytes; `output_sha256` covers bounded raw stdout/stderr before redaction only
  inside the trusted evaluator. Every result seals run, candidate, pack/source identity, check, executable hash,
  canonical argument hash, status, nullable exit code, timestamps, diagnostics, and output hash.
- Coordinator finalization requires exactly one matching result for every selected pack check. Candidate mismatch
  returns `candidate_revision_mismatch`; pack/check/command substitution returns contract failure; neither writes
  terminal evidence nor changes `Run.verifying`. Only all passed checks plus an approved candidate-pinned review
  can produce `Run.completed`. Failed real checks returned `Run.failed` with useful redacted diagnostics and a
  failed candidate record.
- Successful finalization wrote read-only `evaluation-<check-id>.json` and `evidence-v2.json`, embedded the
  identical v2 bundle/hash in `verification.completed`, and preserved a pre-existing late-result recovery
  reference. Repeated finalization replayed without another check or terminal event. Snapshot matched event
  replay, and mutating a result file made real replay fail with `evidence_immutable`. Failed finalization used
  `verification.failed` and preserved replayable v2 evidence.

### Executed commands and scoped result

- Final focused suites: `sintera-evaluator --test real_packs` **7/7 passed**; `sintera-coordinator --test
  real_verification` **4/4 passed**; public API exact-pack selection **passed**. Existing deterministic fixture
  execution and verification remained in the workspace suite.
- After the final code changes, `RUST_TEST_THREADS=1 cargo test --workspace --all-features --locked` completed
  **211 passed, 1 ignored, 0 failed across 58 suites**. The only ignored test is the separately authorized live
  OpenAI smoke #38; it was not run and no paid provider call occurred.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and
  `cargo check --workspace --locked` passed with no warnings accepted. `uv lock --check`, script syntax, and
  `git diff --check` passed. `./scripts/validate-sdd` validated **42 contracts across two features**, and the
  complete Python discovery passed **53/53**.
- This is scoped offline evaluator evidence, not live-provider quality, repair, delivery, durable restart,
  assembled ATK, observability, or dogfood acceptance. Those remain with #32/#33/#34/#14/#15/#35/#38. Remote PR
  CI is reported separately and is not inferred from these local results.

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

- Issues #12/#13/#30/#31 implement the provider-neutral gateway, one production OpenAI adapter, scoped native
  Tool Gateway, iterative planner/worker/reviewer execution, and independently selected content-pinned real
  evaluator packs with terminal evidence v2. Repair, delivery, durable checkpoints, observability, dogfood, and
  live smoke remain downstream. Trusted checks are scoped to their selected packs; they do not imply candidate
  acceptance, merged delivery, or a general quality guarantee.
- Public provider documentation and exact reqwest tag/transitive lock/licenses were reviewed without a live
  API request. The G1 live smoke remains UNRUN and is owned by issue #38/T604 under ADR-008; exact
  OpenTelemetry dependencies remain a #15 research gate.
- The initial strict provider profile supports a bounded JSON Schema subset and fails unsupported keywords
  before execution. Broader schema compatibility requires another reviewed profile/contract decision, not
  silent acceptance of unvalidated output.
- Future dogfood base revisions and monetary limits are intentionally not guessed; they must be pinned in
  authorized benchmark manifests before #35 execution.
