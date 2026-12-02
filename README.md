# Fleon

Fleon is an experimental, native-compiled programming language. Its initial direction is a small, safe core with a clear path to richer systems programming features.

## Current prototype — ARM64 macOS compiler

`fleonc` compiles a limited Fleon subset into a native macOS ARM64 executable:

```fleon
fn main() {
  print("Hello from Fleon")
}
```

Fleon emits ARM64 assembly for the evaluated program. Apple Clang assembles and links it into a Mach-O executable.

The supported language subset and diagnostic expectations are defined in
[LANGUAGE.md](LANGUAGE.md) and [DIAGNOSTICS.md](DIAGNOSTICS.md).

### Build and use

```sh
cargo build --release
./target/release/fleonc examples/hello.fl -o hello
./hello
```

For a conditional example, compile `examples/conditions.fl`; it prints `B`.
`examples/typed-functions.fl` demonstrates typed compile-time functions.

### Verify

The portable evaluator runs a Fleon source file with `fleonc eval file.fl`.
For WebAssembly, run `fleonc wasm file.fl > program.wasm` and
`node tools/run-wasm.mjs program.wasm`. The module exports memory and
`main()` and imports `env.write(address, byteLength)`. Both backends
currently use compile-time values.

Project tools require Python 3.11+. After building, set
`export FLEONC="$PWD/target/release/fleonc"`. Examples:

```sh
python3 tools/fleon.py fmt --check tests/language/project/main.fl
python3 tools/fleon.py test tests/language --backend wasm
python3 tools/fleon.py lock tests/language/project/Fleon.toml
python3 tools/fleon.py build --locked tests/language/project/Fleon.toml
python3 tools/fleon.py verify-build tests/language/project/main.fl
```

The formatter normalizes line indentation and trailing whitespace. The test
runner compares a Fleon program against its sibling `.out` file or checks a
diagnostic substring from a sibling `.err` file. Supported test backends are
`eval`, `native`, and `wasm`. Native execution requires Apple Silicon macOS.
Packages use local source directories. Commit the manifest, sources and lock
file together. The lock covers project sources and declared dependency sources.
The reproducibility command compares two builds on the same machine and toolchain.

```sh
cargo test
file hello
```

### Verification

Run `cargo fmt --check`, `cargo test`, and `cargo build --release` before
publishing changes. The integration test compiles and runs an ARM64 executable.
No performance comparison has been established.

## Current limitations

On Apple Silicon macOS, the experimental runtime compiler reads stdin and
program arguments after launch. It checks function bodies and emits ARM64
instructions for typed calls, recursion, mutable locals and branches.

```sh
target/release/fleonc runtime examples/runtime-clamp.fl -o clamp
echo 13 | ./clamp
target/release/fleonc runtime examples/runtime-flow.fl -o flow
./flow 9
```

These examples print 13 and 24. Standard input and argument conversion
errors exit with status 65. Checked integer arithmetic faults exit with
status 66. The runtime accepts up to eight parameters per function.
The evaluator and WebAssembly commands retain compile-time execution.
See [native targets](docs/PORTABILITY.md) and [roadmap](ROADMAP.md) for coverage.

## License

Apache-2.0. See [LICENSE](LICENSE).
