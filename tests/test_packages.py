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
        return subprocess.run([sys.executable, REPO / "tools/fleon.py", *args, self.manifest],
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
