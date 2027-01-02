# Compiler checkpoint

## Latest local checkpoint

Native buffer growth uses tracked allocator resize, preserving the existing
buffer on failure. WebAssembly retains tracked allocate-copy-free growth.
Mutable borrowed parameters (`&mut T`) require a mutable local binding, can be
forwarded, and allow the callee to mutate a buffer through `bufferPush`.
Non-recursive user-defined enums now support unit or single-payload variants,
qualified construction, exhaustive `match`, checked target layouts, recursive
ownership, and cleanup across evaluator/native/WebAssembly.

The complete local gate passes strict fmt/Clippy, 55 Rust unit tests plus
compiler/debug/runtime integrations, 62/62 language fixtures on evaluator,
native, and WebAssembly, 8/8 memory tests including ASan/UBSan, generated
checks, 500 deterministic mutations, tool/package/release suites, and
byte-identical native rebuilds. Hosted verification for the enum change is
pending. The 15-run macOS arm64 benchmark series using user-defined mutable
borrows measured Fleon/Rust `-O2` at 7.697/7.181 ms (`buffer_accum`, peak RSS
18,160/19,360 KiB), 9.492/14.937 ms (`struct_grid`), and 37.201/26.655 ms
(`numeric_collatz`, with high Fleon variance). Broader performance wins remain
unproven. Next: generic user-defined types and broader enum payload shapes.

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

Remaining: escaping/local references, general loop-carried moves, generic
types, error-type conversion in `?`, general collections, recursive type
definitions, closures, FFI, concurrency and self-hosting.
