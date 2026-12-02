import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
COMPILER = Path(os.environ.get("FLEONC", ROOT / "target/release/fleonc"))


class RuntimeBackends(unittest.TestCase):
    def compile(self, source, backend, output):
        command = [COMPILER]
        if backend == "wasm":
            command.append("wasm")
        command.append(ROOT / source)
        if backend == "native":
            command += ["-o", output]
        result = subprocess.run(command, capture_output=True)
        if backend == "wasm" and result.returncode == 0:
            output.write_bytes(result.stdout)
        self.assertEqual(result.returncode, 0, result.stderr.decode())

    def run_program(self, backend, program, stdin=b"", arguments=()):
        command = (["node", ROOT / "tools/run-wasm.mjs", program] if backend == "wasm"
                   else [program])
        return subprocess.run([*command, *arguments], input=stdin, capture_output=True)

    def test_runtime_input_control_flow_and_failures_match(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for backend in ("native", "wasm"):
                suffix = ".wasm" if backend == "wasm" else ".exe" if os.name == "nt" else ""
                clamp = root / f"clamp-{backend}{suffix}"
                flow = root / f"flow-{backend}{suffix}"
                self.compile("examples/runtime-clamp.fl", backend, clamp)
                self.compile("examples/runtime-flow.fl", backend, flow)
                for value, expected in [
                    (b"-9223372036854775808\n", b"0\n"),
                    (b"13\n", b"13\n"),
                    (b"9223372036854775807", b"100\n"),
                ]:
                    run = self.run_program(backend, clamp, value)
                    self.assertEqual((run.returncode, run.stdout), (0, expected), run.stderr)
                invalid = self.run_program(backend, clamp, b"9223372036854775808\n")
                self.assertEqual(invalid.returncode, 65)
                self.assertTrue(invalid.stderr)
                flow_run = self.run_program(backend, flow, arguments=("9",))
                self.assertEqual((flow_run.returncode, flow_run.stdout), (0, b"24\n"))

    def test_unused_function_error_has_original_location(self):
        source = ROOT / "tests/language/type.fl"
        result = subprocess.run([COMPILER, source], capture_output=True, text=True)
        self.assertEqual(result.returncode, 1)
        self.assertIn("type.fl:2:26: expected Int argument, found Bool", result.stderr)


if __name__ == "__main__":
    unittest.main()
