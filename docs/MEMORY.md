# Memory safety boundary

Fleon's first enforced ownership boundary covers `Result<Buffer, Int>`.
`Int`, `Bool`, immutable literal `Text`, and integer results are copyable.
A successful buffer result uniquely owns its allocation. Direct copies,
reassignment, comparison, and printing are compile-time errors. Passing one to
an owned user-function parameter or returning one transfers ownership; the
source becomes moved and any later use is a compile-time error.

`bufferLen` and `bufferGet` borrow without changing ownership. `bufferPush`
requires a mutable binding and mutates through a compiler-recognized exclusive
access. User-defined references and overlapping aliases are not exposed.

Every owning local starts in an empty state. Generated cleanup destroys live
buffers on lexical scope exit, normal function exit, and early return. Moving a
local into a return value clears the source before other locals are destroyed.
Destruction clears the representation, making compiler-inserted outer cleanup
safe after an earlier inner cleanup.

Capacity and byte-size arithmetic is checked. Growth allocates new storage,
copies initialized elements, and releases the old allocation only after the new
allocation succeeds. Allocation and bounds failures are results, not null
dereferences or process termination. Error codes are defined in LANGUAGE.md.

Native programs allocate through the tracked runtime in `src/io.c`.
WebAssembly uses the checked allocator imports in `tools/run-wasm.mjs`. Both
runtimes reject invalid or duplicate releases and fail execution if any owned
allocation remains after `main`. `FLEON_ALLOC_FAIL_AFTER` deterministically
injects allocation failure after the requested number of successful
allocations.

This is not yet a complete language-wide memory-safety claim. `Buffer` is the
only exposed owning heap type. Borrowed parameters, user-defined structs, general
references, nested owned collections, recursive values, closures, and FFI are
outside this verified boundary. The compiler conservatively rejects `break` or
`continue` in functions with live owned locals and rejects ownership moves
inside loops until cleanup and loop-carried state are encoded on those edges.
