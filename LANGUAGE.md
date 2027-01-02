# Fleon Language Specification

## Program structure

A program contains one `fn main() { ... }` entry point. Top-level declarations
may define functions, `struct` types, and enums in any order (for example
`struct Point { x: Int, y: Int }`, `enum Message { Quit, Number(Int) }`, and
`fn double(value: Int) -> Int { return value * 2 }`). Parameters may also be
borrowed using `&T` or `&mut T`, called explicitly with `&expr` or
`&mut expr`. Supported types are
`Int`, `Bool`, `Text`, `Buffer`, user-defined `struct` and enum types, and
structural `Result<T, E>` and `Option<T>` types built recursively from them.
Structs must
declare at least one field (up to 64), may not be recursive (directly or
through wrappers), and are constructed with `Name { field: expr, ... }` and
accessed with `value.field`. An enum has between 1 and 64 variants, each with
zero or one positional payload, and is constructed with `Name.Variant` or
`Name.Variant(value)`. Recursive enum definitions are rejected. `IntResult`
remains a compatibility
spelling for `Result<Int, Int>`. `Buffer` must be wrapped in `Result` or
`Option` (directly or through nested wrappers); a bare `Buffer` annotation is
rejected. Omitted annotations default to `Int`. Structural values cannot be
printed or used with operators directly.

Functions execute at runtime and support positional arguments, recursion,
immutable `let`, mutable `var`, assignments, early returns, and nested blocks.
Bindings inside a block are private to that block. Every non-entry function
must return a value on every reachable path. Call depth is limited to 256.
The compiler validates all declarations, including unused functions.

## Source files and modules

Fleon source files use the `.fl` extension and UTF-8 text. A leading line such
as `import "math/math.fl"` loads declarations relative to the importing file.
Imported functions share one program-wide namespace. Each canonical file is
loaded once. Import cycles, missing files, duplicate functions, and entry
points in imported files are errors. Imports must precede declarations.

Whitespace outside text is insignificant. Semicolons are optional. `//`
starts a line comment. Text literals may not contain quotes, backslashes, line
feeds, or carriage returns. Escape sequences are not supported.

## Expressions and control flow

Integer arithmetic uses checked signed 64-bit `+`, `-`, `*`, and `/`.
Multiplication and division bind more tightly than addition and subtraction.
Operators at the same precedence evaluate left to right. Overflow, division
by zero, and `Int.min / -1` terminate with status 66.

Comparisons produce `Bool`. `!`, `&&`, and `||` require booleans. `&&` and
`||` short-circuit, so the skipped expression has no observable effects.
`if` and optional `else` choose one runtime branch. `while` repeats while its
condition remains true. `for name in range(start, end)` is half-open. `break`
and `continue` affect the nearest loop.

`readInt()` reads one signed decimal integer from standard input. `argc()`
returns the number of user arguments. `argInt(index)` converts an argument.
Invalid input or arguments terminate with status 65.

`tryReadInt()` returns an `IntResult` instead of terminating. Invalid syntax
or range is error code 2 and consumes the rest of that input line, allowing a
later call to continue; end of input is code 1. `tryAdd`, `trySub`, and
`tryMul` return code 3 on overflow. `tryDiv` returns code 4 for division by
zero and code 3 for overflow. `okInt(value)` and `errorInt(code)` construct
`Result<Int, Int>`. `Ok(value)`, `Err(error)`, `Some(value)`, and `None`
construct structural values. `Some` infers `Option<T>` from its payload when
there is no expected type; `Ok`, `Err`, and `None` require an expected type
from a binding annotation, parameter, return type, or enclosing constructor
and report a diagnostic when it is missing.

`isOk(value)`, `isErr(value)`, `isSome(value)`, `isNone(value)`, and
`errorCode(result)` inspect values; `errorCode` requires a `Result` whose
error type is `Int`. `valueOr(resultOrOption, fallback)` extracts the success
or `Some` payload and `errorOr(result, fallback)` extracts the error payload.
Both require a copyable payload and reject owned payloads such as `Buffer` or
structures containing one.

