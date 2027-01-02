#!/usr/bin/env python3
"""Reproducible Rust vs. Fleon benchmark suite.

Measures compile time, binary size, runtime (with variance), and peak RSS
separately on equivalent algorithms and inputs.
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import platform
import re
from statistics import median, stdev
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
WORKLOADS_DIR = ROOT / "benchmarks" / "workloads"

WORKLOADS = {
    "numeric_collatz": {
        "description": "Collatz stopping-time sum (control flow + checked arithmetic)",
        "arg": "200000",
        "smoke_arg": "500",
    },
    "buffer_accum": {
        "description": "Owned heap buffer growth + borrowed read sum",
        "arg": "2000000",
        "smoke_arg": "2000",
    },
    "struct_grid": {
        "description": "Struct construction, borrowed access, and Result matching",
        "arg": "2000000",
        "smoke_arg": "2000",
    },
}


def cmd_output(cmd: list[str]) -> str:
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, check=False)
        return (res.stdout or res.stderr).strip().splitlines()[0] if (res.stdout or res.stderr).strip() else "unknown"
    except OSError:
        return "unavailable"


def env_metadata(fleonc: Path) -> dict[str, str]:
    cc = os.environ.get("CC", "clang")
    return {
        "platform": platform.platform(),
        "machine": platform.machine(),
        "cpu_count": str(os.cpu_count() or 0),
        "fleon_rev": cmd_output(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"]),
        "fleonc": str(fleonc),
        "cc": cmd_output([cc, "--version"]),
        "rustc": cmd_output(["rustc", "--version"]),
    }


def measure_peak_rss_kib(cmd: list[str]) -> int | None:
    system = platform.system()
    if system == "Darwin" and Path("/usr/bin/time").is_file():
        res = subprocess.run(["/usr/bin/time", "-l", *cmd], capture_output=True, text=True, check=True)
        match = re.search(r"(\d+)\s+maximum resident set size", res.stderr)
        if match:
            # macOS reports maximum resident set size in bytes.
            return int(match.group(1)) // 1024
    elif system == "Linux" and Path("/usr/bin/time").is_file():
        res = subprocess.run(["/usr/bin/time", "-v", *cmd], capture_output=True, text=True, check=True)
        match = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", res.stderr)
        if match:
            return int(match.group(1))
    return None


def summarize(samples_ns: list[int]) -> dict[str, float]:
    ms = [s / 1e6 for s in samples_ns]
    return {
        "median_ms": round(median(ms), 3),
        "min_ms": round(min(ms), 3),
        "max_ms": round(max(ms), 3),
        "stdev_ms": round(stdev(ms), 3) if len(ms) > 1 else 0.0,
    }


def bench_target(
    name: str,
    build_cmd: list[str],
    binary: Path,
    run_arg: str,
    compile_runs: int,
    exec_runs: int,
) -> tuple[dict[str, object], str]:
    compile_samples: list[int] = []
    for _ in range(compile_runs):
        start = time.perf_counter_ns()
        subprocess.run(build_cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        compile_samples.append(time.perf_counter_ns() - start)
    size_bytes = binary.stat().st_size

    # Warmup + capture stdout for correctness verification
    warmup = subprocess.run([str(binary), run_arg], capture_output=True, text=True, check=True)
    stdout = warmup.stdout.strip()

    exec_samples: list[int] = []
    for _ in range(exec_runs):
        start = time.perf_counter_ns()
        subprocess.run([str(binary), run_arg], stdout=subprocess.DEVNULL, check=True)
        exec_samples.append(time.perf_counter_ns() - start)

    peak_rss_kib = measure_peak_rss_kib([str(binary), run_arg])
    return {
        "target": name,
        "build_cmd": " ".join(build_cmd),
        "binary_bytes": size_bytes,
        "compile": summarize(compile_samples),
        "runtime": summarize(exec_samples),
        "peak_rss_kib": peak_rss_kib,
    }, stdout


def run_suite(
    fleonc: Path,
    selected: list[str],
    compile_runs: int,
    exec_runs: int,
    smoke: bool,
) -> dict[str, object]:
    meta = env_metadata(fleonc)
    results: dict[str, object] = {}

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        for workload in selected:
            spec = WORKLOADS[workload]
            arg = spec["smoke_arg"] if smoke else spec["arg"]
            fl_src = WORKLOADS_DIR / f"{workload}.fl"
            rs_src = WORKLOADS_DIR / f"{workload}.rs"

            fl_bin = tmp_dir / f"{workload}_fleon"
            rs_bin = tmp_dir / f"{workload}_rust_o2"
            rs_chk_bin = tmp_dir / f"{workload}_rust_o2_checked"

            targets = [
                ("fleon_o2", [str(fleonc), str(fl_src), "-o", str(fl_bin)], fl_bin),
                ("rust_o2", ["rustc", "-C", "opt-level=2", str(rs_src), "-o", str(rs_bin)], rs_bin),
                (
                    "rust_o2_checked",
                    ["rustc", "-C", "opt-level=2", "-C", "overflow-checks=on", str(rs_src), "-o", str(rs_chk_bin)],
                    rs_chk_bin,
                ),
            ]

            entries = []
            outputs: dict[str, str] = {}
            for label, cmd, binary in targets:
                entry, out = bench_target(label, cmd, binary, arg, compile_runs, exec_runs)
                entries.append(entry)
                outputs[label] = out

            unique_outputs = set(outputs.values())
            if len(unique_outputs) != 1:
                raise RuntimeError(f"Output mismatch for {workload}: {outputs}")

            results[workload] = {
                "description": spec["description"],
                "arg": arg,
                "output": next(iter(unique_outputs)),
                "targets": entries,
            }

    return {"metadata": meta, "workloads": results}


def format_markdown(report: dict[str, object]) -> str:
    meta = report["metadata"]
    lines = [
        "# Benchmark Report: Fleon vs. Rust",
        "",
        f"- Platform: `{meta['platform']}` (`{meta['machine']}`, {meta['cpu_count']} CPUs)",
        f"- Fleon revision: `{meta['fleon_rev']}`",
        f"- Host C compiler: `{meta['cc']}`",
        f"- Rust compiler: `{meta['rustc']}`",
        "",
        "| Workload | Target | Runtime median (ms) | Stdev (ms) | Peak RSS (KiB) | Binary (bytes) | Compile median (ms) |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for workload, data in report["workloads"].items():
        for t in data["targets"]:
            rss = str(t["peak_rss_kib"]) if t["peak_rss_kib"] is not None else "n/a"
            lines.append(
                f"| `{workload}` | `{t['target']}` | {t['runtime']['median_ms']:.3f} | "
                f"{t['runtime']['stdev_ms']:.3f} | {rss} | {t['binary_bytes']} | "
                f"{t['compile']['median_ms']:.3f} |"
            )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description="Run reproducible Fleon vs. Rust benchmarks")
    parser.add_argument("--fleonc", default=os.environ.get("FLEONC", str(ROOT / "target/release/fleonc")))
    parser.add_argument("--workloads", nargs="*", choices=list(WORKLOADS.keys()), default=list(WORKLOADS.keys()))
    parser.add_argument("--compile-runs", type=int, default=3)
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--smoke", action="store_true", help="Use small inputs for fast correctness checks")
    parser.add_argument("--json", type=Path, help="Optional path to write raw JSON results")
    args = parser.parse_args()

    fleonc = Path(args.fleonc)
    if not fleonc.is_file():
        sys.exit(f"fleonc binary not found at {fleonc}; run `cargo build --release` first")

    report = run_suite(fleonc, args.workloads, args.compile_runs, args.runs, args.smoke)
    print(format_markdown(report))
    if args.json:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(report, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
