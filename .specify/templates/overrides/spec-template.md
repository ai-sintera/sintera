# Feature: [FEATURE NAME]

**Feature Branch**: `[###-feature-name]`
**Created**: [DATE]
**Status**: Draft
**Input**: User description: "$ARGUMENTS"

## Problem

[Observable problem, affected actors, and why the current behavior is insufficient.]

## Goals

- [Observable outcome within this feature's boundary.]

## Non-goals

- [Explicitly excluded behavior, integration, or delivery phase.]

## User scenarios

### User Story 1 - [Brief Title] (Priority: P1)

[Prioritized, independently testable user journey.]

**Why this priority**: [Value and delivery rationale.]

**Independent Test**: [Action and observable value without relying on another story.]

**Acceptance Scenarios**:

1. **Given** [initial state], **When** [action], **Then** [expected outcome]
2. **Given** [failure state], **When** [action], **Then** [visible failure and recovery behavior]

### Edge Cases

- [Boundary condition and expected behavior.]

## Functional requirements

- **FR-001**: [Actor and trigger] MUST [testable outcome], including [failure behavior].
- **FR-002**: [Next requirement. Use a unique, stable FR-xxx identifier.]

### Key Entities

- **[Entity]**: [Identity, important attributes, relationships, and lifecycle without implementation
  details.]

## Failure and recovery cases

- [Timeout, crash, restart, retry, cancellation, migration, or rollback behavior.]

## Security requirements

- [Path, command, network, credential, privacy, provenance, or approval controls.]

## Evaluation requirements

- [Acceptance fixture, benchmark, baseline, candidate, split, seed, evaluator, and gate requirements.
  State why a benchmark is not applicable when the feature cannot change agent behavior.]

## Success criteria

- **SC-001**: [Measurable, technology-agnostic outcome tied to a user or operational result.]
- **SC-002**: [Next criterion. Use a unique, stable SC-xxx identifier.]

## Assumptions

- [Documented default or dependency. Do not leave an implicit behavioral decision.]

## Requirement and evidence map

| ID | Verification artifact or method | Evidence reference |
|---|---|---|
| FR-001 | [Contract, test, inspection, or benchmark] | [evidence.md section or pending] |
| SC-001 | [Measurement and expected threshold] | [evidence.md section or pending] |
