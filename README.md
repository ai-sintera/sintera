# Sintera

Sintera is a self-hosted Rust platform for verified agent-driven software delivery and versioned skill improvement.

## Platform architecture

The platform is organized around a policy-controlled agent kernel. External
providers, tools, and optimization projects connect through versioned adapter
contracts. Every run produces immutable evidence that can be inspected,
replayed, and used by the skill promotion pipeline.

```mermaid
flowchart TB
    classDef input fill:#e8f1ff,stroke:#3b82f6,color:#102a43
    classDef gateway fill:#fff0db,stroke:#d97706,color:#4a2c0a
    classDef kernel fill:#dcecff,stroke:#2563eb,color:#102a43
    classDef plane fill:#e5f7ee,stroke:#16a34a,color:#123524
    classDef verify fill:#fbe4ef,stroke:#db2777,color:#4a1027
    classDef learn fill:#eee7ff,stroke:#7c3aed,color:#2e1065
    classDef ops fill:#f3f4f6,stroke:#4b5563,color:#111827

    subgraph triggers[Users and triggers]
        cli[CLI]
        api[Local API]
        hooks[Repository events]
        schedule[Scheduled runs]
    end

    subgraph models[Model Gateway]
        profiles[Provider and model profiles]
        providers[OpenAI-compatible and local providers]
        capabilities[Streaming, tools, structured output]
    end

    subgraph security[Identity and policy]
        identity[Run and agent identity]
        policy[Policy engine]
        secrets[Credential and network boundary]
    end

    subgraph tools[Tool Gateway]
        registry[Tool registry and routing]
        mcp[MCP and native connectors]
        approvals[Approval, timeout, retry]
    end

    subgraph context[Context intelligence]
        assembly[Context assembly and compaction]
        memory[Procedural and semantic memory]
        handoff[Versioned handoff artifacts]
    end

    subgraph kernel[Agent Kernel]
        admission[Run admission]
        planner[Planning and orchestration]
        loop[Agent loop]
        scheduler[Task graph and scheduler]
        sessions[Run and session management]
        control[Pause, resume, cancel, retry]
    end

    subgraph execution[Execution plane]
        worktree[Isolated Git worktrees]
        harness[Structured and FreeHand harnesses]
        sandbox[Sandboxed commands and browser adapters]
        leases[Leases, heartbeats, recovery]
        artifacts[Artifact store]
    end

    subgraph world[External world]
        repos[Repositories]
        services[APIs and SaaS]
        agents[External agents]
    end

    subgraph verify[Verification and evidence]
        checks[Deterministic checks]
        review[Independent review]
        packs[Evaluator packs]
        evidence[Immutable evidence bundles]
        pin[Candidate SHA and artifact hashes]
    end

    subgraph learn[Skills and evaluation]
        skillreg[Skill registry]
        trajectories[Trajectory store]
        skillopt[SkillOpt]
        skilllens[SkillLens]
        evalopt[EvalOpt and EnvOpt]
        promotion[Held-out validation and promotion]
    end

    subgraph ops[Observability and AgentOps]
        traces[Logs, traces, metrics]
        audit[Audit and governance]
        cicd[Validation, release, rollback]
    end

    triggers --> admission
    models --> loop
    security --> admission
    security --> tools
    tools --> loop
    context --> loop
    admission --> planner --> scheduler
    scheduler --> sessions --> loop
    loop --> worktree
    loop --> tools
    sessions --> leases
    worktree --> harness --> sandbox
    sandbox --> world
    sandbox --> artifacts
    sessions --> checks
    artifacts --> verify
    checks --> review --> packs --> evidence
    pin --> evidence
    loop --> trajectories
    evidence --> skillreg
    trajectories --> skilllens --> skillopt
    skillopt --> promotion
    evalopt --> promotion
    promotion --> skillreg
    kernel --> traces
    execution --> traces
    verify --> audit
    learn --> cicd
    cicd --> promotion

    class cli,api,hooks,schedule input
    class profiles,providers,capabilities gateway
    class identity,policy,secrets gateway
    class registry,mcp,approvals gateway
    class assembly,memory,handoff plane
    class admission,planner,loop,scheduler,sessions,control kernel
    class worktree,harness,sandbox,leases,artifacts plane
    class repos,services,agents input
    class checks,review,packs,evidence,pin verify
    class skillreg,trajectories,skillopt,skilllens,evalopt,promotion learn
    class traces,audit,cicd ops
```

The execution path is intentionally evidence-first:

```text
trigger -> admit -> plan -> schedule -> execute -> verify -> record evidence
                                                       -> validate skill -> promote or reject
```

## Development