`match value { pattern => expression, ... }` evaluates the first arm whose
pattern matches. Patterns are `_`, a binding name, integer, boolean, or text
literals (including negative integer literals), `Ok(pattern)`, `Err(pattern)`,
`Some(pattern)`, `None`, and qualified enum variants such as `Message.Quit` or
`Message.Number(pattern)`. Arms must be exhaustive for booleans, results,
options, and enums, and an arm that can never match after earlier arms is
rejected. An arm body is either an expression or a
`{ ... }` block with statements followed by a final expression; a block whose
statements end in `return` is accepted when the result type is already known
from an expected type or an earlier arm. `break` and `continue` cannot cross a
match-arm block. When the scrutinee is owned, matching moves it, owned payload
bindings take ownership from it, and any remaining payload is destroyed after
the selected arm.

`expression?` unwraps the success payload of a `Result` or the payload of an
`Option`. If the value is `Err` or `None`, the enclosing value function returns
that failure immediately. For a `Result` operand, the function result must be a
`Result` with the same error type; for an `Option` operand, it must be an
`Option`. Owned wrappers and unwrapped payloads are moved rather than copied.

`Buffer` is the heap-backed, uniquely owned runtime value. Programs obtain
`Result<Buffer, Int>` with `bufferNew(capacity)` and `Option<Buffer>` with
`bufferTryNew(capacity)`; the latter reports any allocation failure as `None`.
A mutable owning binding may be extended with
`bufferPush(buffer, value)`, which returns `Result<Int, Int>`; `bufferLen`
borrows the buffer and `bufferGet` returns a recoverable integer result. These
operations accept both `Result<Buffer, Int>` and `Option<Buffer>`. Error code 5
means invalid or overflowing capacity, 6 means allocation failure, and 7 means
an invalid index. `bufferLen` reports zero for an absent buffer, and `bufferGet`
or `bufferPush` on an absent buffer returns its stored error code, or 1 for
`None`.

Owned structural values cannot be copied, printed, or compared. Ownership is
inherited recursively: a `Result`, `Option`, `struct`, or enum that contains a `Buffer`
at any depth is owned. Reading a copyable field from a struct copies that field;
owned struct fields cannot be copied or partially moved out, but may be
inspected by read-only builtins or borrowed via `&s.field`. A mutable owning binding can be reassigned from a fresh value,
releasing its previous storage. Passing one to an owning user-function
parameter moves it and later use by the caller is a compile-time error.
Passing `&value` to a read-only borrowed parameter (`&T`) lends access for the
duration of the call without moving ownership; it may be forwarded via
`&param`, read repeatedly (including across loop iterations), and cannot be
moved, mutated, or returned as owned. Passing `&temp` for an owned temporary
destroys it after the call returns. Passing `&mut value` to an exclusive
mutable borrowed parameter (`&mut T`) requires a mutable local binding. The
callee may use mutable operations such as `bufferPush` through that parameter
and may forward it as `&mut param`. A mutable borrow cannot overlap another
borrow of the same local in the same call. Moving or mutating a local while it
is borrowed is rejected at compile time. Mutable borrows of temporary values
are rejected.
Returning one transfers ownership to the caller. The compiler inserts
recursive destruction at scope and function exits, including early returns,
`?` propagation, match arm exits, break and continue, and clears moved values
so outer cleanup is safe. Owned values bound by match patterns are destroyed
after their arm, and moved scrutinees or operands are cleared before outer
cleanup.
Loop-local values may move into functions and constructors; moving values
declared outside the innermost loop remains rejected.

Type identities are interned per program. Layouts are computed per target:
native code uses 64-bit pointers and WebAssembly uses 32-bit pointers. A
`Result` or `Option` is a one-byte tag followed by an aligned payload union
sized to its largest variant. Layout computation rejects unsupported pointer
widths, overflowing or excessive sizes, and nesting beyond the supported depth
limit.
Generated C includes static assertions for each structural and enum type's size,
alignment, tag offset and size, and payload offset and size (and each struct's
size, alignment, and field offsets), plus scalar size and alignment, on the
selected target.

## Output

`print(value)` accepts `Int`, `Bool`, or `Text` and writes the value followed
by one line feed. Statements run in source order.

## Targets

The compiler lowers one typed IR to C and invokes the host C toolchain for a
native executable. WebAssembly lowers the same IR through freestanding C and
uses the host interface in `tools/run-wasm.mjs`. Target claims require a
passing hosted job for the exact revision.

## Unsupported features

User-defined generic types, enum variants with multiple payload fields,
recursive enum or struct definitions, local or returned references, broader
heap collections, error-type conversion in `?`, user-facing unsafe code,
concurrency, and implicit conversions are not supported. The language remains
experimental through the 0.x series.
