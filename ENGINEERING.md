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
