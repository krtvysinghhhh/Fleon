# Fleon Language Specification

## Program structure

A program contains one `fn main() { ... }` entry point. Before `main`, declare
functions with typed parameters and a return type, such as
`fn double(value: Int) -> Int { return value * 2 }`. Supported types are
`Int`, `Bool`, `Text`, `Buffer`, `IntResult`, `Result<Int, Int>`, and
`Result<Buffer, Int>`. `IntResult` remains a compatibility spelling for
`Result<Int, Int>`. Omitted annotations default to `Int`.
`IntResult` is an opaque result value: it cannot be printed or used with
operators directly.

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
zero and code 3 for overflow. `isOk(result)`, `valueOr(result, fallback)`, and
`errorCode(result)` inspect a result. `okInt(value)` and `errorInt(code)`
construct results. These operations do not yet provide general user-defined
result types or automatic propagation.

`Buffer` is the first heap-backed, uniquely owned runtime value. Programs
obtain it inside `Result<Buffer, Int>` with `bufferNew(capacity)`. A mutable
binding may be extended with `bufferPush(bufferResult, value)`, which returns
`Result<Int, Int>`. `bufferLen` borrows the buffer result and `bufferGet`
returns a recoverable integer result. Error code 5 means invalid or overflowing
capacity, 6 means allocation failure, and 7 means an invalid index.

Owned buffer results cannot be copied, printed, or compared. A mutable owning
binding can be reassigned from a fresh result, releasing its previous storage.
Passing one to an owning user-function parameter moves it and later use by the
caller is a compile-time error. Returning one transfers ownership to the
caller. The compiler inserts destruction at scope and function exits,
including early returns, break and continue. Loop-local values may move into
functions; moving values declared outside the innermost loop remains rejected.

Type identities are interned per program. The structural type parser accepts
nested `Result<T, E>` and `Option<T>` forms for analysis, but declarations
using an unsupported runtime layout produce a compile-time diagnostic. The
implemented result layouts remain `Result<Int, Int>` (also spelled
`IntResult`) and `Result<Buffer, Int>`.

## Output

`print(value)` accepts `Int`, `Bool`, or `Text` and writes the value followed
by one line feed. Statements run in source order.

## Targets

The compiler lowers one typed IR to C and invokes the host C toolchain for a
native executable. WebAssembly lowers the same IR through freestanding C and
uses the host interface in `tools/run-wasm.mjs`. Target claims require a
passing hosted job for the exact revision.

## Unsupported features

Arbitrary generic result instantiations and propagation, references, broader heap collections,
user-facing unsafe code, and implicit conversions are not supported. The
language remains experimental through the 0.x series.
