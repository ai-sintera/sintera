#!/usr/bin/env python3
"""Fail-closed validation for Sintera's Spec-Driven Development artifacts."""

from __future__ import annotations

import argparse
import json
from pathlib import Path, PurePosixPath
import re
import sys
from typing import Any, Iterable
from urllib.parse import urlsplit

import jsonschema
import yaml
from openapi_spec_validator import validate as validate_openapi
from referencing import Registry, Resource


OTHER_CONTRACTS = ("http.yaml", "cli.yaml")


class FeatureLayout:
    """Versioned artifact inventory for one independently validated feature."""

    def __init__(
        self,
        *,
        name: str,
        json_contracts: tuple[str, ...],
        required_cli_commands: frozenset[str],
        cli_id: str,
        cli_version: str,
        http_create_schema: str,
        http_valid_example: str,
        http_invalid_example: str,
        decision_count: int = 4,
        extra_documents: tuple[str, ...] = (),
    ) -> None:
        self.name = name
        self.json_contracts = json_contracts
        self.required_cli_commands = required_cli_commands
        self.cli_id = cli_id
        self.cli_version = cli_version
        self.http_create_schema = http_create_schema
        self.http_valid_example = http_valid_example
        self.http_invalid_example = http_invalid_example
        self.decision_count = decision_count
        self.extra_documents = extra_documents

    @property
    def root(self) -> PurePosixPath:
        return PurePosixPath("specs") / self.name

    @property
    def contract_root(self) -> PurePosixPath:
        return self.root / "contracts"

    @property
    def required_contracts(self) -> tuple[str, ...]:
        return self.json_contracts + OTHER_CONTRACTS

    @property
    def required_files(self) -> frozenset[PurePosixPath]:
        documents = (
            "spec.md",
            "research.md",
            "data-model.md",
            "architecture.yaml",
            "plan.md",
            "tasks.md",
            "evidence.md",
            "quickstart.md",
            "contracts/README.md",
            "checklists/requirements.md",
            "checklists/security.md",
            "checklists/evaluation.md",
        ) + self.extra_documents
        paths = {self.root / document for document in documents}
        paths.update(
            self.root / "decisions" / f"ADR-{number:03d}.md"
            for number in range(1, self.decision_count + 1)
        )
        paths.update(self.contract_root / name for name in self.required_contracts)
        return frozenset(paths)


MVP_JSON_CONTRACTS = (
    "run.v1.json",
    "task.v1.json",
    "lease.v1.json",
    "events.v1.json",
    "trajectory.v1.json",
    "provider-request.v1.json",
    "provider-response.v1.json",
    "skill-manifest.v1.json",
    "skillopt-input.v1.json",
    "skillopt-output.v1.json",
    "skill-benchmark.v1.json",
    "skillopt-evidence.v1.json",
    "evaluator-pack.v1.json",
    "evidence-bundle.v1.json",
)
REAL_EXECUTION_JSON_CONTRACTS = (
    "provider-profile.v1.json",
    "disclosure-grant.v1.json",
    "execution-policy.v1.json",
    "run-configuration.v1.json",
    "model-request.v1.json",
    "model-event.v1.json",
    "model-result.v1.json",
    "tool-schema.v1.json",
    "tool-call.v1.json",
    "tool-result.v1.json",
    "approval-grant.v1.json",
    "evaluator-pack.v2.json",
    "evaluator-result.v1.json",
    "candidate-lineage.v1.json",
    "candidate-diff.v1.json",
    "repair-decision.v1.json",
    "delivery-decision.v1.json",
    "checkpoint.v1.json",
    "trajectory.v2.json",
    "evidence-bundle.v2.json",
    "benchmark-manifest.v1.json",
    "benchmark-result.v1.json",
    "observability-record.v1.json",
    "real-execution-events.v1.json",
)
FEATURES = (
    FeatureLayout(
        name="001-mvp",
        json_contracts=MVP_JSON_CONTRACTS,
        required_cli_commands=frozenset(
            {"execute", "run", "status", "pause", "resume", "cancel", "skill.promote", "skill.rollback"}
        ),
        cli_id="cli.v1",
        cli_version="1.0",
        http_create_schema="RunCreate",
        http_valid_example="CreateRun",
        http_invalid_example="InvalidCreateRun",
    ),
    FeatureLayout(
        name="002-real-local-execution",
        json_contracts=REAL_EXECUTION_JSON_CONTRACTS,
        required_cli_commands=frozenset(
            {
                "execute", "run", "status", "pause", "resume", "cancel",
                "candidate.list", "candidate.diff", "candidate.evidence",
                "candidate.accept", "candidate.reject", "benchmark.validate",
                "benchmark.run", "skill.promote", "skill.rollback",
            }
        ),
        cli_id="cli.v2",
        cli_version="2.0",
        http_create_schema="RealRunCreate",
        http_valid_example="CreateRealRun",
        http_invalid_example="InvalidCreateRealRun",
        decision_count=6,
        extra_documents=("threat-model.md", "evaluation-plan.md"),
    ),
)

