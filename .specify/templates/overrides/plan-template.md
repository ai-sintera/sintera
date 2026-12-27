# Implementation Plan: [FEATURE]

**Branch**: `[###-feature-name]` | **Date**: [DATE] | **Spec**: [spec.md](./spec.md)

## Summary

[Primary observable requirement and the selected technical approach from research.]

## Technical Context

**Language/Version**: [Concrete version or a documented decision owner and due gate]
**Primary Dependencies**: [Version-pinned dependencies and source references]
**Storage**: [Storage boundary or N/A]
**Testing**: [Unit, contract, integration, security, recovery, and evaluation tooling]
**Target Platform**: [Supported runtime]
**Project Type**: [Component or system type]
**Performance Goals**: [Measurable target or N/A with rationale]
**Constraints**: [Security, compatibility, offline, or resource limits]
**Scale/Scope**: [Feature boundary and exclusions]

## Constitution Check

*GATE: Must pass before research and again after design.*

| Principle | Affected | Compliance evidence |
|---|---|---|
| [Constitution principle] | [yes/no] | [Artifact, contract, test, or N/A rationale] |

## Research and Design Artifacts

- Research: [research.md](./research.md), including upstream revisions and licenses.
- Data model: [data-model.md](./data-model.md), including states and transactions.
- Architecture: [architecture.yaml](./architecture.yaml); reference it instead of duplicating its
  module and dependency declarations in prose.
- Contracts: [contracts/](./contracts/), with schemas and valid and invalid examples.
- Decisions: [decisions/](./decisions/), with ADRs for durable or changed boundaries.

## Project Structure

```text
[Concrete repository paths introduced or changed by this feature.]
```

**Structure Decision**: [Explain ownership and adapter boundaries.]

## Implementation Order

1. [Contract and failing test]
2. [Implementation]
3. [Verification and evidence]

## Compatibility and Migration

[Version policy, backward compatibility, data migration, and rollback of migrated data. State N/A
with rationale when no persisted or external interface changes.]

## Test Strategy

| FR/SC | Test level | Fixture or command | Expected result |
|---|---|---|---|
| FR-001 / SC-001 | [level] | [reproducible check] | [pass/fail behavior] |

## Rollout and Rollback

[Release sequence, previous accepted state, recovery procedure, and evidence required to stop or roll
back.]

## Open Risks

| Risk | Impact | Mitigation or explicit deferral |
|---|---|---|

## Evidence Requirements

`evidence.md` MUST contain only executed checks and their actual results. Record commands, relevant
fixture and artifact hashes, known limitations, and reviewer verdict. Every FR requires implementation
and test evidence; every SC requires measured evidence before the feature is complete.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| [Only when a constitution violation is explicitly approved] | [rationale] | [reason] |
