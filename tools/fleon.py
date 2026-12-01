"""Development commands for Fleon projects (Python 3.11+)."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib


def formatted(source):
    lines = []
    depth = 0
    for line in source.split("\n"):
        line = line.strip(" \t\r")
        syntax = re.sub(r'"[^"]*"|//.*', "", line)
        indent = max(0, depth - int(syntax.startswith("}")))
        lines.append("    " * indent + line if line else "")
        depth = max(0, depth + syntax.count("{") - syntax.count("}"))
    return "\n".join(lines).rstrip("\n") + "\n"


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--compiler", default=os.environ.get("FLEONC", "fleonc"))
    cmds = cli.add_subparsers(dest="cmd", required=True)
    fmt = cmds.add_parser("fmt")
    fmt.add_argument("source", type=Path)
    fmt.add_argument("--check", action="store_true")
    tests = cmds.add_parser("test")
    tests.add_argument("directory", type=Path)
    tests.add_argument("--backend", choices=["eval", "native", "wasm"], default="eval")
    build = cmds.add_parser("build")
    build.add_argument("manifest", type=Path)
    build.add_argument("--locked", action="store_true")
    cmds.add_parser("lock").add_argument("manifest", type=Path)
    cmds.add_parser("verify-build").add_argument("source", type=Path)
    args = cli.parse_args()
    if args.cmd == "fmt":
        raw = args.source.read_bytes()
        result = formatted(raw.decode("utf-8")).encode()
        if args.check:
            return int(result != raw)
        if result != raw:
            args.source.write_bytes(result)
    elif args.cmd == "test":
        cases = sorted(args.directory.rglob("*.out")) + sorted(args.directory.rglob("*.err"))
        if not cases:
            raise ValueError("no .out or .err test cases")
        failed = 0
        for case in cases:
            source = case.with_suffix(".fl")
            with tempfile.TemporaryDirectory() as temp:
                binary = Path(temp) / "program"
                if args.backend == "native":
                    run = subprocess.run([args.compiler, source, "-o", binary], capture_output=True)
                    if run.returncode == 0:
                        run = subprocess.run([binary], capture_output=True)
                else:
                    run = subprocess.run([args.compiler, args.backend, source], capture_output=True)
                    if args.backend == "wasm" and run.returncode == 0:
                        binary.write_bytes(run.stdout)
                        run = subprocess.run(["node", Path(__file__).with_name("run-wasm.mjs"), binary], capture_output=True)
            expected = case.read_bytes()
            ok = (run.returncode == 0 and run.stdout == expected if case.suffix == ".out"
                  else run.returncode == 1 and bool(expected.strip()) and expected.strip() in run.stderr)
            if not ok:
                print(f"{case}: exit {run.returncode}, stdout {run.stdout!r}, stderr {run.stderr!r}", file=sys.stderr)
                failed += 1
        print(f"{len(cases) - failed}/{len(cases)} passed")
        return int(bool(failed))
    elif args.cmd in ("build", "lock"):
        manifest = tomllib.loads(args.manifest.read_text())
        project = manifest["package"]
        root = args.manifest.parent
        name = project["name"]
        if not re.fullmatch(r"[A-Za-z][A-Za-z0-9_-]*", name):
            raise ValueError("invalid package name")
        files = [root / project["entry"], args.manifest]
        files.extend(p for p in root.rglob("*.fl") if "target" not in p.relative_to(root).parts)
        for directory in manifest.get("dependencies", {}).values():
            dep = root / directory
            if not dep.is_dir():
                raise ValueError(f"missing dependency directory: {dep}")
            files.extend(dep.rglob("*.fl"))
        lock = {str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).hexdigest()
                for p in sorted(files)}
        encoded = json.dumps(lock, sort_keys=True, indent=2) + "\n"
        lockfile = root / "Fleon.lock"
        if args.cmd == "lock":
            lockfile.write_text(encoded)
            return 0
        if args.locked and lockfile.read_text() != encoded:
            raise ValueError("package inputs differ from Fleon.lock")
        dest = root / "target" / name
        dest.parent.mkdir(exist_ok=True)
        subprocess.run([args.compiler, root / project["entry"], "-o", dest], check=True)
    else:
        with tempfile.TemporaryDirectory() as temp:
            binaries = []
            for i in range(2):
                directory = Path(temp) / str(i)
                directory.mkdir()
                binary = directory / "program"
                subprocess.run([args.compiler, args.source, "-o", binary], check=True)
                binaries.append(binary.read_bytes())
            if binaries[0] != binaries[1]:
                raise ValueError("builds differed")
            print("two native builds matched byte for byte")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
