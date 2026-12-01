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

1. Specify and implement robust function bodies, runtime values, and calls.
2. Add modules and a tested error model.
3. Define memory safety and explicit FFI boundaries.
4. Extend the ARM64 assembly backend beyond compile-time output and add target-independent tests.
5. Expand target support and tooling with platform-specific verification.
