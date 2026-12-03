import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


REPO = Path(__file__).resolve().parents[1]


class Packages(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "pkg"
        shutil.copytree(REPO / "tests/language/project", self.root)
        self.manifest = self.root / "Fleon.toml"

    def cli(self, *args):
        return subprocess.run([sys.executable, REPO / "tools/fleon.py", "--compiler",
                               REPO / "target/release/fleonc", *args, self.manifest],
                              capture_output=True, text=True)

    def test_deterministic_lock_and_drift(self):
        self.assertEqual(self.cli("lock").returncode, 0)
        lock = self.root / "Fleon.lock"
        original = lock.read_bytes()
        self.assertEqual(self.cli("lock").returncode, 0)
        self.assertEqual(original, lock.read_bytes())
        (self.root / "math/math.fl").write_text("fn double(x) { return 0 }")
        self.assertIn("differ", self.cli("build", "--locked").stderr)

    def test_import_escape(self):
        (self.root / "main.fl").write_text('import \t"../outside.fl"\nfn main() {}')
        self.assertIn("outside package", self.cli("lock").stderr)

    def test_dependency_escape(self):
        with self.manifest.open("a") as f:
            f.write('outside = ".."\n')
        self.assertIn("outside package", self.cli("lock").stderr)

    def test_versioned_transitive_dependencies_and_cycles(self):
        math = self.root / "math/Fleon.toml"
        math.write_text('[package]\nname = "math"\nversion = "1.2.3"\nentry = "math.fl"\n')
        self.manifest.write_text('[package]\nname = "answer"\nversion = "0.1.0"\nentry = "main.fl"\n'
                                 '[dependencies]\nmath = { path = "math", version = "=1.2.3" }\n')
        locked = self.cli("lock")
        self.assertEqual(locked.returncode, 0, locked.stderr)
        built = self.cli("build", "--locked")
        self.assertEqual(built.returncode, 0, built.stderr)
        self.manifest.write_text(self.manifest.read_text().replace("1.2.3", "1.2.4"))
        self.assertIn("version mismatch", self.cli("lock").stderr)
        self.manifest.write_text(self.manifest.read_text().replace("1.2.4", "1.2.3"))
        with math.open("a") as file:
            file.write('[dependencies]\nroot = { path = "..", version = "0.1.0" }\n')
        self.assertIn("dependency cycle", self.cli("lock").stderr)

    @unittest.skipUnless(os.name == "posix", "requires unprivileged symlinks")
    def test_symlink_guards(self):
        for name, command in [("Fleon.lock", "lock"), ("target", "build"), ("link.fl", "lock")]:
            with self.subTest(name=name):
                link = self.root / name
                link.symlink_to(self.root.parent / "absent")
                run = self.cli(command)
                self.assertNotEqual(run.returncode, 0)
                self.assertFalse(link.resolve().exists())
                link.unlink()


if __name__ == "__main__":
    unittest.main()
