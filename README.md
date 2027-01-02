# Fleon

An experimental programming language and compiler with a typed intermediate representation, host-native executables, and WebAssembly output.

<p>
  <a href="https://github.com/krtvysinghhhh/Fleon/actions/workflows/verify.yml"><img src="https://github.com/krtvysinghhhh/Fleon/actions/workflows/verify.yml/badge.svg?branch=main" alt="Verify compiler"></a>
  <img src="https://img.shields.io/badge/status-experimental-7a5c2e" alt="Status">
  <img src="https://img.shields.io/badge/license-Apache--2.0-2f3a4a" alt="License">
</p>

## Overview

Fleon is a small systems-oriented language under active development. The compiler checks every function into a typed IR, lowers that IR through a C backend, and produces either a host-native executable or a freestanding WebAssembly module. The same frontend is used for evaluation, formatting, language-server diagnostics, and test tooling.

The project is intentionally narrow: it documents the subset it implements, verifies claims with hosted CI, and marks unsupported language features as unsupported.

## What is implemented

| Area | Status | Notes |
| --- | --- | --- |
| Frontend | Implemented | Lexer/parser, module loading, semantic checks, typed IR. |
| Native code generation | Implemented | Typed IR lowered to C, then compiled with the host C toolchain. |
| WebAssembly output | Implemented | Freestanding C lowering + `wasm-ld`; runs under the documented Node host. |
| Runtime subset | Implemented | Typed functions, recursion, locals, branches, loops, short-circuit logic, checked integer arithmetic, runtime input/args. |
| Recoverable values | Partial | Structural `Result<T, E>` and `Option<T>` layouts, constructors, inspection, `match` patterns, and `?` propagation, including nested wrappers; no user-defined generic types. |
| Owned heap buffer | Partial | `Buffer` inside `Result`/`Option` wrappers with recursive move checks, read-only borrowed parameters (`&T`), deterministic cleanup, and bounds/allocation failures; no general collections. |
| Tooling | Implemented | Formatter, fixture test runner, package lock/build helpers, reproducible source-release builder, minimal LSP/editor integration. |
| Debugging | Partial | `fleonc debug` emits line tables, frames, locals, and a macOS dSYM; stepping coverage is limited. |

## Example

```fleon
fn main() {
  print("Hello from Fleon")
}
```

Compile and run:

```sh
cargo build --release
./target/release/fleonc examples/hello.fl -o hello
./hello
```

Output:

```text
Hello from Fleon
```

A runtime example with arguments and mutable locals (`examples/runtime-flow.fl`):

```sh
./target/release/fleonc examples/runtime-flow.fl -o flow
./flow 9
```

Output:

```text
24
```

## Architecture

```mermaid
flowchart LR
    Source[.fl source + imports] --> Frontend[Parser / module loader]
    Frontend --> Check[Semantic analysis]
    Check --> IR[Typed IR]
    IR --> Opt[Optimizer]
    Opt --> Native[C backend -> host C compiler -> native executable]
    Opt --> Wasm[Freestanding C -> wasm-ld -> .wasm]
    IR --> Eval[Evaluator / tooling]
    IR --> LSP[LSP / formatter / assist]
```

## Language snapshot

Supported constructs (see [LANGUAGE.md](LANGUAGE.md) for the normative subset):

- `fn main()` entry point and typed functions with positional value, read-only (`&T`), and exclusive mutable (`&mut T`) arguments.
- `Int`, `Bool`, `Text`, `Buffer`, user-defined `struct` types, `IntResult`, and structural `Result<T, E>` / `Option<T>` types.
- `let` / `var`, assignment, blocks, `if`/`else`, `while`, `for ... in range(...)`, `break`, `continue`, `return`, `match`, and `?` propagation.
- Checked 64-bit integer arithmetic and boolean logic with short-circuit evaluation.
- `print`, `readInt`, `tryReadInt`, `argc`, `argInt`, checked arithmetic/result helpers, `Ok`/`Err`/`Some`/`None`, result/option inspection, `match` patterns, and `?`.
- Owned `Buffer` operations (`bufferNew`, `bufferTryNew`, `bufferPush`, `bufferLen`, `bufferGet`) with recursive move/cleanup rules.
- Relative file imports (`import "math/math.fl"`).

Not supported: general generics, user-defined enums, mutable borrows or escaping references, recursive types, general heap collections, user-facing FFI/unsafe, concurrency, and implicit conversions.

## Build from source

Requirements:

- Rust toolchain (Rust 1.88+ recommended; project uses the 2024 edition).
- A host C toolchain (`cc`/Clang/GCC depending on platform).
- Python 3.11+ for project tools and test runners.
- Node.js for WebAssembly execution tests.
- For WebAssembly builds: a compatible `wasm-ld` / clang toolchain (`WASM_CC`, `WASM_LD` can override).

```sh
cargo build --release
export FLEONC="$PWD/target/release/fleonc"
```

## Quick start

```sh
# native compile + run
./target/release/fleonc examples/hello.fl -o /tmp/hello
/tmp/hello

# evaluate without native compilation
./target/release/fleonc eval examples/hello.fl

# WebAssembly (requires WASM toolchain + node)
./target/release/fleonc wasm examples/hello.fl > /tmp/hello.wasm
node tools/run-wasm.mjs /tmp/hello.wasm
```

## Development and verification

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --release --locked

python3 tests/test_runtime_backends.py
python3 tests/test_memory_backends.py
python3 tools/fleon.py test tests/language --backend eval
python3 tools/fleon.py test tests/language --backend native
python3 tools/fleon.py test tests/language --backend wasm
```

The full hosted CI gate is defined in [`.github/workflows/verify.yml`](.github/workflows/verify.yml).

## Supported platforms

| Platform | Native runtime | WebAssembly (Node host) | Notes |
| --- | --- | --- | --- |
| macOS ARM64 | Verified in hosted CI (selected cases) | Verified in hosted CI | Native fixture suite runs on `Darwin arm64` in CI. |
| Linux x86-64 | Verified in hosted CI | Verified in hosted CI | ARM64 Linux is not hardware/emulator verified. |
| Windows x86-64 | Runtime conformance in hosted CI | Runtime conformance in hosted CI | Windows ARM64 is unverified. |

Target claims apply only to the exact commit and boundary documented by passing CI. See [docs/PORTABILITY.md](docs/PORTABILITY.md).

## Documentation

- [Language specification](LANGUAGE.md)
- [Architecture](ARCHITECTURE.md)
- [Diagnostics](DIAGNOSTICS.md)
- [Portability and targets](docs/PORTABILITY.md)
- [Memory model boundary](docs/MEMORY.md)
- [Editor / LSP integration](docs/EDITOR.md)
- [Release process](docs/RELEASING.md)
- [Compatibility](COMPATIBILITY.md)
- [Roadmap](ROADMAP.md)
- [Engineering checkpoint](ENGINEERING.md)
- [Security policy](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

## Known limitations

- Experimental 0.x language; syntax and diagnostics may change.
- No general heap collections, borrowing/lifetimes, generics, or user-facing FFI.
- Error recovery and matching cover structural `Result`/`Option` values; custom error enums and error-type conversion in `?` are not supported.
- Native debug stepping assertions are limited; WebAssembly debugging is not a product feature.
- Not suitable for processing untrusted source code or for production use.

## Security

See [SECURITY.md](SECURITY.md). Report suspected vulnerabilities privately to the repository maintainers.

## License

Apache-2.0. See [LICENSE](LICENSE).
