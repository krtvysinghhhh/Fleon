"""Seeded arithmetic differential checks and malformed-source mutation checks."""
import argparse
from pathlib import Path
import random
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler")
    parser.add_argument("--seed", type=int, default=184)
    args = parser.parse_args()
    rng = random.Random(args.seed)
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "case.fl"
        for i in range(100):
            a, b, c = [rng.randrange(-1000, 1000) for _ in range(3)]
            source = f"fn main() {{ print(({a} - {b}) * {c}) }}"
            path.write_text(source)
            run = subprocess.run([args.compiler, "eval", path], capture_output=True, timeout=5)
            if run.returncode or run.stdout != f"{(a-b)*c}\n".encode():
                raise SystemExit(f"seed {args.seed}, case {i}: {source}")
            pos = rng.randrange(len(source))
            path.write_text(source[:pos] + rng.choice("@#$") + source[pos:])
            run = subprocess.run([args.compiler, "eval", path], capture_output=True, timeout=5)
            if run.returncode != 1 or not run.stderr:
                raise SystemExit(f"unexpected mutation result: {path.read_text()}")
    print("100 arithmetic and 100 malformed-source checks passed")


if __name__ == "__main__":
    main()
