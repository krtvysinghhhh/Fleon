import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
COMPILER = os.environ.get("FLEONC", str(ROOT / "target/release/fleonc"))


class BenchmarkSuiteTests(unittest.TestCase):
    def test_benchmark_smoke_run_matches_rust_and_emits_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            out_json = Path(tmp) / "results.json"
            run = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "benchmarks/run_benchmarks.py"),
                    "--fleonc",
                    COMPILER,
                    "--smoke",
                    "--runs",
                    "2",
                    "--compile-runs",
                    "1",
                    "--json",
                    str(out_json),
                ],
                capture_output=True,
                text=True,
            )
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertIn("numeric_collatz", run.stdout)
            self.assertIn("buffer_accum", run.stdout)
            self.assertIn("struct_grid", run.stdout)
            data = json.loads(out_json.read_text())
            self.assertEqual(
                set(data["workloads"].keys()),
                {"numeric_collatz", "buffer_accum", "struct_grid"},
            )
            for workload, entry in data["workloads"].items():
                targets = {t["target"]: t for t in entry["targets"]}
                self.assertEqual(set(targets.keys()), {"fleon_o2", "rust_o2", "rust_o2_checked"})
                for t in targets.values():
                    self.assertGreater(t["binary_bytes"], 0)
                    self.assertGreaterEqual(t["runtime"]["median_ms"], 0.0)


if __name__ == "__main__":
    unittest.main()