The Rust workspace implements the twelve crate boundaries defined in
[`ADR-001`](specs/001-mvp/decisions/ADR-001.md), the T020 composition amendment in
[`ADR-002`](specs/001-mvp/decisions/ADR-002.md), the T030 recovery/evidence decision in
[`ADR-003`](specs/001-mvp/decisions/ADR-003.md), and the T040 registry/SkillOpt decision in
[`ADR-004`](specs/001-mvp/decisions/ADR-004.md). Install [`rustup`](https://rustup.rs/) and use the
committed `rust-toolchain.toml`; stable Rust 1.101.0 is both the selected toolchain and the MSRV.

```bash
cargo check --workspace --locked
cargo test --workspace --locked
./scripts/validate-sdd
```

The domain crate implements deterministic Run, Task, AgentSession, and Lease transitions, dependency
graphs, stable errors, and event hashing. The storage crate adds versioned SQLite WAL migrations,
atomic event/projection transactions, idempotency, and verified replay. T020 adds canonical Git
worktrees, a deterministic provider and bounded process adapter, structured planner/worker/reviewer
harnesses, durable heartbeats, redaction, and canonical trajectories. T030 adds resumable stale-lease
recovery, bounded retry, late-result rejection, pause/resume/cancel orchestration, independent fixture
checks/review gating, and immutable candidate-pinned evidence replay. T040 adds migration 2 for an
immutable Skill Registry, registered run skill/evaluator identities, a bounded SkillOpt process adapter
with Landlock and seccomp isolation, independent training/held-out evaluation, and reproducible
promotion/rollback decisions. The optimizer
fixture is deterministic and version-pinned; no upstream SkillOpt distribution or production model
quality claim is included.

```bash
cargo build -p sintera-cli --locked
target/debug/sintera execute --repository /path/to/fixture --brief 'Fix the fixture' --wait
target/debug/sintera run --repository /path/to/fixture --brief 'Fix the fixture' --wait
```

`execute` prints `run.v1` in `verifying` and writes three trajectories plus a redacted patch under the
fixture's `.sintera/artifacts/<run-id>/` directory; it deliberately performs no final acceptance. `run`
adds independent checks and review, writes read-only `evidence.json`, embeds the identical bundle in the
terminal event, and returns `completed` only after full replay passes. Failed checks or review preserve
`failed` evidence and return nonzero. Validate actual output independently with
`scripts/validate_local_execution.py` and `scripts/validate_verification.py`.

The explicitly selected `--provider openai --config <run-configuration.json>` path uses the iterative
planner/worker/reviewer runner, native Tool Gateway, and trusted evaluator packs without deterministic-provider
fallback. Each `evaluator_packs` reference resolves to `evaluator-packs/<id>-<version>.json` beside the
operator configuration, outside the candidate repository. Manifest/source/executable hashes must match before
provider execution. Every declared check runs with fixed argv, an explicit credential-free environment,
network denial, bounded output/time and process-group cleanup in a fresh worktree at the exact candidate SHA.
The real path writes `evaluation-<check-id>.json` and `evidence-v2.json`; failed/denied/timeout checks produce
`failed`, never `completed`, and retain redacted diagnostics. Offline Rust/Node and security acceptance is
available with `cargo test -p sintera-evaluator --test real_packs --locked` and
`cargo test -p sintera-coordinator --test real_verification --locked`. The earlier fixture evaluator remains
restricted to the explicit deterministic run identity; it is not a real-run fallback.

For an existing experiment in the current repository's `.sintera/sintera.db`, the decision commands are:

```bash
target/debug/sintera skill promote <experiment-id> --json
target/debug/sintera skill rollback <skill-id> --to <version-id> --json
```

Both emit `skill-manifest.v1`; only independently improving experiments can promote. Rollback requires
previously accepted content and preserves every decision. Run the eight-mode optimizer/evaluation oracle
with:

```bash
cargo build -p sintera-skills --bin sintera-skillopt-experiment-fixture --locked
uv run --frozen --group sdd python -I scripts/validate_skillopt.py \
  --binary target/debug/sintera \
  --fixture-binary target/debug/sintera-skillopt-experiment-fixture
```

See [the quickstart](specs/001-mvp/quickstart.md) for complete temporary-repository fixtures.

## Documentation

- [Architecture](docs/architecture.md)
- [Roadmap](docs/roadmap.md)
- [Spec-Driven Development](docs/sdd.md)
- [SDD Bootstrap and Validation](docs/sdd-bootstrap.md)
- [Pull request CI](docs/ci.md)
- [Release CI/CD and rollback](docs/release.md)

The repository contains implemented T010 domain/storage behavior, T020 local execution, T030
recovery plus independent verification/evidence, and T040 SkillOpt evaluation/promotion/rollback.
The independent T900 source and artifact verdicts passed, and required delivery run 53000783221 passed all
four checks. Full criterion evidence and remaining non-goals are recorded in `specs/001-mvp/evidence.md`.
