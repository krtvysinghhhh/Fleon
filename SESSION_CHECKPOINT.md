# Compiler checkpoint

General structural `Result<T, E>` and `Option<T>` values are now implemented over
`Int`, `Bool`, `Text`, and `Buffer`, including nested wrappers. The program type
table computes checked native (64-bit pointer) and WebAssembly (32-bit pointer)
layouts and generated C asserts each type's size and alignment. Constructors
(`Ok`, `Err`, `Some`, `None`), inspection helpers (`isOk`, `isErr`, `isSome`,
`isNone`, `errorCode`, `valueOr`, `errorOr`), and buffer operations over both
owned wrapper shapes work across the evaluator, native executable and
WebAssembly. Ownership is inherited recursively; cleanups destroy active
payloads through nested tags and clear moved values.

Branch ownership joins, loop-local moves, break/continue cleanup, fresh-result
reassignment, temporary destruction, argument-order diagnostics and large Wasm
indexes remain in place. The local gate passes: strict fmt/clippy, all Rust
unit/integration tests, 23 language cases per backend, generated checks,
deterministic source mutations, tooling suites, allocation-failure injection
and sanitizer memory checks. Hosted verification is pending.

Remaining: result/option propagation and pattern matching, borrowed parameters
and references, general loop-carried moves, user-defined structs/enums,
general collections, recursive type definitions, and concurrency. The GitHub
CLI credential remains invalid, so hosted Actions inspection was unavailable.