BASE_REQUIRED_FILES = frozenset(
    PurePosixPath(path)
    for path in (
        ".gitignore",
        "README.md",
        "pyproject.toml",
        "uv.lock",
        "docs/sdd-bootstrap.md",
        "docs/architecture.md",
        "docs/roadmap.md",
        ".claude/skills/speckit-constitution/SKILL.md",
        ".claude/skills/speckit-specify/SKILL.md",
        ".claude/skills/speckit-plan/SKILL.md",
        ".claude/skills/speckit-tasks/SKILL.md",
        ".specify/.gitignore",
        ".specify/init-options.json",
        ".specify/integration.json",
        ".specify/memory/constitution.md",
        ".specify/extensions.yml",
        ".specify/extensions/README.md",
        ".specify/schemas/architecture-v1.json",
        ".specify/schemas/cli-v1.json",
        ".specify/templates/overrides/spec-template.md",
        ".specify/templates/overrides/plan-template.md",
        ".specify/templates/overrides/tasks-template.md",
        "scripts/validate-sdd",
        "scripts/validate_sdd.py",
        "scripts/validate_skillopt.py",
    )
)
REQUIRED_FILES = BASE_REQUIRED_FILES.union(*(feature.required_files for feature in FEATURES))
REQUIRED_CONTRACTS = tuple(
    str(feature.contract_root / name)
    for feature in FEATURES
    for name in feature.required_contracts
)

PLACEHOLDER = re.compile(
    r"\[(?:PROJECT_NAME|FEATURE NAME|CONSTITUTION_VERSION|RATIFICATION_DATE|"
    r"LAST_AMENDED_DATE|NEEDS CLARIFICATION)[^\]]*\]|TODO\([A-Z_]+\)"
)
FR_ID = re.compile(r"\bFR-\d{3}\b")
SC_ID = re.compile(r"\bSC-\d{3}\b")
FR_DEFINITION = re.compile(r"^- \*\*(FR-\d{3})\*\*:", re.MULTILINE)
SC_DEFINITION = re.compile(r"^- \*\*(SC-\d{3})\*\*:", re.MULTILINE)


def _path_is_within_root(root: Path, path: Path) -> bool:
    try:
        path.resolve(strict=False).relative_to(root)
    except (OSError, RuntimeError, ValueError):
        return False
    return True


def _iter_references(value: Any) -> Iterable[str]:
    if isinstance(value, dict):
        for key, item in value.items():
            if key == "$ref" and isinstance(item, str):
                yield item
            else:
                yield from _iter_references(item)
    elif isinstance(value, list):
        for item in value:
            yield from _iter_references(item)


