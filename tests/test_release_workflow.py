"""Regression tests for reproducible, fail-closed releases (FR-020/FR-021, SC-010)."""

from __future__ import annotations

import importlib.util
import io
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

import yaml


ROOT = Path(__file__).resolve().parents[1]
WORKFLOW_PATH = ROOT / ".github" / "workflows" / "release.yml"
CI_WORKFLOW_PATH = ROOT / ".github" / "workflows" / "ci.yml"
DOCS_PATH = ROOT / "docs" / "release.md"
SCRIPT_PATH = ROOT / "scripts" / "release.py"

CHECKOUT = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"
GITHUB_SCRIPT = "actions/github-script@3a2844b7e9c422d3c10d287c895573f7108da1b3"
RUST_CACHE = "Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0"


def load_release_module():
    spec = importlib.util.spec_from_file_location("sintera_release", SCRIPT_PATH)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


class ReleaseWorkflowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        # The test-first run intentionally raises FileNotFoundError before T003 implementation.
        cls.workflow_text = WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.workflow = yaml.safe_load(cls.workflow_text)
        cls.jobs = cls.workflow["jobs"]
        cls.ci_text = CI_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.ci = yaml.safe_load(cls.ci_text)

    def steps(self, job: str) -> list[dict]:
        return self.jobs[job]["steps"]

    def step_with_id(self, job: str, step_id: str) -> dict:
        return next(step for step in self.steps(job) if step.get("id") == step_id)

    def test_release_reuses_required_quality_checks(self) -> None:
        triggers = self.workflow.get("on", self.workflow.get(True))
        self.assertEqual(["v*"], triggers["push"]["tags"])
        self.assertNotIn("pull_request_target", self.workflow_text)
        self.assertEqual({"contents": "read"}, self.workflow["permissions"])
        self.assertEqual("release-${{ github.ref_name }}", self.workflow["concurrency"]["group"])
        self.assertIs(self.workflow["concurrency"]["cancel-in-progress"], False)

        ci_triggers = self.ci.get("on", self.ci.get(True))
        self.assertIn("workflow_call", ci_triggers)
        quality = self.jobs["quality"]
        self.assertEqual("./.github/workflows/ci.yml", quality["uses"])
        self.assertEqual({"contents": "read", "checks": "write"}, quality["permissions"])
        self.assertEqual(["quality"], self.jobs["release"]["needs"])
        self.assertEqual({"contents": "write"}, self.jobs["release"]["permissions"])

    def test_actions_toolchain_and_checkout_are_pinned(self) -> None:
        used = {
            step["uses"]
            for job in self.jobs.values()
            for step in job.get("steps", [])
            if "uses" in step
        }
        self.assertEqual({CHECKOUT, GITHUB_SCRIPT, RUST_CACHE}, used)
        for action in used:
            self.assertRegex(action, r"@[0-9a-f]{40}$")

        release = self.jobs["release"]
        self.assertEqual("ubuntu-24.04", release["runs-on"])
        self.assertLessEqual(release["timeout-minutes"], 30)
        checkout = next(step for step in self.steps("release") if step.get("uses") == CHECKOUT)
        self.assertIs(checkout["with"]["persist-credentials"], False)
        self.assertEqual(0, checkout["with"]["fetch-depth"])
        cache = next(step for step in self.steps("release") if step.get("uses") == RUST_CACHE)
        self.assertEqual("false", cache["with"]["cache-targets"])
        self.assertEqual("true", cache["with"]["cache-workspace-crates"])
        self.assertEqual("false", cache["with"]["cache-on-failure"])

        commands = "\n".join(step.get("run", "") for step in self.steps("release"))
        self.assertIn("rustup toolchain install 1.101.0", commands)
        self.assertIn("--profile minimal", commands)

    def test_reproducibility_and_failed_gate_precede_all_publication(self) -> None:
        expected_order = [
            "metadata",
            "package",
            "rehearse",
            "gate_failure",
            "registry_preflight",
            "draft",
            "crates",
            "finalize",
        ]
        identified = [step.get("id") for step in self.steps("release") if step.get("id")]
        positions = [identified.index(item) for item in expected_order]
        self.assertEqual(sorted(positions), positions)

        package = self.step_with_id("release", "package")
        self.assertEqual("cargo publish --workspace --dry-run --locked", package["run"])
        rehearse = self.step_with_id("release", "rehearse")
        self.assertIn("scripts/release.py rehearse", rehearse["run"])
        self.assertIn('${{ steps.metadata.outputs.source_revision }}', rehearse["run"])
        gate = self.step_with_id("release", "gate_failure")
        self.assertEqual("${{ steps.metadata.outputs.gate_failure == 'true' }}", gate["if"])
        self.assertIn("exit 1", gate["run"])

        for step_id in ("registry_preflight", "draft", "crates", "finalize"):
            step = self.step_with_id("release", step_id)
            self.assertEqual("${{ steps.metadata.outputs.rehearsal == 'false' }}", step["if"])

    def test_draft_then_crates_then_public_release_order(self) -> None:
        draft = self.step_with_id("release", "draft")
        self.assertEqual(GITHUB_SCRIPT, draft["uses"])
        script = draft["with"]["script"]
        for required in (
            "github.rest.repos.getReleaseByTag",
            "github.rest.repos.createRelease",
            "draft: true",
            "target_commitish: process.env.SOURCE_REVISION",
            "github.rest.repos.uploadReleaseAsset",
            "core.setOutput('release_id'",
            "assets.sort()",
        ):
            self.assertIn(required, script)
        self.assertNotIn("draft: false", script)

        crates = self.step_with_id("release", "crates")
        self.assertEqual(
            "cargo publish --workspace --locked --no-verify",
            crates["run"],
        )
        self.assertEqual("${{ secrets.CARGO_REGISTRY_TOKEN }}", crates["env"]["CARGO_REGISTRY_TOKEN"])
        preflight = self.step_with_id("release", "registry_preflight")
        self.assertEqual("${{ secrets.CARGO_REGISTRY_TOKEN }}", preflight["env"]["CARGO_REGISTRY_TOKEN"])
        self.assertIn('test -n "${CARGO_REGISTRY_TOKEN:-}"', preflight["run"])

        finalize = self.step_with_id("release", "finalize")
        self.assertEqual(GITHUB_SCRIPT, finalize["uses"])
        self.assertIn("github.rest.repos.updateRelease", finalize["with"]["script"])
        self.assertIn("draft: false", finalize["with"]["script"])
        self.assertIn("steps.draft.outputs.release_id", finalize["with"]["script"])

    def test_registry_secret_is_absent_from_checks_build_and_rehearsal(self) -> None:
        for job_name, job in self.jobs.items():
            for step in job.get("steps", []):
                rendered = yaml.safe_dump(step)
                if "secrets.CARGO_REGISTRY_TOKEN" in rendered:
                    self.assertEqual("release", job_name)
                    self.assertIn(step.get("id"), {"registry_preflight", "crates"})
                    self.assertIn("rehearsal == 'false'", step["if"])
        self.assertNotIn("secrets.", yaml.safe_dump(self.jobs["quality"]))
        self.assertNotIn("secrets.", self.step_with_id("release", "rehearse").get("run", ""))

    def test_pr_test_report_is_not_run_for_workflow_call(self) -> None:
        rust_steps = self.ci["jobs"]["rust"]["steps"]
        publish = next(step for step in rust_steps if step.get("id") == "publish_test_check")
        self.assertIn("github.event_name == 'pull_request'", publish["if"])
        self.assertIn("always()", publish["if"])

    def test_documentation_covers_rehearsal_production_and_rollback(self) -> None:
        documentation = DOCS_PATH.read_text(encoding="utf-8")
        for required in (
            "x86_64-unknown-linux-gnu",
            "-rehearsal.",
            ".gate-failure",
            "CARGO_REGISTRY_TOKEN",
            "SHA256SUMS",
            "SOURCE_REVISION",
            "cargo publish --workspace --dry-run --locked",
            "cargo yank",
            "previous",
            "draft",
            "origin/main",
        ):
            self.assertIn(required, documentation)


class ReleaseHelperTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.release = load_release_module()

    def test_tag_parser_distinguishes_production_and_rehearsal(self) -> None:
        production = self.release.parse_tag("v0.1.0", "0.1.0")
        self.assertFalse(production.rehearsal)
        self.assertFalse(production.gate_failure)
        rehearsal = self.release.parse_tag("v0.1.0-rehearsal.7", "0.1.0")
        self.assertTrue(rehearsal.rehearsal)
        self.assertFalse(rehearsal.gate_failure)
        failed = self.release.parse_tag("v0.1.0-rehearsal.8.gate-failure", "0.1.0")
        self.assertTrue(failed.rehearsal)
        self.assertTrue(failed.gate_failure)

    def test_tag_parser_rejects_version_drift_and_unsafe_suffixes(self) -> None:
        invalid = (
            "0.1.0",
            "v0.1.1",
            "v0.1.0-rc.1",
            "v0.1.0-rehearsal.0",
            "v0.1.0-rehearsal.-1",
            "v0.1.0-rehearsal.1.gate-failure.extra",
            "v0.1.0;reboot",
        )
        for tag in invalid:
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                self.release.parse_tag(tag, "0.1.0")

    def test_changelog_requires_one_dated_nonempty_version_section(self) -> None:
        changelog = """# Changelog

## [0.1.0] - 2026-12-27

### Added

- Reproducible release artifacts.

## [0.0.1] - 2026-12-26

- Initial boundary.
"""
        notes = self.release.extract_changelog(changelog, "0.1.0")
        self.assertIn("Reproducible release artifacts.", notes)
        self.assertNotIn("Initial boundary.", notes)
        for invalid in (
            "2026-13-27",
            "not-a-date",
        ):
            with self.subTest(date=invalid), self.assertRaises(ValueError):
                self.release.extract_changelog(
                    f"## [0.1.0] - {invalid}\n\n- Notes.\n",
                    "0.1.0",
                )
        with self.assertRaises(ValueError):
            self.release.extract_changelog("## [0.1.0] - 2026-12-27\n", "0.1.0")
        with self.assertRaises(ValueError):
            self.release.extract_changelog(changelog + "\n## [0.1.0] - 2026-12-27\n\n- Duplicate.\n", "0.1.0")

    def test_archive_and_checksums_are_deterministic(self) -> None:
        first = self.release.archive_bytes(
            binary=b"deterministic binary\n",
            license_text=b"MIT\n",
            prefix="sintera-v0.1.0-x86_64-unknown-linux-gnu",
            epoch=1_700_000_000,
        )
        second = self.release.archive_bytes(
            binary=b"deterministic binary\n",
            license_text=b"MIT\n",
            prefix="sintera-v0.1.0-x86_64-unknown-linux-gnu",
            epoch=1_700_000_000,
        )
        self.assertEqual(first, second)
        self.assertTrue(first.startswith(b"\x1f\x8b"))
        self.assertEqual(1_700_000_000, int.from_bytes(first[4:8], "little"))

        with tarfile.open(fileobj=io.BytesIO(first), mode="r:gz") as archive:
            members = archive.getmembers()
            self.assertEqual(
                [
                    "sintera-v0.1.0-x86_64-unknown-linux-gnu/LICENSE",
                    "sintera-v0.1.0-x86_64-unknown-linux-gnu/sintera",
                ],
                [member.name for member in members],
            )
            for member in members:
                self.assertEqual(0, member.uid)
                self.assertEqual(0, member.gid)
                self.assertEqual(1_700_000_000, member.mtime)
            self.assertEqual(0o755, members[1].mode)

        manifest = self.release.checksum_manifest({"z": b"last", "a": b"first"})
        self.assertEqual(
            "a7937b64b8caa58f03721bb6bacf5c78cb235febe0e70b1b84cd99541461a08e  a\n"
            "3547cb112ac4489af2310c0626cdba6f3097a2ad5a3b42ddd3b59c76c7a079a3  z\n",
            manifest,
        )

    def test_release_notes_identify_source_target_and_hashes(self) -> None:
        notes = self.release.render_release_notes(
            changelog="### Added\n\n- Initial CLI.",
            source="a" * 40,
            target="x86_64-unknown-linux-gnu",
            binary_sha256="b" * 64,
            archive_sha256="c" * 64,
        )
        for value in ("Initial CLI.", "a" * 40, "x86_64-unknown-linux-gnu", "b" * 64, "c" * 64):
            self.assertIn(value, notes)
        self.assertIn("deterministic local execution", notes)
        self.assertIn("production model-quality claims remain outside", notes)
        self.assertNotIn("compile-only", notes)

    def test_different_rebuilds_fail_before_checksum_publication(self) -> None:
        plan = self.release.ReleasePlan(
            identity=self.release.TagIdentity("v0.1.0-rehearsal.1", "0.1.0", True, False),
            source="a" * 40,
            package="sintera-cli",
            binary="sintera",
            target="x86_64-unknown-linux-gnu",
            epoch=1_700_000_000,
            changelog="### Added\n\n- Initial CLI.",
        )
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "release"
            with mock.patch.object(self.release, "cargo_build", side_effect=[b"first", b"second"]):
                with self.assertRaisesRegex(RuntimeError, "not reproducible"):
                    self.release.rehearse_release(plan, output)
            self.assertFalse((output / "SHA256SUMS").exists())
            self.assertFalse((output / "SOURCE_REVISION").exists())


if __name__ == "__main__":
    unittest.main()
