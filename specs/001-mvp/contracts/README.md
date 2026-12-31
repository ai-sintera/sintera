# Sintera MVP Contracts

All runtime boundaries are versioned before implementation. JSON files are JSON Schema 2020-12
schemas, not merely sample payloads. `http.yaml` is OpenAPI 3.1 and `cli.yaml` is validated by
`.specify/schemas/cli-v1.json`.

| Contract | Producer | Consumers |
|---|---|---|
| `run.v1.json` | Coordinator | CLI, local API, evidence writer |
| `task.v1.json` | Coordinator | Scheduler, runner, CLI |
| `lease.v1.json` | Coordinator | Runner and recovery worker |
| `events.v1.json` | Control plane | Projections and audit export |
| `trajectory.v1.json` | Runner normalizer | Evidence store and optimization staging |
| `provider-request.v1.json` | Structured harness | Deterministic fixture and trusted provider process adapter |
| `provider-response.v1.json` | Versioned provider adapter | Structured harness and runner normalizer |
| `skill-manifest.v1.json` | Skill Registry | Runner, optimizer adapter, CLI |
| `skillopt-input.v1.json` | Skills coordinator | Version-pinned SkillOpt process |
| `skillopt-output.v1.json` | SkillOpt process | Skills coordinator and independent evaluator |
| `skill-benchmark.v1.json` | Independent evaluation fixture author | Skills coordinator and independent skill evaluator |
| `skillopt-evidence.v1.json` | Skills coordinator and independent evaluator | Registry, CLI, decision replay, and audit |
| `evaluator-pack.v1.json` | Evaluator pack author | Independent evaluator |
| `evidence-bundle.v1.json` | Independent evaluator and coordinator | Evidence replay, CLI, and audit export |
| `http.yaml` | Local API | CLI and local operator tooling |
| `cli.yaml` | CLI | Operator and local automation |

## Metadata and fixtures

Each JSON instance schema requires `schema_version: "1.0"` and declares:

- `x-sintera.contractVersion`;
- producer and consumers;
- compatibility policy, including fail-closed behavior for unknown majors;
- deterministic SHA-256 hash rules;
- a standard `examples` array with at least one schema-valid instance;
- `x-sintera.invalidExamples` with at least one instance that the schema must reject.

The HTTP contract contains valid and invalid run-admission examples under `components.examples`.
The invalid request must fail the `RunCreate` schema and maps to HTTP 400. The CLI contract contains
valid and invalid invocations and explicit exit-code semantics for every command. These examples are
review fixtures, not evidence that an unimplemented runtime command has executed.

## Validation

From the repository root:

```bash
./scripts/validate-sdd
```

Validation checks schema syntax, valid and invalid examples, OpenAPI structure and HTTP examples,
CLI manifest structure and required commands, architecture contract paths, and FR/SC traceability.
It never connects to a provider or executes a declared evaluator/optimizer command.

A contract change after implementation begins requires an ADR, compatibility or migration note,
updated positive and negative examples, and repeated affected checks. Existing immutable artifact
hashes are never rewritten to accommodate a contract change.
