---
description: "Sintera task list with FR/SC traceability and evidence gates"
---

# Tasks: [FEATURE NAME]

**Input**: Design documents from `/specs/[###-feature-name]/`
**Prerequisites**: spec.md, research.md, architecture.yaml, data-model.md, contracts/, plan.md

## Format

- [ ] T### [P] [US#] Imperative description
  - **FR**: FR-001
  - **SC**: SC-001
  - **Input**: [Required specifications, contracts, or prior outputs]
  - **Paths**: [Exact files or directories this task may change]
  - **Depends on**: [Task IDs or None]
  - **Tests**: [Failing test, contract check, security check, benchmark, or inspection]
  - **Acceptance**: [Observable condition and failure behavior]
  - **Owner**: [Researcher, Specification author, Architect, Implementer, Verifier, or Evaluator]
  - **Evidence**: [evidence.md section and result; use Pending until executed]

Tasks MUST be grouped under Setup, Foundational, and prioritized User Story phases. `[P]` means the
task has no unresolved dependency and disjoint write territory. Tests MUST be written and observed to
fail before implementation when they cover new behavior. Mark a checkbox `[x]` only after its tests
and acceptance condition pass and the executed result is entered in `evidence.md`.

## Phase 1: Setup (Shared Infrastructure)

- [ ] T001 [P] Create feature structure
  - **FR**: FR-001
  - **SC**: SC-001
  - **Input**: plan.md
  - **Paths**: [exact paths]
  - **Depends on**: None
  - **Tests**: [required artifact validation]
  - **Acceptance**: [condition]
  - **Owner**: Implementer
  - **Evidence**: Pending

## Phase 2: Foundational (Blocking Prerequisites)

[Tasks shared by all user stories. No story starts until this checkpoint passes.]

## Phase 3: User Story 1 - [Title] (Priority: P1)

**Independent Test**: [Standalone journey verification.]

### Tests

[Test tasks precede implementation tasks.]

### Implementation

[Implementation tasks with the complete field set above.]

**Checkpoint**: [Story result and executed evidence reference.]

## Traceability and Verification Matrix

| FR | SC | Tasks | Verification | Evidence |
|---|---|---|---|---|
| FR-001 | SC-001 | T001 | [command or inspection] | [executed result or Pending] |

## Dependencies and Execution Order

[Explicit dependency graph, independent story tests, and safe parallel opportunities.]
