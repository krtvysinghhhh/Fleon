# Compiler checkpoint

The typed IR now has a structural verifier that re-checks types, locals, calls,
patterns, propagation and drop operations after parsing and optimization, and
generated C asserts structural size, alignment, tag and payload layout plus
scalar layouts for each target. Structural `Result<T, E>` and `Option<T>` values
remain implemented over `Int`, `Bool`, `Text`, and `Buffer`, including nested
wrappers.

Pattern matching (`match`) and automatic propagation (`?`) are now implemented
across the evaluator, native executable and WebAssembly. Match arms support
nested single-payload patterns, bindings, literal patterns, exhaustiveness and
unreachable-arm checks, expression or statement-block bodies, and moving owned
scrutinees and bindings with arm cleanup. `?` propagates `Err` or `None` from
value functions with matching wrapper result types and moves owned wrappers and
payloads. The local gate passes: strict fmt/clippy, 54 Rust unit tests plus
integration tests, 37 language cases per backend, generated checks, deterministic
source mutations, tooling suites, allocation-failure injection and sanitizer
memory checks. Hosted verification for the updated checkpoint is pending.

Remaining: borrowed parameters and references, general loop-carried moves,
user-defined structs/enums and generic types, error-type conversion in `?`,
general collections, recursive type definitions, closures, FFI, concurrency and
self-hosting.
