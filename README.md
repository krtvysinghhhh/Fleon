# Fleon

Fleon is an experimental, native-compiled programming language. Its initial direction is a small, safe core with a clear path to richer systems programming features.

## Current prototype

`fleonc` compiles the supported Fleon subset into a host-native executable:

```fleon
fn main() {
  print("Hello from Fleon")
}
```

One frontend parses and checks every function into a typed IR. The optimizer
feeds native and WebAssembly lowering, while the evaluator supports offline
tooling and tests.

The supported language subset and diagnostic expectations are defined in
[LANGUAGE.md](LANGUAGE.md) and [DIAGNOSTICS.md](DIAGNOSTICS.md).

### Build and use

```sh
cargo build --release
./target/release/fleonc examples/hello.fl -o hello
./hello
```

For a conditional example, compile `examples/conditions.fl`; it prints `B`.
`examples/runtime-flow.fl` demonstrates typed runtime functions, recursion,
arguments, mutable locals, loops, and short-circuit conditions.
`examples/recover-input.fl` demonstrates retrying after invalid input with a
typed `IntResult`.
[examples/owned-buffer.fl](examples/owned-buffer.fl) performs real heap
allocation, capacity growth, ownership transfer through a return value,
recoverable bounds handling, and deterministic cleanup on native and
WebAssembly targets. The enforced boundary is specified in
[docs/MEMORY.md](docs/MEMORY.md).

### Verify

The portable evaluator runs a Fleon source file with `fleonc eval file.fl`.
For WebAssembly, run `fleonc wasm file.fl > program.wasm` and
`node tools/run-wasm.mjs program.wasm`. The module exports memory and
`fleon_main()` and imports the runtime functions implemented by the host.
Both native and WebAssembly backends execute runtime values and control flow.

Project tools require Python 3.11+. After building, set
`export FLEONC="$PWD/target/release/fleonc"`. Examples:

```sh
python3 tools/fleon.py fmt --check tests/language/project/main.fl
python3 tools/fleon.py test tests/language --backend wasm --jobs 4
python3 tools/fleon.py lock tests/language/project/Fleon.toml
python3 tools/fleon.py build --locked tests/language/project/Fleon.toml
python3 tools/fleon.py verify-build tests/language/project/main.fl
```

The formatter normalizes line indentation and trailing whitespace and is
checked for idempotence and behavior preservation. The test runner compares a
Fleon program against its sibling `.out` file or checks a diagnostic substring
from a sibling `.err` file. It supports `--filter`, bounded parallel `--jobs`,
per-process `--timeout`, and the `eval`, `native`, and `wasm` backends. Hosted
CI verifies native execution on its named macOS, Linux, and Windows runners.
Packages use confined local source directories. Dependencies may use a legacy
path string or `{ path = "directory", version = "=1.2.3" }`; only exact
semantic versions are currently accepted. Commit the manifest, sources and
lock file together. The lock recursively covers project and dependency sources
and manifests, and dependency cycles are rejected.
The reproducibility command compares two builds on the same machine and toolchain.

Editor integration is documented in [docs/EDITOR.md](docs/EDITOR.md). The
dependency-free language server provides compiler diagnostics for unsaved
documents plus completion, hover, navigation, references, rename, symbols,
workspace search, and formatting. A minimal VS Code client and Fleon syntax
grammar are included under `editors/vscode`.

The release process and its limits are documented in
[docs/RELEASING.md](docs/RELEASING.md). `release/build.py` creates a
deterministic source archive, source-inventory SBOM, provenance record, and
checksum manifest from the committed tree.

```sh
cargo test
file hello
```

### Verification

Run `cargo fmt --check`, strict Clippy, `cargo test`, and a release build before
publishing changes. Runtime conformance also runs against native and Wasm.

## Current limitations

Normal compilation reads stdin and program arguments after launch and supports
typed calls, recursion, mutable locals, branches, and loops.

```sh
target/release/fleonc examples/runtime-clamp.fl -o clamp
echo 13 | ./clamp
target/release/fleonc examples/runtime-flow.fl -o flow
./flow 9
```

These examples print 13 and 24. Standard input and argument conversion
errors exit with status 65. The `tryReadInt` and checked `try*` arithmetic APIs
instead return an inspectable `IntResult`. Other checked integer arithmetic
faults exit with status 66. `fleonc debug` creates an unoptimized native binary
with source mappings and inspectable locals. General result types and
propagation, heap collections, a memory model, and user-facing FFI remain
unsupported.
See [native targets](docs/PORTABILITY.md) and [roadmap](ROADMAP.md) for coverage.

## License

Apache-2.0. See [LICENSE](LICENSE).
