from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
TOOL = ROOT / "tools/fleon.py"
COMPILER = ROOT / "target/release/fleonc"


class Runner(unittest.TestCase):
    def test_filter_parallel_execution_and_timeout(self):
        filtered = subprocess.run([
            sys.executable, TOOL, "--compiler", COMPILER, "test",
            ROOT / "tests/language", "--backend", "eval", "--filter", "math", "--jobs", "3",
        ], capture_output=True, text=True)
        self.assertEqual(filtered.returncode, 0, filtered.stderr)
        self.assertIn("1/1 passed", filtered.stdout)
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            (directory / "forever.fl").write_text("fn main() { while true {} }")
            (directory / "forever.out").write_text("")
            timed = subprocess.run([
                sys.executable, TOOL, "--compiler", COMPILER, "test", directory,
                "--backend", "native", "--timeout", "0.1",
            ], capture_output=True, text=True)
            self.assertEqual(timed.returncode, 1)
            self.assertIn("test timed out", timed.stderr)


if __name__ == "__main__":
    unittest.main()
