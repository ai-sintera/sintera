import copy
import importlib.util
import json
from pathlib import Path
import shutil
import tempfile
import unittest

import yaml


ROOT = Path(__file__).resolve().parents[1]
MODULE_PATH = ROOT / "scripts" / "validate_sdd.py"
SPEC = importlib.util.spec_from_file_location("sintera_validate_sdd", MODULE_PATH)
if SPEC is None or SPEC.loader is None:
    raise ImportError(f"Cannot load validator: {MODULE_PATH}")
validate_sdd = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(validate_sdd)


class ValidateSddTests(unittest.TestCase):
    def make_checkout(self, destination: Path) -> Path:
        checkout = destination / "checkout"
        checkout.mkdir()
        for directory in (".claude", ".specify", "docs", "scripts", "specs"):
            shutil.copytree(ROOT / directory, checkout / directory)
        for filename in (".gitignore", "LICENSE", "README.md", "pyproject.toml", "uv.lock"):
            shutil.copy2(ROOT / filename, checkout / filename)
        return checkout

    def assert_validation_error(self, checkout: Path, *fragments: str) -> None:
        errors = validate_sdd.validate_repository(checkout)
        self.assertTrue(errors, "Expected validation to fail, but it passed")
        rendered = "\n".join(errors)
        for fragment in fragments:
            self.assertIn(fragment, rendered)

    def test_actual_checkout_is_valid(self) -> None:
        self.assertEqual([], validate_sdd.validate_repository(ROOT))

    def test_complete_temporary_checkout_is_valid(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            self.assertEqual([], validate_sdd.validate_repository(checkout))

    def test_missing_required_artifact_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            (checkout / "specs/001-mvp/spec.md").unlink()
            self.assert_validation_error(checkout, "specs/001-mvp/spec.md", "missing")

    def test_missing_constitution_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            (checkout / ".specify/memory/constitution.md").unlink()
            self.assert_validation_error(checkout, "constitution.md", "missing")

    def test_missing_contract_schema_fails(self) -> None:
        for contract in (
            "run.v1.json",
            "provider-request.v1.json",
            "provider-response.v1.json",
            "evidence-bundle.v1.json",
        ):
            with self.subTest(contract=contract), tempfile.TemporaryDirectory() as directory:
                checkout = self.make_checkout(Path(directory))
                (checkout / "specs/001-mvp/contracts" / contract).unlink()
                self.assert_validation_error(checkout, contract, "missing")

    def test_t020_execute_command_and_adr_are_required(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/contracts/cli.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["commands"] = [c for c in manifest["commands"] if c["name"] != "execute"]
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "cli.yaml", "execute")

        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            (checkout / "specs/001-mvp/decisions/ADR-002.md").unlink()
            self.assert_validation_error(checkout, "ADR-002.md", "missing")

    def test_t030_evidence_contract_and_adr_are_required(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            (checkout / "specs/001-mvp/decisions/ADR-003.md").unlink()
            self.assert_validation_error(checkout, "ADR-003.md", "missing")

    def test_t040_skillopt_contracts_and_adr_are_required(self) -> None:
        for relative in (
            "specs/001-mvp/contracts/skill-benchmark.v1.json",
            "specs/001-mvp/contracts/skillopt-evidence.v1.json",
            "specs/001-mvp/decisions/ADR-004.md",
        ):
            with self.subTest(relative=relative), tempfile.TemporaryDirectory() as directory:
                checkout = self.make_checkout(Path(directory))
                (checkout / relative).unlink()
                self.assert_validation_error(checkout, relative, "missing")

    def test_invalid_contract_schema_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/contracts/run.v1.json"
            schema = json.loads(path.read_text(encoding="utf-8"))
            schema["type"] = "not-a-json-schema-type"
            path.write_text(json.dumps(schema), encoding="utf-8")
            self.assert_validation_error(checkout, "run.v1.json", "schema")

    def test_rejected_valid_example_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/contracts/run.v1.json"
            schema = json.loads(path.read_text(encoding="utf-8"))
            schema["examples"] = [{}]
            path.write_text(json.dumps(schema), encoding="utf-8")
            self.assert_validation_error(checkout, "run.v1.json", "valid example")

    def test_accepted_invalid_example_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/contracts/run.v1.json"
            schema = json.loads(path.read_text(encoding="utf-8"))
            schema["x-sintera"]["invalidExamples"] = [copy.deepcopy(schema["examples"][0])]
            path.write_text(json.dumps(schema), encoding="utf-8")
            self.assert_validation_error(checkout, "run.v1.json", "invalid example")

    def test_unknown_architecture_import_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/architecture.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["modules"][2]["mayImport"].append("crates/undeclared/")
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "architecture.yaml", "crates/undeclared/")

    def test_architecture_requirement_drift_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/architecture.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["requirements"].remove("FR-001")
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "architecture.yaml", "FR-001")

    def test_cli_required_command_drift_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/contracts/cli.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["commands"] = [c for c in manifest["commands"] if c["name"] != "run"]
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "cli.yaml", "run")

    def test_accepted_invalid_http_example_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/contracts/http.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            examples = manifest["components"]["examples"]
            examples["InvalidCreateRun"]["value"] = copy.deepcopy(examples["CreateRun"]["value"])
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "http.yaml", "invalid")

    def test_duplicate_requirement_definition_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/spec.md"
            with path.open("a", encoding="utf-8") as stream:
                stream.write("\n- **FR-001**: Duplicate requirement definition.\n")
            self.assert_validation_error(checkout, "spec.md", "duplicate", "FR-001")

    def test_unknown_task_requirement_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/001-mvp/tasks.md"
            with path.open("a", encoding="utf-8") as stream:
                stream.write("\nUnknown reference: FR-999.\n")
            self.assert_validation_error(checkout, "tasks.md", "unknown", "FR-999")

    def test_symlink_artifact_outside_repository_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            temporary = Path(directory)
            checkout = self.make_checkout(temporary)
            path = checkout / "specs/001-mvp/spec.md"
            outside = temporary / "outside.md"
            shutil.copy2(path, outside)
            path.unlink()
            path.symlink_to(outside)
            self.assert_validation_error(checkout, "spec.md", "outside")
    def test_real_local_execution_artifacts_are_required(self) -> None:
        for relative in (
            "docs/architecture.md",
            "docs/roadmap.md",
            "specs/002-real-local-execution/spec.md",
            "specs/002-real-local-execution/threat-model.md",
            "specs/002-real-local-execution/evaluation-plan.md",
            "specs/002-real-local-execution/contracts/candidate-diff.v1.json",
            "specs/002-real-local-execution/contracts/candidate-lineage.v1.json",
            "specs/002-real-local-execution/decisions/ADR-006.md",
        ):
            with self.subTest(relative=relative), tempfile.TemporaryDirectory() as directory:
                checkout = self.make_checkout(Path(directory))
                (checkout / relative).unlink()
                self.assert_validation_error(checkout, relative, "missing")

    def test_real_local_execution_invalid_example_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/contracts/delivery-decision.v1.json"
            schema = json.loads(path.read_text(encoding="utf-8"))
            schema["x-sintera"]["invalidExamples"].append(copy.deepcopy(schema["examples"][1]))
            path.write_text(json.dumps(schema), encoding="utf-8")
            self.assert_validation_error(checkout, "delivery-decision.v1.json", "invalid example")

    def test_real_local_execution_architecture_drift_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/architecture.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["requirements"].remove("FR-032")
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "002-real-local-execution", "FR-032")

        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/architecture.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["contracts"] = [
                contract for contract in manifest["contracts"]
                if contract["id"] != "candidate-diff.v1"
            ]
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "candidate-diff.v1", "not declared")

    def test_real_local_execution_cli_contract_is_required(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/contracts/cli.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["commands"] = [
                command for command in manifest["commands"]
                if command["name"] != "candidate.accept"
            ]
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "cli.yaml", "candidate.accept")

        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/contracts/cli.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["contract"]["id"] = "cli.v1"
            manifest["contract"]["version"] = "1.0"
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "cli.yaml", "cli.v2")

    def test_real_local_execution_http_example_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/contracts/http.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            examples = manifest["components"]["examples"]
            examples["InvalidCreateRealRun"]["value"] = copy.deepcopy(
                examples["CreateRealRun"]["value"]
            )
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "http.yaml", "InvalidCreateRealRun")

    def test_real_local_execution_unknown_task_requirement_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/tasks.md"
            with path.open("a", encoding="utf-8") as stream:
                stream.write("\nUnknown real execution reference: FR-999.\n")
            self.assert_validation_error(checkout, "002-real-local-execution/tasks.md", "FR-999")
    def test_real_local_execution_schema_and_import_cycle_fail(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/contracts/model-request.v1.json"
            schema = json.loads(path.read_text(encoding="utf-8"))
            schema["type"] = "not-a-json-schema-type"
            path.write_text(json.dumps(schema), encoding="utf-8")
            self.assert_validation_error(checkout, "model-request.v1.json", "schema")

        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/architecture.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            domain = next(
                module for module in manifest["modules"]
                if module["path"] == "crates/domain/"
            )
            domain["mayImport"].append("crates/model-gateway/")
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(checkout, "002-real-local-execution", "cycle")

    def test_real_local_execution_valid_http_example_is_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            checkout = self.make_checkout(Path(directory))
            path = checkout / "specs/002-real-local-execution/contracts/http.yaml"
            manifest = yaml.safe_load(path.read_text(encoding="utf-8"))
            manifest["components"]["examples"]["CreateRealRun"]["value"] = {}
            path.write_text(yaml.safe_dump(manifest, sort_keys=False), encoding="utf-8")
            self.assert_validation_error(
                checkout, "http.yaml", "valid HTTP CreateRealRun", "failed"
            )


if __name__ == "__main__":
    unittest.main()