def _check_local_references(
    root: Path,
    relative: PurePosixPath,
    document: Any,
    errors: list[str],
) -> bool:
    """Allow internal references and relative files that resolve inside the checkout."""

    safe = True
    for reference in _iter_references(document):
        if reference.startswith("#"):
            continue
        target_reference = reference.split("#", 1)[0]
        parsed = urlsplit(target_reference)
        if parsed.scheme or parsed.netloc or parsed.query or not _is_safe_relative(parsed.path):
            errors.append(f"{relative}: external or unsafe $ref is forbidden: {reference}")
            safe = False
            continue
        target = (root / relative).parent / PurePosixPath(parsed.path)
        if not _path_is_within_root(root, target):
            errors.append(f"{relative}: $ref resolves outside repository: {reference}")
            safe = False
    return safe


def _read_text(root: Path, relative: PurePosixPath, errors: list[str]) -> str | None:
    path = root / relative
    if not _path_is_within_root(root, path):
        errors.append(f"{relative}: artifact resolves outside repository")
        return None
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as exc:
        errors.append(f"{relative}: cannot be read: {exc}")
        return None


def _load_json(root: Path, relative: PurePosixPath, errors: list[str]) -> Any | None:
    text = _read_text(root, relative, errors)
    if text is None:
        return None
    try:
        return json.loads(text)
    except json.JSONDecodeError as exc:
        errors.append(f"{relative}: invalid JSON at line {exc.lineno}: {exc.msg}")
        return None


def _load_yaml(root: Path, relative: PurePosixPath, errors: list[str]) -> Any | None:
    text = _read_text(root, relative, errors)
    if text is None:
        return None
    try:
        return yaml.safe_load(text)
    except yaml.YAMLError as exc:
        errors.append(f"{relative}: invalid YAML: {exc}")
        return None


def _schema_errors(
    schema: Any,
    relative: PurePosixPath,
) -> tuple[list[str], jsonschema.Draft202012Validator | None]:
    errors: list[str] = []
    if not isinstance(schema, dict):
        return [f"{relative}: schema root must be an object"], None
    try:
        jsonschema.Draft202012Validator.check_schema(schema)
    except jsonschema.SchemaError as exc:
        errors.append(f"{relative}: invalid JSON Schema: {exc.message}")
        return errors, None
    validator = jsonschema.Draft202012Validator(
        schema,
        format_checker=jsonschema.Draft202012Validator.FORMAT_CHECKER,
    )
    return errors, validator


def _validation_message(error: jsonschema.ValidationError) -> str:
    location = "/".join(str(part) for part in error.absolute_path) or "<root>"
    return f"{location}: {error.message}"


def _check_required_files(root: Path, errors: list[str]) -> None:
    for relative in sorted(REQUIRED_FILES, key=str):
        path = root / relative
        if not _path_is_within_root(root, path):
            errors.append(f"{relative}: required artifact resolves outside repository")
        elif not path.is_file():
            errors.append(f"{relative}: required artifact is missing")


def _check_init_and_extension_config(root: Path, errors: list[str]) -> None:
    init_path = PurePosixPath(".specify/init-options.json")
    init = _load_json(root, init_path, errors)
    if isinstance(init, dict):
        expected = {"integration": "claude", "script": "sh", "speckit_version": "1.5.1"}
        for key, value in expected.items():
            if init.get(key) != value:
                errors.append(f"{init_path}: {key} must be {value!r}")

    extension_path = PurePosixPath(".specify/extensions.yml")
    config = _load_yaml(root, extension_path, errors)
    if not isinstance(config, dict):
        if config is not None:
            errors.append(f"{extension_path}: root must be a mapping")
        return
    installed = config.get("installed")
    if not isinstance(installed, list) or not all(isinstance(item, str) for item in installed):
        errors.append(f"{extension_path}: installed must be a list of extension IDs")
    elif installed:
        errors.append(
            f"{extension_path}: no reusable extension is approved by T000; installed must be empty"
        )
    if not isinstance(config.get("hooks"), dict):
        errors.append(f"{extension_path}: hooks must be a mapping")
    elif config["hooks"]:
        errors.append(f"{extension_path}: T000 must not activate lifecycle hooks")


