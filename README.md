# Fleon

Fleon is an experimental, native-compiled programming language. Its initial direction is a small, safe core with a clear path to richer systems programming features.

## Current prototype — ARM64 macOS compiler

`fleonc` compiles a limited Fleon subset into a native macOS ARM64 executable:

```fleon
fn main() {
  print("Hello from Fleon")
}
```

It validates the supported source form, generates a small C translation unit, and invokes Apple Clang with `-arch arm64 -O2`. The resulting program is a Mach-O ARM64 executable; `fleonc` itself is a Rust command-line compiler.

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

```sh
cargo test
file hello
```

### Verification

Run `cargo fmt --check`, `cargo test`, and `cargo build --release` before
publishing changes. The integration test compiles and runs an ARM64 executable.
No performance comparison has been established.

## Current limitations

This is an early language prototype. Functions have one return expression and
execute at compile time. It requires Apple Silicon macOS and Apple Clang. It
does not yet have a memory model, standard library, package manager, direct
backend, or cross-platform support.

## License

Apache-2.0. See [LICENSE](LICENSE).
