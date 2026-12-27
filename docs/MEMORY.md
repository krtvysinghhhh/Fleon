# Memory safety boundary

Fleon's enforced ownership boundary covers structural `Result<T, E>` and
`Option<T>` values over `Int`, `Bool`, `Text`, and `Buffer`, including nested
wrappers. `Int`, `Bool`, immutable literal `Text`, and structural values that
contain no `Buffer` are copyable. `Buffer` itself is never directly
declarable; it appears only inside a `Result` or `Option` wrapper. Any
structural value that transitively contains a `Buffer` is owned: direct
copies, comparison, and printing are compile-time errors. Mutable owners may
be reassigned from fresh values. Passing one to an owned user-function
parameter or constructor payload moves it, and returning one transfers
ownership; the source becomes moved and any later use is a compile-time
error.

`bufferLen` and `bufferGet` borrow without changing ownership. `bufferPush`
requires a mutable wrapper binding and mutates through a compiler-recognized
exclusive access. These operations accept `Result<Buffer, Int>` and
`Option<Buffer>`. `valueOr` and `errorOr` only copy payloads that contain no
owned resources; copying an owned payload out of its wrapper is rejected.
User-defined references and overlapping aliases are not exposed.

Every owning local starts in an empty state. Generated cleanup recursively
destroys live buffers through the active tag of each nested `Result` or
`Option` on lexical scope exit, normal function exit, and early return. Moving
a local into a return value or constructor payload clears the source before
other locals are destroyed. Destruction clears the representation, making
compiler-inserted outer cleanup safe after an earlier inner cleanup. Each
interned structural type receives helpers generated from the program type
table, and generated C contains static assertions checking its size and
alignment against the target layout.

Capacity and byte-size arithmetic is checked. Growth allocates new storage,
copies initialized elements, and releases the old allocation only after the new
allocation succeeds. Allocation and bounds failures are results, not null
dereferences or process termination. Error codes are defined in LANGUAGE.md.

Native programs allocate through the tracked runtime in `src/io.c`.
WebAssembly uses the checked allocator imports in `tools/run-wasm.mjs`. Both
runtimes reject invalid or duplicate releases and fail execution if any owned
allocation remains after `main`. `FLEON_ALLOC_FAIL_AFTER` deterministically
injects allocation failure after the requested number of successful
allocations. Allocation failure inside a nested owned structure leaves it in a
valid empty state that is still destroyed safely.

This is not yet a complete language-wide memory-safety claim. `Buffer` remains
the only exposed owning heap type. Borrowed parameters, user-defined structs
and enums, general collections, references, recursive type definitions,
closures, and FFI are outside this verified boundary. Break and continue
destroy owners declared inside the exited loop. Loop-local moves are supported;
moving a value declared outside the innermost loop is rejected. Argument moves
are checked in evaluation order, and temporary owners used by read-only
builtins are destroyed after use.
