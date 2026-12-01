# Fleon

Fleon is an experimental, native-compiled programming language. Its initial direction is a small, safe core with a clear path to richer systems programming features.

## v0.0.2 — working macOS ARM64 compiler

`fleonc` currently compiles one complete Fleon program shape into a native macOS ARM64 executable:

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

### Verify

```sh
cargo test
file hello
```

### Verified locally for v0.0.2

On an Apple Silicon Mac running macOS, `cargo fmt --check`, three parser unit
tests, and one end-to-end compiler test passed. The end-to-end test verified
that the generated executable is Mach-O ARM64 and that it prints its expected
output. These checks validate this limited milestone only; they are not a
general performance benchmark.

## Current limitations

This is a deliberately narrow milestone, not a general-purpose language yet. It supports only `fn main()` containing one `print("text")` statement. It requires macOS on Apple Silicon and Apple Clang. There is no type system, memory model, standard library, optimizer, package manager, cross-platform backend, or performance claim beyond compiling the demonstrated program with Clang's `-O2` flag.

## License

Apache-2.0. See [LICENSE](LICENSE).
