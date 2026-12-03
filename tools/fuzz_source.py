"""Deterministically stress Fleon's source boundary without extra packages."""
import argparse
from pathlib import Path
import random
import subprocess
import tempfile


SEEDS = [
    b"fn main() { print(42) }",
    b"fn f(x: Int) -> Int { return x * 2 } fn main() { print(f(21)) }",
    b"fn main() { var x = 0 while x < 9 { x = x + 1 } print(x) }",
    b'import "missing.fl"\nfn main() {}',
]


def mutation(rng, source):
    data = bytearray(source)
    for _ in range(rng.randrange(1, 9)):
        action = rng.randrange(4)
        at = rng.randrange(len(data) + 1)
        if action == 0 and data:
            del data[min(at, len(data) - 1)]
        elif action == 1:
            data[at:at] = bytes([rng.randrange(256)])
        elif action == 2 and data:
            data[min(at, len(data) - 1)] = rng.randrange(256)
        else:
            data[at:at] = rng.choice([b"{}", b"()", b"//", b'"', b"\0", b"\xff"])
        if len(data) > 32_768:
            del data[32_768:]
    return bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--cases", type=int, default=500)
    parser.add_argument("--seed", type=int, default=0xF1E0)
    args = parser.parse_args()
    rng = random.Random(args.seed)
    with tempfile.TemporaryDirectory() as temporary:
        source = Path(temporary) / "fuzz.fl"
        for number in range(args.cases):
            source.write_bytes(mutation(rng, rng.choice(SEEDS)))
            try:
                run = subprocess.run(
                    [args.compiler, "eval", source], capture_output=True, timeout=2
                )
            except subprocess.TimeoutExpired as error:
                raise SystemExit(f"case {number} timed out; seed {args.seed}") from error
            if run.returncode not in (0, 1):
                raise SystemExit(
                    f"case {number} exited {run.returncode}; seed {args.seed}; "
                    f"stderr={run.stderr[:200]!r}"
                )
            if run.returncode == 1 and not run.stderr:
                raise SystemExit(f"case {number} failed without a diagnostic")
    print(f"{args.cases} deterministic source mutations passed (seed {args.seed})")


if __name__ == "__main__":
    main()
