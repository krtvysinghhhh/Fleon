import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
COMPILER = Path(os.environ.get("FLEONC", ROOT / "target/release/fleonc"))


class MemoryBackends(unittest.TestCase):
    def compile(self, source, backend, output, env=None):
        command = [COMPILER]
        if backend == "wasm":
            command.append("wasm")
        command.append(source)
        if backend == "native":
            command += ["-o", output]
        run = subprocess.run(command, capture_output=True, env=os.environ | (env or {}))
        self.assertEqual(run.returncode, 0, run.stderr.decode())
        if backend == "wasm":
            output.write_bytes(run.stdout)

    def execute(self, backend, output, fail_after=None, env=None):
        command = (["node", ROOT / "tools/run-wasm.mjs", output]
                   if backend == "wasm" else [output])
        values = os.environ | (env or {})
        if fail_after is not None:
            values["FLEON_ALLOC_FAIL_AFTER"] = str(fail_after)
        return subprocess.run(command, capture_output=True, env=values)

    def test_growth_transfer_bounds_failure_and_allocation_failure(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for backend in ("native", "wasm"):
                output = directory / ("owned.wasm" if backend == "wasm" else "owned")
                self.compile(ROOT / "examples/owned-buffer.fl", backend, output)
                successful = self.execute(backend, output)
                self.assertEqual((successful.returncode, successful.stdout),
                                 (0, b"10\n27\n7\n42\n"), successful.stderr)
                for threshold in (0, 1, 2):
                    failed = self.execute(backend, output, threshold)
                    self.assertEqual((failed.returncode, failed.stdout),
                                     (0, b"6\n42\n"), failed.stderr)

    def test_repeated_scope_cleanup(self):
        source = """fn main() {
    var total = 0
    for round in range(0, 2000) {
        var values = bufferNew(0)
        let pushed = bufferPush(values, round)
        total = total + valueOr(bufferGet(values, 0), 0)
    }
    print(total)
}
"""
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            path = directory / "stress.fl"
            path.write_text(source)
            for backend in ("native", "wasm"):
                output = directory / ("stress.wasm" if backend == "wasm" else "stress")
                self.compile(path, backend, output)
                run = self.execute(backend, output)
                self.assertEqual((run.returncode, run.stdout), (0, b"1999000\n"), run.stderr)

    def test_failed_growth_keeps_original_buffer(self):
        source = """fn main() {
    var values = bufferNew(1)
    let first = bufferPush(values, 17)
    let failed = bufferPush(values, 23)
    print(bufferLen(values))
    print(valueOr(bufferGet(values, 0), -1))
    print(errorCode(failed))
}
"""
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            path = directory / "failed_growth.fl"
            path.write_text(source)
            for backend in ("native", "wasm"):
                output = directory / ("failed_growth.wasm" if backend == "wasm" else "failed_growth")
                self.compile(path, backend, output)
                run = self.execute(backend, output, fail_after=1)
                self.assertEqual((run.returncode, run.stdout), (0, b"1\n17\n6\n"), run.stderr)

    def test_owned_argument_moves_into_callee(self):
        source = """fn make() -> Result<Buffer, Int> {
    var values = bufferNew(1)
    let pushed = bufferPush(values, 9)
    return values
}
fn consume(values: Result<Buffer, Int>) -> Int { return bufferLen(values) }
fn main() {
    let values = make()
    print(consume(values))
}
"""
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            path = directory / "move.fl"
            path.write_text(source)
            for backend in ("native", "wasm"):
                output = directory / ("move.wasm" if backend == "wasm" else "move")
                self.compile(path, backend, output)
                run = self.execute(backend, output)
                self.assertEqual((run.returncode, run.stdout), (0, b"1\n"), run.stderr)

    def test_owned_copy_and_invalid_mutation_are_rejected(self):
        cases = {
            "copy": "fn main() { let a = bufferNew(1) let b = a }",
            "use_after_move": """fn use(a: Result<Buffer, Int>) -> Int { return bufferLen(a) }
fn main() { let a = bufferNew(1) let n = use(a) print(bufferLen(a)) }""",
            "immutable": "fn main() { let a = bufferNew(1) print(valueOr(bufferPush(a, 1), 0)) }",
            "argument_order": """fn use(a: Result<Buffer, Int>, n: Int) -> Int { return n }
fn main() { let a = bufferNew(1) print(use(a, bufferLen(a))) }""",
            "borrow_conflict": """fn use(a: Result<Buffer, Int>) -> Int { return bufferLen(a) }
fn main() { let a = bufferNew(1) print(errorCode(bufferGet(a, use(a)))) }""",
            "condition_move": """fn use(a: Result<Buffer, Int>) -> Int { return bufferLen(a) }
fn main() { let a = bufferNew(1) while use(a) == 0 {} }""",
            "bare_buffer": "fn invalid(a: Buffer) -> Int { return 0 } fn main() {}",
        }
        for name, source in cases.items():
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temporary:
                path = Path(temporary) / "invalid.fl"
                path.write_text(source)
                run = subprocess.run([COMPILER, "eval", path], capture_output=True, text=True)
                self.assertEqual(run.returncode, 1)
                self.assertTrue(any(word in run.stderr for word in ("owned", "mutable", "Buffer")), run.stderr)

    def test_loop_edges_temporary_drops_and_reassignment(self):
        source = """fn consume(a: Result<Buffer, Int>) -> Int { return bufferLen(a) }
fn main() {
    var outer = bufferNew(1)
    for i in range(0, 100) {
        var a = bufferNew(2)
        let pushed = bufferPush(a, i)
        if i < 3 { continue }
        if i == 5 { break }
        print(consume(a))
        outer = bufferNew(3)
    }
    print(bufferLen(outer))
    print(isOk(bufferNew(2)))
    print(consume(bufferNew(2)))
    let x = bufferPush(outer, 10)
    print(errorCode(bufferGet(outer, 4294967296)))
}
"""
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            path = directory / "edges.fl"
            path.write_text(source)
            expected = b"1\n1\n0\ntrue\n0\n7\n"
            run = subprocess.run([COMPILER, "eval", path], capture_output=True)
            self.assertEqual((run.returncode, run.stdout), (0, expected), run.stderr)
            for backend in ("native", "wasm"):
                output = directory / ("edges.wasm" if backend == "wasm" else "edges")
                self.compile(path, backend, output)
                run = self.execute(backend, output)
                self.assertEqual((run.returncode, run.stdout), (0, expected), run.stderr)
                for threshold in (0, 1, 3, 6):
                    failed = self.execute(backend, output, threshold)
                    self.assertEqual(failed.returncode, 0, failed.stderr)
            if os.name != "nt":
                output = directory / "edges-sanitized"
                self.compile(path, "native", output, {"FLEON_SANITIZE": "1"})
                run = self.execute("native", output, env={
                    "ASAN_OPTIONS": f"detect_leaks={int(sys.platform != 'darwin')}:halt_on_error=1",
                    "UBSAN_OPTIONS": "halt_on_error=1",
                })
                self.assertEqual((run.returncode, run.stdout), (0, expected), run.stderr)

    def test_nested_structural_ownership_cleanup(self):
        for fixture in (
            "structural-owned",
            "match-owned",
            "match-control-ownership",
            "borrow_params",
            "borrow_mut_buffer",
            "enum_owned",
            "struct_owned",
        ):
            source = ROOT / f"tests/language/{fixture}.fl"
            expected = (ROOT / f"tests/language/{fixture}.out").read_bytes().replace(b"\r\n", b"\n")
            with self.subTest(fixture=fixture), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                for backend in ("native", "wasm"):
                    output = directory / ("structural.wasm" if backend == "wasm" else "structural")
                    self.compile(source, backend, output)
                    run = self.execute(backend, output)
                    self.assertEqual((run.returncode, run.stdout), (0, expected), run.stderr)
                    for threshold in (0, 1, 3, 7, 15):
                        failed = self.execute(backend, output, threshold)
                        self.assertEqual(failed.returncode, 0, failed.stderr)
                if os.name != "nt":
                    output = directory / "structural-sanitized"
                    self.compile(source, "native", output, {"FLEON_SANITIZE": "1"})
                    run = self.execute("native", output, env={
                        "ASAN_OPTIONS": f"detect_leaks={int(sys.platform != 'darwin')}:halt_on_error=1",
                        "UBSAN_OPTIONS": "halt_on_error=1",
                    })
                    self.assertEqual((run.returncode, run.stdout), (0, expected), run.stderr)

    @unittest.skipIf(os.name == "nt", "Clang sanitizer flags are unavailable in this gate")
    def test_generated_native_code_under_sanitizers(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "sanitized"
            self.compile(ROOT / "examples/owned-buffer.fl", "native", output,
                         {"FLEON_SANITIZE": "1"})
            leak_detection = "0" if sys.platform == "darwin" else "1"
            run = self.execute("native", output, env={
                "ASAN_OPTIONS": f"detect_leaks={leak_detection}:halt_on_error=1:allocator_may_return_null=1",
                "UBSAN_OPTIONS": "halt_on_error=1:print_stacktrace=1",
            })
            self.assertEqual((run.returncode, run.stdout), (0, b"10\n27\n7\n42\n"), run.stderr)


if __name__ == "__main__":
    unittest.main()
