"""Check a proposed Fleon source edit without applying it."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def relative(root, path):
    if path.is_absolute() or ".." in path.parts:
        raise ValueError(f"expected a project-relative path: {path}")
    resolved = root / path
    if resolved.resolve() != resolved or not resolved.is_file():
        raise ValueError(f"expected a regular project file: {path}")
    return path


def stage(root, temp, case, edit, proposal):
    pending = [case]
    visited = set()
    while pending:
        path = relative(root, pending.pop())
        if path in visited:
            continue
        visited.add(path)
        if path.suffix != ".fl":
            raise ValueError(f"expected a .fl source: {path}")
        source = proposal if path == edit else (root / path).read_text(encoding="utf-8")
        dst = temp / path
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text(source, encoding="utf-8")
        for line in source.split("\n"):
            if line.strip().startswith("import "):
                match = re.fullmatch(r'import \s*"([^"]+\.fl)"', line.strip())
                if not match:
                    raise ValueError(f"invalid import in {path}")
                imported = Path(match[1])
                if imported.is_absolute():
                    raise ValueError("absolute import")
                # Permit ../ between modules only when it stays inside root.
                target = (root / path.parent / imported).resolve()
                pending.append(target.relative_to(root))
                lexical = temp / path.parent / imported
                if lexical.resolve() != temp / target.relative_to(root):
                    raise ValueError(f"symlink or escaping import: {imported}")
    if edit not in visited:
        raise ValueError(f"test {case} does not import or exercise {edit}")


def evaluate(compiler, temp, case):
    return subprocess.run([compiler, "eval", temp / case], cwd=temp, capture_output=True,
                          timeout=10, check=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--root", type=Path, default=Path.cwd())
    cli.add_argument("--compiler", default=os.environ.get("FLEONC", "fleonc"))
    cli.add_argument("--source", required=True, type=Path)
    cli.add_argument("--case", required=True, action="append", type=Path,
                     help="test entry with sibling .out expectation; may be repeated")
    cli.add_argument("--instruction", required=True)
    group = cli.add_mutually_exclusive_group(required=True)
    group.add_argument("--proposal", type=Path, help="check an existing replacement offline")
    group.add_argument("--provider", nargs=argparse.REMAINDER,
                       help="trusted command receiving the source, instruction and diagnostic on stdin")
    args = cli.parse_args()
    root = args.root.resolve()
    edit = relative(root, args.source)
    if edit.suffix != ".fl":
        cli.error("expected a .fl source")
    compiler = str(Path(args.compiler).resolve()) if os.sep in args.compiler else args.compiler
    original = (root / edit).read_text(encoding="utf-8")
    checks = [(relative(root, case), (root / relative(root, case.with_suffix(".out"))).read_bytes())
              for case in args.case]
    if args.proposal:
        proposal = args.proposal.read_text(encoding="utf-8")
        explanation = ""
    else:
        if not args.provider:
            cli.error("expected a provider command")
        with tempfile.TemporaryDirectory() as tmp:
            temp = Path(tmp).resolve()
            first, expected = checks[0]
            stage(root, temp, first, edit, original)
            baseline = evaluate(compiler, temp, first)
            diagnostic = baseline.stderr.decode(errors="replace") if baseline.returncode else (
                "" if baseline.stdout == expected else "output differs from the test expectation")
            request = {"instruction": args.instruction, "source": original, "diagnostic": diagnostic}
            result = subprocess.run(args.provider, input=json.dumps(request), text=True,
                                    capture_output=True, timeout=120, check=True)
        reply = json.loads(result.stdout)
        proposal, explanation = reply["source"], reply.get("explanation", "")
        if not isinstance(proposal, str) or not isinstance(explanation, str):
            raise ValueError("provider response requires string fields")
    for case, expected in checks:
        with tempfile.TemporaryDirectory() as tmp:
            temp = Path(tmp).resolve()
            stage(root, temp, case, edit, proposal)
            run = evaluate(compiler, temp, case)
            if run.returncode or run.stdout != expected:
                raise ValueError(f"{case}: " + (run.stderr.decode(errors="replace").strip()
                                               or "output differs from test expectation"))
    print(json.dumps({"source": proposal, "explanation": explanation,
                      "passed": [str(case) for case, _ in checks]}, ensure_ascii=False))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        sys.exit(str(error))
