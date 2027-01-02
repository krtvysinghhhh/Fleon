# Compiler checkpoint

## Latest verified local change

Native `Buffer` capacity growth now calls the tracked allocator resize instead
of holding old and new buffers at once. A failed resize leaves the old pointer,
length, capacity, and contents intact. WebAssembly uses tracked
allocate-copy-free growth. `tests/test_memory_backends.py` passes 8/8, including
allocation-failure coverage for both backends. The full local gate passes strict
fmt/Clippy, 55 Rust unit tests and compiler/debug/runtime integrations,
generated checks, 500 deterministic mutations, tooling and release/package
suites, and 52/52 language fixtures on evaluator, native, and WebAssembly.
`buffer_accum` on this macOS arm64 host measured 5.621 ms and 18,160 KiB peak
RSS for Fleon versus 7.323 ms and 19,360 KiB for Rust `-O2`; `struct_grid` was
9.502 vs 14.628 ms, while `numeric_collatz` was 33.928 vs 25.553 ms (7 runs
plus warmup). These results are specific to three workloads. `verify-build`
produced byte-identical native outputs. Next: mutable borrowed parameters
(`&mut T`) with exclusive-access checks and native/Wasm parity.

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
payloads. The latest local gate passes: strict fmt/clippy, 55 Rust unit tests
plus compiler/debug/runtime integrations, 52 language cases per backend,
generated checks, deterministic source mutations, tooling suites,
allocation-failure injection and sanitizer memory checks. Hosted verification
for this update is pending.

Read-only borrowed parameters (`&T`, called explicitly with `&arg`) are now
implemented across parser, typed IR, IR verifier, evaluator, native C (`const T *`),
and WebAssembly. Borrowed parameters allow inspecting owned `Result`/`Option`
wrappers without moving ownership, forwarding borrows (`&param`), borrowing
across loop iterations, and borrowing owned temporaries (dropped by the caller
after the call). Call-site aliasing checks reject moving or mutating a local
while it is borrowed in the same call, and borrowed owned parameters cannot be
moved, mutated, or returned.

User-defined `struct` types (`struct Name { field: Type, ... }`, construction
`Name { field: expr }`, and `.field` access) are now implemented across lexer,
parser, type table, IR verifier, evaluator, native C, and WebAssembly. Structs
support forward references, out-of-order field initialization with source-order
evaluation, cycle rejection, per-target size/alignment/field-offset static
assertions, recursive ownership inheritance and cleanup, and field borrowing
(`&s.field`).

Remaining: mutable borrows (`&mut`), escaping/local references, general
loop-carried moves, user-defined enums and generic types, error-type
conversion in `?`, general collections, recursive type definitions, closures,
FFI, concurrency and self-hosting.
