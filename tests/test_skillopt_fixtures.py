import copy
import hashlib
import json
from pathlib import Path
import unittest

import jsonschema


ROOT = Path(__file__).resolve().parents[1]


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":")).encode()


def sha256(value):
    return hashlib.sha256(value).hexdigest()


class SkillOptFixtureTests(unittest.TestCase):
    def test_packaged_fixtures_match_review_sources(self):
        self.assertEqual(
            (ROOT / "benchmarks/skill-fixture.json").read_bytes(),
            (ROOT / "crates/skills/src/skill_benchmark.json").read_bytes(),
        )
        self.assertEqual(
            (ROOT / "benchmarks/skill-training-trajectory.json").read_bytes(),
            (ROOT / "crates/skillopt-adapter/src/training_trajectory.json").read_bytes(),
        )

    def test_trajectory_schema_and_hash_replay(self):
        trajectory_bytes = (ROOT / "benchmarks/skill-training-trajectory.json").read_bytes()
        trajectory = json.loads(trajectory_bytes)
        schema = json.loads((ROOT / "specs/001-mvp/contracts/trajectory.v1.json").read_text())
        jsonschema.Draft202012Validator(schema, format_checker=jsonschema.FormatChecker()).validate(trajectory)
        supplied = trajectory.pop("content_hash")
        self.assertEqual(sha256(canonical(trajectory)), supplied)
        self.assertNotIn(b"credential-canary-value", trajectory_bytes)

    def test_benchmark_schema_splits_evaluator_and_hash_replay(self):
        benchmark = json.loads((ROOT / "benchmarks/skill-fixture.json").read_text())
        schema = json.loads((ROOT / "specs/001-mvp/contracts/skill-benchmark.v1.json").read_text())
        validator = jsonschema.Draft202012Validator(schema, format_checker=jsonschema.FormatChecker())
        validator.validate(benchmark)
        missing_count = copy.deepcopy(benchmark)
        del missing_count["training"]["trajectory_count"]
        with self.assertRaises(jsonschema.ValidationError):
            validator.validate(missing_count)
        self.assertEqual(
            benchmark["training"]["manifest_hash"],
            sha256((ROOT / "benchmarks/skill-training-trajectory.json").read_bytes()),
        )
        self.assertEqual(benchmark["held_out"]["manifest_hash"], sha256(canonical(benchmark["held_out"]["cases"])))
        self.assertEqual(
            benchmark["evaluator"]["content_hash"],
            sha256((ROOT / "crates/domain/src/skill.rs").read_bytes()),
        )
        baseline_hash = sha256(b"Run checks.")
        self.assertEqual(benchmark["baseline_version_id"], f"fixture-skill-version-{baseline_hash[:16]}")
        supplied = benchmark.pop("content_hash")
        self.assertEqual(sha256(canonical(benchmark)), supplied)


if __name__ == "__main__":
    unittest.main()
