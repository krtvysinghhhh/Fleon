# Engineering checkpoint

## Starting point

Baseline commit `5452e33fbae79c46974ca45481619f6feeea9ac5` matched local and fetched `origin/main`. The working tree was clean. Host was Darwin arm64 with Rust 1.100.0 and Apple Clang 21.0.0. The compiler package has no external Rust dependencies. [Hosted baseline verification](https://github.com/krtvysinghhhh/Fleon/actions/runs/46672198110)

The module loader combines relative imports. In `src/main.rs`, the lexer produces byte-positioned tokens and the parser also evaluates expressions and statements. Function bodies are retained as tokens and interpreted on calls. There is no persistent typed program representation at baseline. Both the ARM64 emitter and the WebAssembly emitter consume a list of printable values. ARM64 assembly is assembled and linked with Clang. Wasm imports a host write function. Diagnostics in flattened module source do not retain full file attribution.

## Baseline verification

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release
export FLEONC="$PWD/target/release/fleonc"
for backend in eval native wasm; do
  python3 tools/fleon.py test tests/language --backend "$backend" || exit 1
done
python3 tools/verify_generated.py "$FLEONC"
python3 tools/fleon.py verify-build tests/language/math.fl
```

Local results were 39 unit tests, one native integration test, nine cases on each of three backends, 100 generated arithmetic comparisons and 100 malformed-source checks passed. Two builds of the math fixture on the same toolchain matched byte for byte.

## Measurement

One invocation of the release compiler on `tests/language/math.fl`, measured with `/usr/bin/time -l`, took 0.03 seconds wall time and reported 38,780,928 bytes maximum resident set size. The native executable occupied 33,432 bytes. Its first measured invocation printed 0, 12 and 20, took 0.40 seconds wall time and reported 1,671,168 bytes maximum resident set size. These are single observations including process startup. They are unsuitable for throughput or comparative speed claims.

## Resuming

Start by comparing HEAD with this snapshot and inspecting [ROADMAP.md](ROADMAP.md). Preserve existing tests while introducing a typed representation and runtime code generation. The integration gate is one binary accepting multiple inputs after launch and calling the imported clamp function. Inspect native instructions and exercise invalid input and inactive branches. Record each new checkpoint with its exact tested commit and hosted run. A local pass does not establish hosted verification.

## Unified runtime checkpoint

Commit `7d41bca` replaced the evaluator-specific parser and three divergent
backends with a shared parser, semantic analyzer, typed IR, conservative
optimizer, bounded evaluator, C lowering, native driver, and freestanding
WebAssembly driver. The default native command and WebAssembly now execute the
same runtime functions and control flow. Original source file, line, and
Unicode-scalar columns survive module flattening. Debug mode emits Fleon line
mappings and named locals. LLDB stopped at `runtime-flow.fl:13` and read
`fl_total_0 = 8` in the automated macOS test.

On this Apple Silicon host, one unoptimized observation of the runtime-flow
checkpoint compiled in 0.62 seconds with 41,402,368 bytes maximum resident
set size. The 34,248-byte executable printed `24`; a first timed launch used
1,671,168 bytes maximum resident set size and 0.15 seconds. Hyperfine across
15 warmed invocations measured a 1.6 ms mean with 0.2 ms standard deviation.
The original compile-time-only baseline compiled its smaller static math case
in 0.03 seconds and produced a 33,432-byte executable, so compiler latency
regressed materially as runtime C compilation was introduced. These workloads
are different and do not support a runtime speed comparison.