def _check_constitution(root: Path, errors: list[str]) -> None:
    relative = PurePosixPath(".specify/memory/constitution.md")
    text = _read_text(root, relative, errors)
    if text is None:
        return
    required_phrases = (
        "Rust Owns Runtime and State",
        "Contracts Precede Integration",
        "Execution and Credentials Stay Isolated",
        "Independent Verification Produces Evidence",
        "Evaluation Gates Promotion",
        "Recovery and Rollback Are Designed Up Front",
        "Requirements and Success Criteria Are Traceable",
        "Tests and Architecture Checks Precede Acceptance",
    )
    for phrase in required_phrases:
        if phrase not in text:
            errors.append(f"{relative}: required constitution content is missing: {phrase}")
    governance_patterns = {
        "Version": r"\d+\.\d+\.\d+",
        "Ratified": r"\d{4}-\d{2}-\d{2}",
        "Last Amended": r"\d{4}-\d{2}-\d{2}",
    }
    for label, value_pattern in governance_patterns.items():
        if not re.search(rf"\*\*{label}\*\*: {value_pattern}(?:\s|\||$)", text):
            errors.append(f"{relative}: invalid or missing constitution {label} metadata")
    match = PLACEHOLDER.search(text)
    if match:
        errors.append(f"{relative}: unresolved placeholder: {match.group(0)}")


def _check_json_contracts(root: Path, feature: FeatureLayout, errors: list[str]) -> None:
    required_metadata = {
        "contractVersion",
        "producer",
        "consumers",
        "compatibility",
        "hashRule",
        "invalidExamples",
    }
    for name in feature.json_contracts:
        relative = feature.contract_root / name
        schema = _load_json(root, relative, errors)
        if schema is None:
            continue
        if not _check_local_references(root, relative, schema, errors):
            continue
        schema_errors, validator = _schema_errors(schema, relative)
        errors.extend(schema_errors)
        if validator is None:
            continue

        metadata = schema.get("x-sintera")
        if not isinstance(metadata, dict):
            errors.append(f"{relative}: x-sintera metadata must be an object")
            continue
        missing_metadata = sorted(required_metadata - metadata.keys())
        if missing_metadata:
            errors.append(f"{relative}: missing x-sintera fields: {', '.join(missing_metadata)}")
            continue
        for key in ("contractVersion", "producer", "compatibility", "hashRule"):
            if not isinstance(metadata[key], str) or not metadata[key].strip():
                errors.append(f"{relative}: x-sintera.{key} must be a nonempty string")
        if not isinstance(metadata["consumers"], list) or not metadata["consumers"]:
            errors.append(f"{relative}: x-sintera.consumers must be a nonempty array")

        examples = schema.get("examples")
        if not isinstance(examples, list) or not examples:
            errors.append(f"{relative}: at least one valid example is required")
        else:
            for index, example in enumerate(examples, start=1):
                result = sorted(validator.iter_errors(example), key=lambda item: list(item.path))
                if result:
                    details = "; ".join(_validation_message(error) for error in result[:3])
                    errors.append(f"{relative}: valid example {index} failed: {details}")

        invalid_examples = metadata["invalidExamples"]
        if not isinstance(invalid_examples, list) or not invalid_examples:
            errors.append(f"{relative}: at least one invalid example is required")
        else:
            for index, example in enumerate(invalid_examples, start=1):
                if validator.is_valid(example):
                    errors.append(f"{relative}: invalid example {index} was accepted")


def _is_safe_relative(value: str) -> bool:
    path = PurePosixPath(value)
    return (
        bool(value)
        and not path.is_absolute()
        and ".." not in path.parts
        and "\\" not in value
        and value not in {".", ""}
    )


def _find_import_cycle(graph: dict[str, list[str]]) -> list[str] | None:
    visiting: set[str] = set()
    visited: set[str] = set()
    stack: list[str] = []

    def visit(node: str) -> list[str] | None:
        if node in visiting:
            start = stack.index(node)
            return stack[start:] + [node]
        if node in visited:
            return None
        visiting.add(node)
        stack.append(node)
        for target in graph.get(node, []):
            cycle = visit(target)
            if cycle:
                return cycle
        stack.pop()
        visiting.remove(node)
        visited.add(node)
        return None

    for node in graph:
        cycle = visit(node)
        if cycle:
            return cycle
    return None


