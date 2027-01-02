# Fleon Benchmarks

Reproducible benchmarks comparing Fleon native executables against equivalent
Rust programs on identical algorithms, inputs, and optimization levels.

## Methodology

- Every workload is implemented in both Fleon (`benchmarks/workloads/<name>.fl`)
  and Rust (`benchmarks/workloads/<name>.rs`) using the same algorithm and
  command-line input so neither compiler can constant-fold the entire program.
- Each run verifies that Fleon and Rust produce identical stdout before timing.
- Metrics are reported separately:
  - **Runtime** (median, min, max, stdev across repeated runs after warmup)
  - **Peak RSS** (maximum resident set size in KiB via `/usr/bin/time`)
  - **Binary size** (bytes)
  - **Compile time** (median and stdev across repeated builds)
- Because Fleon checks every 64-bit integer operation for overflow, the harness
  measures both standard Rust (`rustc -C opt-level=2`) and overflow-checked Rust
  (`rustc -C opt-level=2 -C overflow-checks=on`) alongside Fleon (`clang -O2`).
- Performance results apply only to the measured workload, hardware, compiler
  versions, and revision recorded by the runner. No blanket claim is made.
- Native buffer growth resizes its tracked allocation in place when the host
  allocator can do so. WebAssembly uses tracked allocate-copy-free growth,
  because its host allocator is a linear-memory free-list rather than the C
  allocator.

## Running

```sh
cargo build --release --locked
python3 benchmarks/run_benchmarks.py --runs 7 --compile-runs 3
```

For a fast correctness smoke test with small inputs:

```sh
python3 benchmarks/run_benchmarks.py --smoke --runs 2 --compile-runs 1
```

## Workloads

- `numeric_collatz`: Collatz stopping-time sum (tight integer control-flow loop
  and checked arithmetic).
- `buffer_accum`: Owned heap `Buffer` / `Vec<i64>` growth (`push`) through a
  user-defined mutable borrow and borrowed read summation (`&mut
  Result<Buffer, Int>` plus `&Result<Buffer, Int>` / Rust `&mut Vec<i64>` plus
  `&Vec<i64>`).
- `struct_grid`: User-defined `struct` construction, borrowed struct parameters
  (`&Vec2`), and `Result`/`match` handling in a loop.
