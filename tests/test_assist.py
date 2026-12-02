import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


REPO = Path(__file__).resolve().parents[1]


class Assistance(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "answer.fl"
        self.original = "fn answer() { return 7 }\n"
        self.source.write_text(self.original)
        (self.root / "case.fl").write_text('import "answer.fl"\nfn main() { print(answer()) }')
        (self.root / "case.out").write_text("42\n")

    def tool(self, *args):
        return subprocess.run([sys.executable, REPO / "tools/assist.py", "--root", self.root,
                               "--compiler", os.environ.get("FLEONC", str(REPO / "target/release/fleonc")),
                               "--source", "answer.fl", "--case", "case.fl", "--instruction",
                               "Fix the failing example", *args], capture_output=True, text=True)

    def test_trusted_local_provider(self):
        code = ("import json,sys; p=json.load(sys.stdin); "
                "assert p['diagnostic'] and p['instruction']; "
                "print(json.dumps(dict(source=p['source'].replace('7','42'),explanation='updated value')))")
        run = self.tool("--provider", sys.executable, "-c", code)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(json.loads(run.stdout)["passed"], ["case.fl"])
        self.assertEqual(self.source.read_text(), self.original)

    def test_invalid_unrelated_or_escaping_proposals(self):
        proposal = self.root / "candidate.txt"
        for candidate in ["fn answer(", self.original, 'import "../private.fl"\n' + self.original]:
            proposal.write_text(candidate)
            run = self.tool("--proposal", proposal)
            self.assertNotEqual(run.returncode, 0)
            self.assertFalse(run.stdout)
        (self.root / "case.fl").write_text("fn main() { print(42) }")
        self.assertIn("does not import", self.tool("--proposal", proposal).stderr)
        self.assertEqual(self.source.read_text(), self.original)


if __name__ == "__main__":
    unittest.main()
