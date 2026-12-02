# Diagnostics Contract

Fleon diagnostics are written for the person fixing the program.

## Rules

1. Every rejected source file exits with a non-zero status.
2. Compiler-originated messages begin with `fleonc:`.
3. Messages describe the expected supported form or the rejected text rule.
4. Diagnostics do not expose generated temporary-file paths.
5. A diagnostic is never treated as a substitute for a successful executable.

## Current examples

| Situation | Message meaning |
| --- | --- |
| No entry function | Explain that `fn main() { ... }` is expected. |
| Unsupported statement | State the one supported `print("text")` form. |
| Unsafe literal content | Explain that quote, backslash, and newline characters are not accepted yet. |

## Source locations

Internal diagnostics use deterministic zero-based UTF-8 byte offsets. Compiler
entry points translate these into the original canonical file path plus
one-based line and Unicode-scalar column, including errors in imported files.
Stable error codes and suggestions remain future work.
