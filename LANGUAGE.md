# Fleon Language Specification

## Program structure

A program contains one `fn main() { ... }` entry point. Before `main`, declare
functions with typed parameters and a return type, such as
`fn double(value: Int) -> Int { return value * 2 }`. Supported types are
`Int`, `Bool`, `Text`, `Buffer`, and structural `Result<T, E>` and `Option<T>`
types built recursively from them. `IntResult` remains a compatibility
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
structures containing one. Automatic result propagation and pattern matching
are not yet provided.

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
inherited recursively: a `Result` or `Option` that contains a `Buffer` at any
depth is owned. A mutable owning binding can be reassigned from a fresh value,
releasing its previous storage. Passing one to an owning user-function
parameter moves it and later use by the caller is a compile-time error.
Returning one transfers ownership to the caller. The compiler inserts
recursive destruction at scope and function exits, including early returns,
break and continue, and clears moved values so outer cleanup is safe.
Loop-local values may move into functions and constructors; moving values
declared outside the innermost loop remains rejected.

Type identities are interned per program. Layouts are computed per target:
native code uses 64-bit pointers and WebAssembly uses 32-bit pointers. A
`Result` or `Option` is a one-byte tag followed by an aligned payload union
sized to its largest variant. Layout computation rejects unsupported pointer
widths, overflowing or excessive sizes, and nesting beyond the supported depth
limit.
Generated C includes static assertions for each type's size and alignment on
the selected target.

## Output

`print(value)` accepts `Int`, `Bool`, or `Text` and writes the value followed
by one line feed. Statements run in source order.

## Targets

The compiler lowers one typed IR to C and invokes the host C toolchain for a
native executable. WebAssembly lowers the same IR through freestanding C and
uses the host interface in `tools/run-wasm.mjs`. Target claims require a
passing hosted job for the exact revision.

## Unsupported features

Result/Option propagation and pattern matching, user-defined generic types,
structs and enums, references and borrowed parameters, broader heap
collections, user-facing unsafe code, concurrency, and implicit conversions
are not supported. The language remains experimental through the 0.x series.
