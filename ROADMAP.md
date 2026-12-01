# Roadmap

## v0.0.1 — native hello-world compiler

Completed locally after tests: parsing a constrained Fleon source program and producing a macOS ARM64 executable.

## v0.0.2 — language and diagnostics contract

Completed locally after documentation review: the exact current syntax,
behaviour, target boundary, and diagnostic expectations are defined in
`LANGUAGE.md` and `DIAGNOSTICS.md`.

## Next milestones

The compiler now parses declarations before `main` and evaluates typed calls
at compile time. Next: robust function bodies and runtime calls, followed by
modules, direct code generation, and target-independent tests.

1. Add expressions and typed local values after their semantics are specified.
3. Replace the C translation bridge with a direct backend after semantics are stable.
4. Add target-independent tests before making cross-platform claims.
