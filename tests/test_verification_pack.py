import hashlib
import json
from pathlib import Path
import unittest

import jsonschema


ROOT = Path(__file__).resolve().parents[1]
CANONICAL_PACK = ROOT / "verification-packs" / "fixture-checks.json"
PACKAGED_PACK = ROOT / "crates" / "evaluator" / "src" / "fixture_pack.json"
CHECK_SOURCE = ROOT / "crates" / "evaluator" / "src" / "fixture_check.rs"


class VerificationPackTests(unittest.TestCase):
    def test_packaged_manifest_matches_canonical_source(self) -> None:
        self.assertEqual(CANONICAL_PACK.read_bytes(), PACKAGED_PACK.read_bytes())

    def test_fixture_pack_schema_and_content_hash(self) -> None:
        manifest = json.loads(CANONICAL_PACK.read_text(encoding="utf-8"))
        schema = json.loads(
            (ROOT / "specs/001-mvp/contracts/evaluator-pack.v1.json").read_text(
                encoding="utf-8"
            )
        )
        jsonschema.Draft202012Validator(schema).validate(manifest)
        self.assertEqual(["internal:fixture-candidate-v1"], manifest["command"])
        self.assertEqual(["evidence.json"], manifest["evidence_files"])

        without_hash = dict(manifest)
        supplied_hash = without_hash.pop("content_hash")
        canonical = json.dumps(
            without_hash, sort_keys=True, separators=(",", ":"), ensure_ascii=False
        ).encode("utf-8")
        expected = hashlib.sha256(canonical + b"\0" + CHECK_SOURCE.read_bytes()).hexdigest()
        self.assertEqual(expected, supplied_hash)


if __name__ == "__main__":
    unittest.main()
