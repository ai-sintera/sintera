from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[1]


class MigrationPackagingTests(unittest.TestCase):
    def test_packaged_migration_matches_canonical_migration(self):
        for canonical_name, packaged_name in (
            ("0001_initial.sql", "initial_migration.sql"),
            ("0002_skills.sql", "skill_migration.sql"),
        ):
            with self.subTest(migration=canonical_name):
                canonical = (ROOT / "migrations" / canonical_name).read_bytes()
                packaged = (ROOT / "crates" / "storage" / "src" / packaged_name).read_bytes()
                self.assertEqual(packaged, canonical)


if __name__ == "__main__":
    unittest.main()