def _check_architecture(root: Path, feature: FeatureLayout, errors: list[str]) -> None:
    relative = feature.root / "architecture.yaml"
    manifest = _load_yaml(root, relative, errors)
    schema_path = PurePosixPath(".specify/schemas/architecture-v1.json")
    schema = _load_json(root, schema_path, errors)
    references_safe = _check_local_references(root, schema_path, schema, errors)
    schema_errors, validator = _schema_errors(schema, relative=schema_path)
    errors.extend(schema_errors)
    if not isinstance(manifest, dict) or validator is None or not references_safe:
        if manifest is not None and not isinstance(manifest, dict):
            errors.append(f"{relative}: manifest root must be a mapping")
        return

    for error in sorted(validator.iter_errors(manifest), key=lambda item: list(item.path)):
        errors.append(f"{relative}: {_validation_message(error)}")

    modules = manifest.get("modules", [])
    module_paths = [module.get("path") for module in modules if isinstance(module, dict)]
    duplicates = sorted({path for path in module_paths if module_paths.count(path) > 1})
    for path in duplicates:
        errors.append(f"{relative}: duplicate module path: {path}")
    known_modules = {path for path in module_paths if isinstance(path, str)}
    graph: dict[str, list[str]] = {}
    for module in modules:
        if not isinstance(module, dict):
            continue
        path = module.get("path")
        if not isinstance(path, str) or not _is_safe_relative(path):
            errors.append(f"{relative}: unsafe module path: {path!r}")
            continue
        imports = module.get("mayImport", [])
        if isinstance(imports, list):
            graph[path] = [target for target in imports if isinstance(target, str)]
            for target in imports:
                if not isinstance(target, str) or target not in known_modules:
                    errors.append(f"{relative}: {path} has unknown mayImport target: {target}")
                elif target == path:
                    errors.append(f"{relative}: {path} cannot import itself")
    cycle = _find_import_cycle(graph)
    if cycle:
        errors.append(f"{relative}: module import cycle: {' -> '.join(cycle)}")

    runtime = manifest.get("runtime", {})
    if isinstance(runtime, dict):
        for key in ("coordinator", "storage"):
            target = runtime.get(key)
            if target not in known_modules:
                errors.append(f"{relative}: runtime.{key} is not a declared module: {target}")

    contracts = manifest.get("contracts", [])
    declared_paths: list[str] = []
    contract_ids: list[str] = []
    for contract in contracts:
        if not isinstance(contract, dict):
            continue
        contract_id = contract.get("id")
        path = contract.get("path")
        if isinstance(contract_id, str):
            contract_ids.append(contract_id)
        if not isinstance(path, str) or not _is_safe_relative(path):
            errors.append(f"{relative}: unsafe contract path: {path!r}")
            continue
        declared_paths.append(path)
        contract_path = root / path
        if not _path_is_within_root(root, contract_path):
            errors.append(f"{relative}: declared contract resolves outside repository: {path}")
        elif not contract_path.is_file():
            errors.append(f"{relative}: declared contract is missing: {path}")
    for value, label in ((contract_ids, "ID"), (declared_paths, "path")):
        duplicates = sorted({item for item in value if value.count(item) > 1})
        for duplicate in duplicates:
            errors.append(f"{relative}: duplicate contract {label}: {duplicate}")

    expected_paths = {str(feature.contract_root / name) for name in feature.required_contracts}
    actual_paths = set(declared_paths)
    for path in sorted(expected_paths - actual_paths):
        errors.append(f"{relative}: required contract is not declared: {path}")
    for path in sorted(actual_paths - expected_paths):
        errors.append(f"{relative}: undeclared T000 contract path: {path}")

    spec_text = _read_text(root, feature.root / "spec.md", errors) or ""
    tasks_text = _read_text(root, feature.root / "tasks.md", errors) or ""
    requirement_definitions = FR_DEFINITION.findall(spec_text)
    criterion_definitions = SC_DEFINITION.findall(spec_text)
    for identifier in sorted(
        {item for item in requirement_definitions if requirement_definitions.count(item) > 1}
    ):
        errors.append(f"{feature.root}/spec.md: duplicate requirement definition: {identifier}")
    for identifier in sorted(
        {item for item in criterion_definitions if criterion_definitions.count(item) > 1}
    ):
        errors.append(f"{feature.root}/spec.md: duplicate success criterion definition: {identifier}")
    spec_requirements = set(requirement_definitions)
    spec_criteria = set(criterion_definitions)
    manifest_requirements = set(manifest.get("requirements", []))
    manifest_criteria = set(manifest.get("successCriteria", []))
    for identifier in sorted(spec_requirements - manifest_requirements):
        errors.append(f"{relative}: requirement is absent from architecture: {identifier}")
    for identifier in sorted(manifest_requirements - spec_requirements):
        errors.append(f"{relative}: unknown architecture requirement: {identifier}")
    for identifier in sorted(spec_criteria - manifest_criteria):
        errors.append(f"{relative}: success criterion is absent from architecture: {identifier}")
    for identifier in sorted(manifest_criteria - spec_criteria):
        errors.append(f"{relative}: unknown architecture success criterion: {identifier}")

    for identifier in sorted(spec_requirements | spec_criteria):
        if identifier not in tasks_text:
            errors.append(f"{feature.root}/tasks.md: identifier has no task trace: {identifier}")
    for identifier in sorted(set(FR_ID.findall(tasks_text)) - spec_requirements):
        errors.append(f"{feature.root}/tasks.md: unknown requirement reference: {identifier}")
    for identifier in sorted(set(SC_ID.findall(tasks_text)) - spec_criteria):
        errors.append(f"{feature.root}/tasks.md: unknown success criterion reference: {identifier}")

    for document in (feature.root / "spec.md", feature.root / "plan.md", feature.root / "tasks.md"):
        text = _read_text(root, document, errors)
        if text:
            match = PLACEHOLDER.search(text)
            if match:
                errors.append(f"{document}: unresolved placeholder: {match.group(0)}")


