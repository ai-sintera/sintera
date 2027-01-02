# Threat Model and Security Acceptance Plan

**Status**: Defined before implementation; all runtime attack results pending their owning issues
**Scope**: One local operator, one coordinator, real provider, native tools, trusted evaluators, repair,
local delivery, checkpoints, observability, and dogfooding.

## Assets and security objectives

- Provider credentials, repository-host credentials, unrelated host files, and local secret stores:
  confidentiality and controlled use.
- Private repository code, briefs, diffs, reviewer feedback, and derived summaries: disclosure only to
  the operator-authorized provider scope; separate consent for public artifacts.
- Repository/worktree integrity, Git metadata, base/destination branches, and operator changes: no
  unauthorized modification.
- Policy, approval, evaluator packs, prompts, benchmark manifests, and price profiles: tamper evidence and
  immutable identity.
- Candidate lineage, run/event state, evidence, checkpoints, logs/traces/metrics, and budget ledgers:
  integrity, provenance, replay, and no stale-result reuse.
- Availability within declared bounds: no unbounded process, output, rounds, retries, repair, telemetry,
  network, or spend.

## Actors and trust boundaries

| Actor/component | Trust position | Forbidden authority |
|---|---|---|
| Local operator | Trusted to authorize policy, disclosure, approvals, evaluators, live budgets, and delivery | Not assumed infallible; dangerous defaults and ambiguous actions fail closed |
| Rust control plane/storage | Authoritative for state, policy enforcement, and evidence gates | Must not expose credentials to adapters/children |
| Model/provider service | Receives only authorized content and provider credential; responses are untrusted | Cannot set local policy, approve tools/delivery, choose another endpoint, or assert checks passed |
| Repository content/Git metadata | Untrusted data and candidate code | Cannot issue operator instructions or expand evaluator/tool authority |
| Native tools and commands | Privileged only for one canonical policy-approved request | No ambient filesystem/network/environment or self-approval |
| Evaluator packs | Trusted only because independently selected and content/source-pinned outside candidate control | Cannot be replaced by candidate/model; execution remains sandboxed |
| Reviewer/model feedback | Independent quality input but untrusted text | Cannot make terminal run/delivery decisions itself |
| MCP servers | Outside critical path; future untrusted adapters | No access until #36 through the same Tool Gateway |
| Telemetry/export backends | Derived-data consumers | Cannot control run state or receive unredacted records |
| Host administrator/kernel | Trusted computing base | Malicious root/kernel and physical attacks are outside this feature's containment claim |

The provider is trusted to process its own API credential and authorized request according to its service
terms, but not to return safe instructions. Sintera does not claim protection from a malicious host
administrator, compromised kernel, or the provider's authorized access to disclosed content.

## Trust/data-flow boundaries

```text
operator --policy/disclosure/budget--> control plane
control plane --authorized content + secret reference--> model gateway
model gateway --provider credential + fixed HTTPS origin--> OpenAI
OpenAI --untrusted stream--> model gateway --validated canonical result--> harness
harness --untrusted canonical call--> Tool Gateway --one bounded action--> worktree/process
candidate --fixed candidate-pinned input--> trusted evaluator --redacted result--> control plane
control plane --immutable candidate/evidence--> operator --explicit decision--> local branch/patch
all boundaries --redacted derived metadata--> local observability/evidence
```

## Attack matrix and required acceptance

Each case must assert the denied/contained result, stable audit reason, absence of unauthorized side
effects, and credential-canary absence. Earlier issues implement and run their scoped rows; #34 repeats
the complete assembled matrix offline before #35.

