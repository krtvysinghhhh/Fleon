import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("fleon_tools", ROOT / "tools/fleon.py")
TOOLS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TOOLS)
COMPILER = ROOT / "target/release/fleonc"


class Formatter(unittest.TestCase):
    def test_comments_text_and_idempotence(self):
        source = '''fn main() { // brace } stays a comment
 print("{ text }")
 if true {
print(42) // } ignored
 }
}
'''
        once = TOOLS.formatted(source)
        self.assertEqual(TOOLS.formatted(once), once)
        self.assertIn('// brace } stays a comment', once)
        self.assertIn('"{ text }"', once)
        self.assertIn('        print(42) // } ignored', once)

    @unittest.skipUnless(COMPILER.is_file(), "build release compiler first")
    def test_formatting_preserves_observable_behavior(self):
        unformatted = '''fn twice(x: Int) -> Int { return x * 2 }
fn main() {
let x = 20
 if x > 1 { print(twice(x) + 2) } else { print(0) }
}
'''
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            before = root / "before.fl"
            after = root / "after.fl"
            before.write_text(unformatted)
            after.write_text(TOOLS.formatted(unformatted))
            observed = [
                subprocess.run([COMPILER, "eval", path], capture_output=True, check=True).stdout
                for path in (before, after)
            ]
            self.assertEqual(observed, [b"42\n", b"42\n"])


if __name__ == "__main__":
    unittest.main()