def _check_cli(root: Path, feature: FeatureLayout, errors: list[str]) -> None:
    relative = feature.contract_root / "cli.yaml"
    manifest = _load_yaml(root, relative, errors)
    schema_path = PurePosixPath(".specify/schemas/cli-v1.json")
    schema = _load_json(root, schema_path, errors)
    references_safe = _check_local_references(root, schema_path, schema, errors)
    schema_errors, validator = _schema_errors(schema, relative=schema_path)
    errors.extend(schema_errors)
    if not isinstance(manifest, dict) or validator is None or not references_safe:
        if manifest is not None and not isinstance(manifest, dict):
            errors.append(f"{relative}: CLI manifest root must be a mapping")
        return
    for error in sorted(validator.iter_errors(manifest), key=lambda item: list(item.path)):
        errors.append(f"{relative}: {_validation_message(error)}")

    contract = manifest.get("contract", {})
    if isinstance(contract, dict):
        if contract.get("id") != feature.cli_id:
            errors.append(f"{relative}: contract.id must be {feature.cli_id!r}")
        if contract.get("version") != feature.cli_version:
            errors.append(f"{relative}: contract.version must be {feature.cli_version!r}")

    commands = manifest.get("commands", [])
    names = [command.get("name") for command in commands if isinstance(command, dict)]
    for name in sorted(feature.required_cli_commands - set(names)):
        errors.append(f"{relative}: required CLI command is missing: {name}")
    duplicates = sorted({name for name in names if names.count(name) > 1})
    for name in duplicates:
        errors.append(f"{relative}: duplicate CLI command: {name}")
    for command in commands:
        if isinstance(command, dict) and "0" not in command.get("exitCodes", {}):
            errors.append(f"{relative}: {command.get('name')} has no zero exit-code contract")


