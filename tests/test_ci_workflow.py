"""Regression tests for the required pull request workflow (FR-020)."""

from __future__ import annotations

import itertools
import os
from pathlib import Path
import subprocess
import unittest

import yaml


ROOT = Path(__file__).resolve().parents[1]
WORKFLOW_PATH = ROOT / ".github" / "workflows" / "ci.yml"
DOCS_PATH = ROOT / "docs" / "ci.md"

CHECKOUT = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"
GITHUB_SCRIPT = "actions/github-script@3a2844b7e9c422d3c10d287c895573f7108da1b3"
SETUP_UV = "astral-sh/setup-uv@36300bab3f61b84e19f32b6bd26b7897f3c7e951"
RUST_CACHE = "Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0"


class PullRequestWorkflowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        # The test-first run intentionally raises FileNotFoundError before T002 implementation.
        cls.workflow_text = WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.workflow = yaml.safe_load(cls.workflow_text)
        cls.jobs = cls.workflow["jobs"]

    def steps(self, job: str) -> list[dict]:
        return self.jobs[job]["steps"]

    def step_with_id(self, job: str, step_id: str) -> dict:
        return next(step for step in self.steps(job) if step.get("id") == step_id)

    def test_pull_request_trigger_and_least_privilege(self) -> None:
        # PyYAML's YAML 1.1 SafeLoader decodes an unquoted `on` key as boolean True.
        triggers = self.workflow.get("on", self.workflow.get(True))
        self.assertEqual(
            {"opened", "synchronize", "reopened", "ready_for_review"},
            set(triggers["pull_request"]["types"]),
        )
        self.assertEqual({"contents": "read"}, self.workflow["permissions"])
        self.assertEqual("write", self.jobs["rust"]["permissions"]["checks"])
        self.assertNotIn("pull_request_target", self.workflow_text)
        self.assertNotIn("${{ secrets.", self.workflow_text)
        self.assertTrue(self.workflow["concurrency"]["cancel-in-progress"])
        self.assertIn("github.event.pull_request.number", self.workflow["concurrency"]["group"])

        for job in ("rust", "sdd"):
            self.assertEqual("ubuntu-24.04", self.jobs[job]["runs-on"])
            self.assertLessEqual(self.jobs[job]["timeout-minutes"], 30)
            checkout = next(step for step in self.steps(job) if step.get("uses") == CHECKOUT)
            self.assertIs(checkout["with"]["persist-credentials"], False)

    def test_all_actions_use_reviewed_immutable_commits(self) -> None:
        used = {
            step["uses"]
            for job in self.jobs.values()
            for step in job.get("steps", [])
            if "uses" in step
        }
        self.assertEqual({CHECKOUT, GITHUB_SCRIPT, SETUP_UV, RUST_CACHE}, used)

    def test_rust_gates_use_locked_workspace_and_caches(self) -> None:
        commands = "\n".join(step.get("run", "") for step in self.steps("rust"))
        self.assertIn("rustup toolchain install 1.101.0", commands)
        self.assertIn("--component clippy,rustfmt", commands)
        self.assertIn("cargo fmt --all --check", commands)
        self.assertIn(
            "cargo clippy --workspace --all-targets --all-features --locked -- -D warnings",
            commands,
        )
        self.assertIn("cargo test --workspace --all-features --locked", commands)
        self.assertIn("set -o pipefail", commands)
        self.assertIn('tee "${RUNNER_TEMP}/cargo-test.log"', commands)

        cache = next(step for step in self.steps("rust") if step.get("uses") == RUST_CACHE)
        self.assertEqual("true", cache["with"]["cache-targets"])
        self.assertEqual("true", cache["with"]["cache-workspace-crates"])
        self.assertEqual("false", cache["with"]["cache-on-failure"])
        self.assertEqual("false", cache["with"]["cache-bin"])

        test_step = self.step_with_id("rust", "cargo_test")
        self.assertIs(test_step["continue-on-error"], True)

    def test_generated_runtime_contracts_are_validated_in_rust_job(self) -> None:
        commands = "\n".join(step.get("run", "") for step in self.steps("rust"))
        self.assertIn("cargo build -p sintera-cli --locked", commands)
        self.assertIn("bubblewrap=0.9.0-1build1", commands)
        self.assertIn("bwrap --version | grep -Fx 'bubblewrap 0.9.0'", commands)
        self.assertIn(
            "cargo build -p sintera-skills --bin sintera-skillopt-experiment-fixture --locked",
            commands,
        )
        self.assertIn(
            "uv run --frozen --group sdd python -I scripts/validate_local_execution.py "
            "--binary target/debug/sintera",
            commands,
        )
        self.assertIn(
            "uv run --frozen --group sdd python -I scripts/validate_verification.py "
            "--binary target/debug/sintera",
            commands,
        )
        self.assertIn(
            "uv run --frozen --group sdd python -I scripts/validate_skillopt.py "
            "--binary target/debug/sintera --fixture-binary target/debug/sintera-skillopt-experiment-fixture",
            commands,
        )
        setup = next(step for step in self.steps("rust") if step.get("uses") == SETUP_UV)
        self.assertEqual("0.13.15", setup["with"]["version"])
        self.assertEqual("3.11.14", setup["with"]["python-version"])

    def test_test_results_check_and_failure_propagation(self) -> None:
        publish = self.step_with_id("rust", "publish_test_check")
        self.assertEqual(GITHUB_SCRIPT, publish["uses"])
        self.assertIn("always()", publish["if"])
        self.assertEqual("${{ steps.cargo_test.outcome }}", publish["env"]["TEST_OUTCOME"])
        script = publish["with"]["script"]
        for required in (
            "github.rest.checks.create",
            "Workspace test results",
            "pullRequest = context.payload.pull_request",
            "head_sha: pullRequest.head.sha",
            "pullRequest.head.repo.full_name",
            "log.slice(-60000)",
        ):
            self.assertIn(required, script)

        propagate = self.step_with_id("rust", "propagate_test_result")
        self.assertIn("steps.cargo_test.outcome", propagate["if"])
        self.assertEqual("exit 1", propagate["run"])

    def test_sdd_gates_use_locked_and_cached_tooling(self) -> None:
        setup = next(step for step in self.steps("sdd") if step.get("uses") == SETUP_UV)
        self.assertEqual("0.13.15", setup["with"]["version"])
        self.assertEqual("3.11.14", setup["with"]["python-version"])
        self.assertEqual("true", setup["with"]["require-checksums"])
        self.assertEqual(
            "0bfe1e1319fcf977189b2cae1e39de6525f9412714a580b5c6d209d03e7dceab",
            setup["with"]["checksum"],
        )
        self.assertEqual("true", setup["with"]["enable-cache"])
        self.assertEqual("uv.lock", setup["with"]["cache-dependency-glob"])

        commands = "\n".join(step.get("run", "") for step in self.steps("sdd"))
        self.assertIn("uv lock --check", commands)
        self.assertIn("./scripts/validate-sdd", commands)
        self.assertIn(
            "uv run --frozen --group sdd python -I -m unittest discover -s tests -v",
            commands,
        )

    def test_aggregate_check_fails_closed_for_every_result_combination(self) -> None:
        aggregate = self.jobs["required"]
        self.assertEqual("Required PR checks", aggregate["name"])
        self.assertEqual({"rust", "sdd"}, set(aggregate["needs"]))
        self.assertEqual("always()", aggregate["if"])
        self.assertEqual("ubuntu-24.04", aggregate["runs-on"])
        script = aggregate["steps"][0]["run"]

        results = ("success", "failure", "cancelled", "skipped")
        for rust_result, sdd_result in itertools.product(results, repeat=2):
            with self.subTest(rust=rust_result, sdd=sdd_result):
                completed = subprocess.run(
                    ["bash", "-c", script],
                    check=False,
                    env={
                        **os.environ,
                        "RUST_RESULT": rust_result,
                        "SDD_RESULT": sdd_result,
                    },
                    capture_output=True,
                    text=True,
                )
                expected = 0 if rust_result == sdd_result == "success" else 1
                self.assertEqual(expected, completed.returncode, completed.stdout + completed.stderr)

    def test_documentation_names_required_context_and_local_commands(self) -> None:
        documentation = DOCS_PATH.read_text(encoding="utf-8")
        self.assertIn("Required PR checks", documentation)
        self.assertIn("Workspace test results", documentation)
        self.assertIn("cargo clippy --workspace --all-targets --all-features --locked", documentation)
        self.assertIn("cargo test --workspace --all-features --locked", documentation)
        self.assertIn("./scripts/validate-sdd", documentation)
        self.assertIn("scripts/validate_skillopt.py", documentation)
        self.assertIn("provider credentials", documentation)


if __name__ == "__main__":
    unittest.main()
