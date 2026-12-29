from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[1]


class MigrationPackagingTests(unittest.TestCase):
    def test_packaged_migration_matches_canonical_migration(self):
        canonical = (ROOT / "migrations" / "0001_initial.sql").read_bytes()
        packaged = (ROOT / "crates" / "storage" / "src" / "initial_migration.sql").read_bytes()
        self.assertEqual(packaged, canonical)


if __name__ == "__main__":
    unittest.main()