def _check_http(root: Path, feature: FeatureLayout, errors: list[str]) -> None:
    relative = feature.contract_root / "http.yaml"
    document = _load_yaml(root, relative, errors)
    if document is None:
        return
    references_safe = _check_local_references(root, relative, document, errors)
    if references_safe:
        try:
            validate_openapi(document, base_uri=(root / relative).as_uri())
        except Exception as exc:
            errors.append(f"{relative}: invalid OpenAPI 3.1 contract: {exc}")
    if not isinstance(document, dict):
        errors.append(f"{relative}: OpenAPI root must be a mapping")
        return
    if not references_safe:
        return

    try:
        create_schema = document["components"]["schemas"][feature.http_create_schema]
        examples = document["components"]["examples"]
        valid_example = examples[feature.http_valid_example]["value"]
        invalid_example = examples[feature.http_invalid_example]["value"]
    except (KeyError, TypeError) as exc:
        errors.append(
            f"{relative}: required {feature.http_create_schema} schema or example is missing: {exc}"
        )
        return
    schema_errors, validator = _schema_errors(create_schema, relative)
    errors.extend(schema_errors)
    if validator is None:
        return
    resources = []
    for name in feature.json_contracts:
        contract_path = feature.contract_root / name
        contents = _load_json(root, contract_path, errors)
        if not isinstance(contents, dict):
            continue
        try:
            resource = Resource.from_contents(contents)
        except Exception as exc:
            errors.append(f"{contract_path}: cannot create reference resource: {exc}")
            continue
        resources.append(((root / contract_path).as_uri(), resource))
        contract_id = contents.get("$id")
        if isinstance(contract_id, str):
            resources.append((contract_id, resource))
    validation_schema = dict(create_schema)
    validation_schema["$id"] = (root / relative).as_uri()
    registry = Registry().with_resources(resources)
    validator = jsonschema.Draft202012Validator(
        validation_schema,
        registry=registry,
        format_checker=jsonschema.Draft202012Validator.FORMAT_CHECKER,
    )
    try:
        if not validator.is_valid(valid_example):
            errors.append(
                f"{relative}: valid HTTP {feature.http_valid_example} example failed its schema"
            )
        if validator.is_valid(invalid_example):
            errors.append(
                f"{relative}: invalid HTTP {feature.http_invalid_example} example was accepted"
            )
    except Exception as exc:
        errors.append(f"{relative}: HTTP example reference resolution failed: {exc}")


def validate_repository(root: Path | str) -> list[str]:
    """Return every validation error without modifying the supplied repository."""

    repository = Path(root).resolve()
    errors: list[str] = []
    if not repository.is_dir():
        return [f"{repository}: repository root is not a directory"]
    _check_required_files(repository, errors)
    _check_init_and_extension_config(repository, errors)
    _check_constitution(repository, errors)
    for feature in FEATURES:
        _check_json_contracts(repository, feature, errors)
        _check_architecture(repository, feature, errors)
        _check_cli(repository, feature, errors)
        _check_http(repository, feature, errors)
    return errors


def main(argv: Iterable[str] | None = None) -> int:
    default_root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=default_root, help="repository root to validate")
    arguments = parser.parse_args(argv)
    errors = validate_repository(arguments.root)
    if errors:
        print(f"SDD validation failed with {len(errors)} error(s):", file=sys.stderr)
        for error in errors:
            print(f"- {error}", file=sys.stderr)
        return 1
    feature_summary = ", ".join(
        f"{feature.name}: {len(feature.required_contracts)}" for feature in FEATURES
    )
    print(
        "SDD validation passed: "
        f"{len(REQUIRED_CONTRACTS)} contracts across {len(FEATURES)} features "
        f"({feature_summary}); architecture, required artifacts, and FR/SC traceability."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
