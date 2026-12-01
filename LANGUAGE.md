# Fleon Language Specification

## Experimental functions

Before `main`, declare functions with typed parameters and a return type:
`fn double(value: Int) -> Int { return value * 2 }`. Supported types are
`Int`, `Bool`, and `Text`. The default for omitted annotations is `Int`.
Calls in value positions are evaluated at compile time. This initial subset
supports a single return expression and positional arguments; recursive calls,
multi-statement function bodies, and modules are not supported.
Duplicate function or parameter names, unknown calls, and wrong argument counts
are compile errors. Argument and return types must match exactly.

This document defines the supported Fleon language in v0.0.2. Any feature not
defined here is unsupported; the compiler must reject it rather than guessing.

## Source files

Fleon source files use the `.fl` extension and UTF-8 text. A program contains
one entry-point function:

```fleon
fn main() {
  print("Hello from Fleon")
}
```

Whitespace outside a string is insignificant. The opening `fn main() {` and
the final `}` may be separated by whitespace. The function body currently
contains one or more calls to `print`.

## Values

Supported values are text literals and signed 64-bit integer literals. Text
literals may not contain a double quote, a backslash, a line feed, or a
carriage return. Escape sequences are not supported yet.

Boolean literals are `true` and `false`. They may be printed but are not
implicitly converted to integers or text.

Integer equality uses `==` and evaluates to a boolean.

`if` accepts a boolean condition and selects a statement block at compile
time. An optional `else` block supplies the false branch. Blocks may contain
multiple statements or nested conditionals.

Integer addition, subtraction, and multiplication use `+`, `-`, and `*`, such
as `print(6 * 7)`.
Integer expressions are evaluated at compile time; overflow is rejected.

## Output

`print("text")` writes the text followed by one line feed. Output is
deterministic.

Each `print` call is a statement; statements run in source order. A semicolon
is not currently required or accepted between them.

Integer values may be bound with `let name = expression` and read by a later
`print(name)`. A name must be defined before it is read. Bindings are immutable
and their expressions are evaluated at compile time in v0.0.6.

## Rejected input

Variables, numbers, expressions, comments, additional functions, additional
statements, imports, unsafe operations, and implicit conversions are not part
of v0.0.2. The compiler rejects them instead of silently changing meaning.

## Native target

The v0.0.2 compiler targets Apple Silicon macOS. It asks Apple Clang to create
an optimized ARM64 Mach-O executable. The generated executable does not need a
Fleon runtime.

## Stability promise

This document is the complete v0.0.2 contract. Later versions may add syntax,
but they will not change the documented meaning of a valid v0.0.2 program
without a major-version migration process.
