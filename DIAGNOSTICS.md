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

Source spans, error codes, and suggestions are planned after the lexer and
parser milestones. They are intentionally not claimed by v0.0.2.
