"""Development commands for Fleon projects (Python 3.11+)."""
import argparse
from concurrent.futures import ThreadPoolExecutor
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


def package(manifest_path, action, compiler, locked=False):
    root = manifest_path.parent.resolve()

    def member(base, name):
        if not isinstance(name, str) or Path(name).is_absolute():
            raise ValueError("expected a relative package path")
        path = base
        for part in Path(name).parts:
            path = path.parent if part == ".." else path / part
            if not path.is_relative_to(root) or "target" in path.relative_to(root).parts:
                raise ValueError(f"path outside package inputs: {name}")
            if path.is_symlink():
                raise ValueError(f"symlink in package path: {name}")
        return path

    manifest_path = member(root, manifest_path.name)
    raw = manifest_path.read_bytes()
    manifest = tomllib.loads(raw.decode())
    project = manifest["package"]
    name = project["name"]
    if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z][A-Za-z0-9_-]*", name):
        raise ValueError("invalid package name")
    entry = member(root, project["entry"])
    if entry.suffix != ".fl" or not entry.is_file():
        raise ValueError("expected a .fl entry file")
    semver = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)")

    def check_manifest(path, stack):
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"expected regular package manifest: {path}")
        path = path.resolve()
        if path in stack:
            raise ValueError("dependency cycle: " + " -> ".join(p.parent.name for p in [*stack, path]))
        data = tomllib.loads(path.read_text())
        package_data = data.get("package", {})
        version = package_data.get("version")
        if version is not None and (not isinstance(version, str) or not semver.fullmatch(version)):
            raise ValueError(f"invalid package version in {path}")
        dependencies = data.get("dependencies", {})
        if not isinstance(dependencies, dict):
            raise ValueError("expected a dependencies table")
        for dependency, specification in dependencies.items():
            if isinstance(specification, str):
                directory, requirement = specification, None
            elif isinstance(specification, dict):
                directory, requirement = specification.get("path"), specification.get("version")
                if set(specification) - {"path", "version"}:
                    raise ValueError(f"unknown dependency fields for {dependency}")
            else:
                raise ValueError(f"invalid dependency {dependency}")
            dependency_root = member(path.parent, directory)
            if not dependency_root.is_dir():
                raise ValueError(f"missing dependency directory: {directory}")
            dependency_manifest = dependency_root / "Fleon.toml"
            if requirement is not None:
                if not isinstance(requirement, str) or not semver.fullmatch(requirement.removeprefix("=")):
                    raise ValueError(f"unsupported version constraint for {dependency}")
                if not dependency_manifest.is_file():
                    raise ValueError(f"versioned dependency lacks Fleon.toml: {dependency}")
                actual = tomllib.loads(dependency_manifest.read_text()).get("package", {}).get("version")
                if actual != requirement.removeprefix("="):
                    raise ValueError(f"dependency version mismatch for {dependency}")
            if dependency_manifest.is_file():
                check_manifest(dependency_manifest, [*stack, path])
        return data

    check_manifest(manifest_path, [])

    with tempfile.TemporaryDirectory() as temp:
        snapshot = Path(temp)
        files = {manifest_path.relative_to(root).as_posix(): hashlib.sha256(raw).hexdigest()}
        inputs = [*root.rglob("*.fl"), *root.rglob("Fleon.toml")]
        for source in sorted(inputs):
            relative = source.relative_to(root)
            if "target" in relative.parts:
                continue
            if source.resolve() != source or not source.is_file():
                raise ValueError(f"expected regular package source: {relative}")
            data = source.read_bytes()
            if source.suffix == ".fl":
                for line in data.decode().split("\n"):
                    match = re.fullmatch(r'import \s*"([^"]+)"', line.strip())
                    if match:
                        imported = member(source.parent, match[1])
                        if imported.suffix != ".fl" or not imported.is_file():
                            raise ValueError(f"missing package source: {match[1]}")
            dest = snapshot / relative
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
            files[relative.as_posix()] = hashlib.sha256(data).hexdigest()
        encoded = (json.dumps(files, sort_keys=True, indent=2) + "\n").encode()
        lockfile = root / "Fleon.lock"
        if lockfile.is_symlink():
            raise ValueError("unexpected Fleon.lock symlink")
        if action == "lock":
            with tempfile.NamedTemporaryFile(dir=root, delete=False) as tmp:
                tmp.write(encoded)
            os.replace(tmp.name, lockfile)
            return
        if locked and lockfile.read_bytes() != encoded:
            raise ValueError("package inputs differ from Fleon.lock")
        target = root / "target"
        if target.is_symlink():
            raise ValueError("unexpected target symlink")
        target.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=target) as build_dir:
            binary = Path(build_dir) / name
            subprocess.run([compiler, snapshot / entry.relative_to(root), "-o", binary], check=True)
            os.replace(binary, target / name)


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
    tests.add_argument("--filter", default="")
    tests.add_argument("--jobs", type=int, default=1)
    tests.add_argument("--timeout", type=float, default=10.0)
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
        cases = [case for case in cases if args.filter in str(case.relative_to(args.directory))]
        if not cases:
            raise ValueError("no .out or .err test cases")

        def execute(case):
            source = case.with_suffix(".fl")
            try:
                with tempfile.TemporaryDirectory() as temp:
                    binary = Path(temp) / "program"
                    if args.backend == "native":
                        run = subprocess.run([args.compiler, source, "-o", binary], capture_output=True,
                                             timeout=args.timeout)
                        if run.returncode == 0:
                            run = subprocess.run([binary], capture_output=True, timeout=args.timeout)
                    else:
                        run = subprocess.run([args.compiler, args.backend, source], capture_output=True,
                                             timeout=args.timeout)
                        if args.backend == "wasm" and run.returncode == 0:
                            binary.write_bytes(run.stdout)
                            run = subprocess.run(["node", Path(__file__).with_name("run-wasm.mjs"), binary],
                                                 capture_output=True, timeout=args.timeout)
            except subprocess.TimeoutExpired:
                run = subprocess.CompletedProcess([], 124, b"", b"test timed out")
            expected = case.read_bytes()
            ok = (run.returncode == 0 and run.stdout == expected if case.suffix == ".out"
                  else run.returncode == 1 and bool(expected.strip()) and expected.strip() in run.stderr)
            return case, run, ok

        if args.jobs < 1:
            raise ValueError("jobs must be positive")
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            results = list(pool.map(execute, cases))
        failed = 0
        for case, run, ok in results:
            if not ok:
                print(f"{case}: exit {run.returncode}, stdout {run.stdout!r}, stderr {run.stderr!r}", file=sys.stderr)
                failed += 1
        print(f"{len(cases) - failed}/{len(cases)} passed")
        return int(bool(failed))
    elif args.cmd in ("build", "lock"):
        package(args.manifest, args.cmd, args.compiler, getattr(args, "locked", False))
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
