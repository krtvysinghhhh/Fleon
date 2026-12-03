import hashlib
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]


class Release(unittest.TestCase):
    def test_source_release_is_reproducible_and_buildable(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            outputs = [root / "one", root / "two"]
            for output in outputs:
                subprocess.run(["python3", ROOT / "release/build.py", "--output", output], check=True)
            names = sorted(path.name for path in outputs[0].iterdir())
            self.assertEqual(names, sorted(path.name for path in outputs[1].iterdir()))
            for name in names:
                self.assertEqual((outputs[0] / name).read_bytes(), (outputs[1] / name).read_bytes())
            sums = {}
            for line in (outputs[0] / "SHA256SUMS").read_text().splitlines():
                value, name = line.split("  ", 1)
                sums[name] = value
                self.assertEqual(hashlib.sha256((outputs[0] / name).read_bytes()).hexdigest(), value)
            archive = next(outputs[0].glob("*.tar.gz"))
            compressed = archive.read_bytes()
            self.assertEqual(compressed[:4], b"\x1f\x8b\x08\x00")
            self.assertEqual(compressed[4:8], b"\0\0\0\0")
            extract = root / "source"
            with tarfile.open(archive) as tar:
                members = tar.getmembers()
                self.assertTrue(all(m.uid == 0 and m.gid == 0 and not m.name.startswith("/") for m in members))
                tar.extractall(extract, filter="data")
            checkout = next(extract.iterdir())
            subprocess.run(["cargo", "build", "--release", "--locked"], cwd=checkout, check=True)
            compiler = checkout / "target/release/fleonc"
            run = subprocess.run([compiler, "eval", checkout / "examples/hello.fl"], capture_output=True, check=True)
            self.assertEqual(run.stdout, b"Hello from Fleon\n")


if __name__ == "__main__":
    unittest.main()
