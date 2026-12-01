"""Compare two native compilers on the same repeated-literal workload."""
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import time

with tempfile.TemporaryDirectory() as tmp:
    source = Path(tmp) / "repeat.fl"
    binary = Path(tmp) / "program"
    value = "Fleon" * 100
    source.write_text("fn main() {\n" + f'print("{value}")\n' * 512 + "}")
    for compiler in sys.argv[1:]:
        subprocess.run([compiler, source, "-o", binary], check=True)
        expected = ((value + "\n") * 512).encode()
        if subprocess.check_output([binary]) != expected:
            sys.exit("incorrect native output")
        samples = []
        for _ in range(15):
            start = time.perf_counter_ns()
            subprocess.run([binary], stdout=subprocess.DEVNULL, check=True)
            samples.append(time.perf_counter_ns() - start)
        print(f"{compiler}: {binary.stat().st_size} bytes, median launch+run {median(samples)/1e6:.3f} ms")
