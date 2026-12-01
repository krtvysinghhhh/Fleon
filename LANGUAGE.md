# Fleon Language Specification

## Experimental functions

Before `main`, declare functions with typed parameters and a return type:
`fn double(value: Int) -> Int { return value * 2 }`. Supported types are
`Int`, `Bool`, and `Text`. The default for omitted annotations is `Int`.
Calls in value and integer-expression positions are evaluated at compile time. This initial subset
supports positional arguments, local `let` bindings and nested `if`/`else`
blocks. Bindings inside a block are private to that block. A function must
produce a return value on its selected path. The compile-time evaluator
evaluates both branches and subsequent expressions, then uses the first
return on the selected path. Function call depth is limited to 64.
Duplicate function or parameter names, unknown calls, and wrong argument counts
are compile errors. Argument and return types must match exactly.

This document describes the current experimental subset. Unsupported syntax
is rejected by the compiler.

## Source files

A leading line such as `import "math/math.fl"` loads declarations relative
to the importing file. Imported functions share one program-wide namespace.
Each canonical file is loaded once. Import cycles, missing files, duplicate
function names, and entry points in imported files are errors.

Fleon source files use the `.fl` extension and UTF-8 text. A program contains
one entry-point function:

```fleon
fn main() {
  print("Hello from Fleon")
}
```

Whitespace outside a string is insignificant. The opening `fn main() {` and
the final `}` may be separated by whitespace. The function body currently
may contain `let`, `print`, and compile-time conditional statements.

## Values

Arithmetic operators of equal precedence evaluate from left to right.
For example, `20 - 4 * 2 - 3` produces `9`.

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

Each `print` call is a statement; statements run in source order. Semicolons
are optional.

Values may be bound with `let name = expression` and read later. A name must
be defined before use. Bindings are immutable and evaluated at compile time.

## Rejected input

Modules, runtime calls, loops, unsafe operations, and implicit conversions are
not supported. The compiler rejects unsupported forms.

## Native target

The compiler targets Apple Silicon macOS. It asks Apple Clang to create
an optimized ARM64 Mach-O executable. The generated executable does not need a
Fleon runtime.

## Stability promise

The language is experimental; compatibility guarantees have not been defined.
