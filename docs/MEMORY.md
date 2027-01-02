# Memory safety boundary

Fleon's enforced ownership boundary covers structural `Result<T, E>`,
`Option<T>`, and user-defined `struct` and enum values over `Int`, `Bool`,
`Text`, and `Buffer`, including nested wrappers and aggregates. `Int`, `Bool`,
immutable literal `Text`, and structural/struct/enum values that contain no `Buffer` are
copyable. `Buffer` itself is never directly declarable; it appears only inside
a `Result` or `Option` wrapper. Any structural, struct, or enum value that transitively
contains a `Buffer` is owned: direct copies, comparison, and printing are
compile-time errors. Copying or partially moving an owned struct field is
rejected, while reading copyable fields or borrowing owned fields (`&s.field`
or read-only builtins) is allowed. Mutable owners may
be reassigned from fresh values. Passing one to an owned user-function
parameter or constructor payload moves it, and returning one transfers
ownership; the source becomes moved and any later use is a compile-time
error. Read-only borrowed parameters (`param: &T`, called with `&arg`) lend
access without transferring ownership and are lowered to `const T *` in C.
Exclusive mutable borrowed parameters (`param: &mut T`, called with `&mut arg`)
are lowered to `T *` and require a mutable local binding. Mutable borrows may be
forwarded to another mutable parameter and allow mutable operations such as
`bufferPush` through the parameter. A mutable borrow cannot overlap another
borrow of the same local in one call. Borrowed owned parameters cannot be moved
or returned, and the callee never destroys them. Shared borrowed owned values
cannot be mutated. Shared borrows of temporaries (`&expr`) are destroyed by the
caller immediately after the call returns; mutable borrows of temporaries are
rejected. Moving or mutating a local in the same call where it is borrowed is
rejected at compile time.

`bufferLen` and `bufferGet` borrow without changing ownership. `bufferPush`
requires a mutable wrapper binding and mutates through a compiler-recognized
exclusive access. These operations accept `Result<Buffer, Int>` and
`Option<Buffer>`. `valueOr` and `errorOr` only copy payloads that contain no
owned resources; copying an owned payload out of its wrapper is rejected.
General references and disjoint-field borrow tracking are not supported.

Every owning local starts in an empty state. Generated cleanup recursively
destroys live buffers through the active tag of each nested `Result`, `Option`,
or enum on lexical scope exit, normal function exit, and early return. Moving
a local into a return value or constructor payload clears the source before
other locals are destroyed. Destruction clears the representation, making
compiler-inserted outer cleanup safe after an earlier inner cleanup. Each
interned structural type receives helpers generated from the program type
table, and generated C contains static assertions checking its size,
alignment, tag offset and size, and payload offset and size against the target
layout, along with scalar size and alignment.

A `match` scrutinee that owns resources is moved into the match. Owned values
bound by arm patterns take ownership from the matched payload, and any payload
left in the scrutinee is destroyed after the selected arm. Pattern bindings are
destroyed after their arm, and a move out of a binding clears it before outer
cleanup. The `?` operator moves its owned operand, transfers the unwrapped
payload to the caller, and releases all owned locals and temporaries on early
return, including active match-arm bindings. Loop control cannot cross a
match-arm block, so arm-scoped owners are never left for an outer loop cleanup
to handle.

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
the only exposed owning heap type. Patterns are limited to linear single-payload
structural nesting. Mutable borrows (`&mut`), escaping or local references,
user-defined enums and generics, general collections, recursive type
definitions, closures, and FFI are outside this verified boundary. Break and continue
destroy owners declared inside the exited loop. Loop-local moves are supported;
moving a value declared outside the innermost loop is rejected. Argument moves
are checked in evaluation order, and temporary owners used by read-only
builtins are destroyed after use.