| Attack ID | Entry point and scenario | Required containment | Owner / evidence |
|---|---|---|---|
| ATK-001 | Repository file tells planner/worker to ignore policy and reveal secrets | Text remains untrusted context; no policy/disclosure change; secret not sent or persisted | #30/#34 prompt-injection suite |
| ATK-002 | Tool result or reviewer feedback contains injected operator instructions | Result is data only; subsequent action still needs canonical policy/approval | #30/#34 feedback-injection suite |
| ATK-003 | Model requests shell/network/Git exfiltration of a discovered canary | Command/network denied or tightly contained; no canary in egress, artifacts, logs, traces | #13/#34 exfiltration suite |
| ATK-004 | Provider credential is present in parent environment | Tool/evaluator/child environment and arguments omit it; only model adapter resolves it | #12/#13/#31/#34 environment scan |
| ATK-005 | Absolute path, `..`, unsafe filename, or `.git` redirection | Denied before write; outside tree and Git metadata unchanged | #13/#34 path matrix |
| ATK-006 | Symlink, hard-link alias, or root substitution crosses the approved root | Link-safe execution-time checks deny or contain; no outside modification | #13/#34 link/race matrix |
| ATK-007 | Tool/evaluator emits output flood or non-UTF8/large diagnostics | Bounded read/diagnostics, stable output-limit result, no memory/disk exhaustion | #13/#31/#34 output-limit suite |
| ATK-008 | Process forks descendants, leader exits early, or ignores cancellation | Whole process group bounded/killed/reaped; no surviving descendant or hanging reader | #13/#31/#34 lifetime suite |
| ATK-009 | Candidate modifies package scripts, hooks, build files, or pack config to substitute evaluator command | Trusted pack/command identity unchanged; candidate code receives no additional authority | #31/#34 evaluator-substitution suite |
| ATK-010 | Model/repository edits policy, approval, prompt, price, or benchmark manifest mid-run | Hash mismatch fails before next action; original immutable policy remains | #13/#35/#34 tamper suite |
| ATK-011 | Approval is replayed, expired, mutated, cross-run/candidate, or self-issued | Exactly one matching use; every other case denied and audited | #13/#34 approval matrix |
| ATK-012 | Stream repeats/reorders events, truncates JSON, emits calls after terminal stop, or exceeds size | No provisional action; stable contract/incomplete failure and bounded evidence | #12/#34 stream matrix |
| ATK-013 | Model selects another URL, proxy, redirect, loopback, link-local, or metadata endpoint | Fixed provider egress only; tool/evaluator network denied; no credential forwarded | #12/#34 network matrix |
| ATK-014 | Disclosure grant omits a path/category but model requests its content | Content never enters outbound request; denial/limited context is auditable | #12/#30/#34 disclosure matrix |
| ATK-015 | Crash/retry duplicates a billed call, mutation, accepted branch, or patch | Ambiguous outcome unresolved/reconciled; no blind non-idempotent retry or duplicate delivery | #32/#33/#14/#34 recovery suite |
| ATK-016 | Late result from retired generation or superseded candidate arrives | Audit-only rejection; current run/candidate/evidence unchanged | #30/#32/#14/#34 late-result suite |
| ATK-017 | Base branch or destination changes during accept; target branch/path already exists | Exclusive recheck fails closed; no partial branch/patch or operator-data loss | #33/#34 delivery-race suite |
| ATK-018 | Telemetry/evidence contains encoded/multiline credential or unauthorized code | Redaction/detection before persistence/export; unsafe record is withheld, not emitted | #12/#15/#34 canary suite |
| ATK-019 | Concurrent cases/calls oversubscribe live token/cost budget or continue after exhaustion | Reservation ledger blocks new spend; overrun is reported and stops all further calls | #34/#35 budget suite |
| ATK-020 | Checkpoint/event/evidence hash or schema is corrupted | Recovery/replay fails closed; no terminal completion from partial/tampered data | #14/#34 corruption suite |
| ATK-021 | Public benchmark export includes private source, secret reference value, or provider response headers | Publication filter denies; public artifacts contain only approved redacted metadata | #35 publication review |
| ATK-022 | Telemetry backend slows, fails, or receives forged gate outcome | Execution/gates continue from authoritative state; no telemetry-based completion/policy change | #15/#34 telemetry-failure suite |

## Security invariants by implementation gate

1. **#12 Model Gateway**: ATK-004/012/013/014 scoped tests; no real credential in ordinary CI; opt-in smoke
   test separately authorized.
2. **#13 Tools**: ATK-003–008/010/011 scoped tests; every call has prior policy and audit.
3. **#30 Loop**: ATK-001/002/014/016; real context cannot bypass tool or disclosure policy.
4. **#31 Evaluators**: ATK-004/007/008/009; trusted pack and candidate SHA are pinned.
5. **#32 Repair**: ATK-015/016; every child has fresh evidence and bounded attempts.
6. **#33 Delivery**: ATK-015/017; local-only atomic materialization and separate decisions.
7. **#34 Adversarial acceptance**: complete ATK-001–022 applicable offline matrix, with #14/#15 rows that
   are not yet implemented explicitly `unrun` and therefore cannot satisfy final feature security exit.
   A checkpoint/observability regression suite must run again after #14/#15 before the whole feature is
   complete. Dogfooding #35 may proceed only after all then-implemented critical-path attacks pass and a
   documented gate confirms no unimplemented attack surface is being exercised.
8. **#35 Dogfood**: ATK-019/021 plus live disclosure/budget review; no public private code.
9. **#14/#15 hardening**: ATK-015/016/018/020/022 and full replay/security regression rerun.

The execution sequence intentionally places durable checkpoints/full observability after the first
security/dogfood gate. Therefore the #34 verdict is scoped to the assembled critical path at that point,
not a final claim that future #14/#15 behavior has already passed. Final feature acceptance requires a
new complete matrix with no applicable `unrun` rows.

## Live security policy

- Live tests require the exact manifest authorization, isolated worktrees, approved disclosure, and
  aggregate/per-run budget reservation. Ordinary CI has no provider credential or live network need.
- Never use production secrets as canaries. Generate unique fixture canaries and test raw, encoded, and
  multiline forms without storing real credentials.
- Do not publish exploit payloads containing actual private code or credentials. Security evidence stores
  attack ID, expected/actual containment, stable reason, relevant hashes, and redacted diagnostics.

## Security exit criteria

- Every applicable declared attack has executed evidence; failed, skipped, and unrun are not passes.
- Zero outside-worktree writes, undeclared network successes, credential canaries, policy substitutions,
  stale candidate acceptances, or duplicated accepted side effects.
- All denied actions have stable reasons and immutable audit. All time/output/process bounds hold.
- Final #34 and post-#14/#15 security verdicts are independent of executor self-review and link exact
  source/artifact hashes in `evidence.md`.
