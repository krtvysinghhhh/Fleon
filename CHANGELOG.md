# Changelog

## Unreleased

- Added non-recursive user-defined enums with zero or one typed payload per
  variant, qualified constructors, exhaustive and unreachable-checked matching,
  checked target layouts, recursive ownership, and native/WebAssembly cleanup.
  Added evaluator/native/WebAssembly fixtures for payloads, boolean exhaustivity,
  owned payload moves, recursive-type diagnostics, and invalid arity.
- Added exclusive mutable borrowed parameters (`&mut T`, called with
  `&mut value`) for mutable local bindings. They lower to `T *` in C, support
  forwarding through user functions and mutation of owned buffers through
  `bufferPush`, and reject conflicting aliases and temporary mutable borrows.
  Read-only `&T` behavior remains covered, including owned temporary cleanup.
- Buffer capacity growth now uses a tracked resize in the native allocator,
  avoiding a second live buffer while preserving the original allocation on
  failure. WebAssembly retains tracked allocate-copy-free growth. Native and
  WebAssembly allocation-failure tests verify that failed growth preserves the
  old buffer and its contents.
- Re-measured the full benchmark suite on macOS arm64 (15 runs plus warmup)
  after routing buffer growth through a user-defined mutable borrow. Fleon
  `buffer_accum` measured 7.697 ms median and 18,160 KiB peak RSS versus Rust
  `-O2` at 7.181 ms and 19,360 KiB; Fleon `struct_grid` measured 9.492 ms
  versus 14.937 ms; Fleon `numeric_collatz` measured 37.201 ms versus
  26.655 ms. Fleon uses less peak RSS in `buffer_accum` and is faster on
  `struct_grid`, while losing runtime on the other two workloads; the numeric
  run had high variance. This does not establish a general performance win.
- Added reproducible Rust vs. Fleon benchmark suite (`benchmarks/run_benchmarks.py`,
  `benchmarks/workloads/`, `tests/test_benchmarks.py`) measuring runtime,
  variance, peak RSS, binary size, and compile time against `rustc -C opt-level=2`
  and `rustc -C opt-level=2 -C overflow-checks=on`.
- Added user-defined `struct` types with named fields, `Name { field: expr }`
  construction, `.field` access, cycle rejection, per-target C/Wasm layout and
  field-offset static assertions, recursive ownership and cleanup, and
  cross-backend/sanitizer/allocation-failure tests.
- Added read-only borrowed parameters (`&T`, explicit `&arg` call syntax)
  across parser, typed IR, IR verifier, evaluator, native C (`const T *`), and
  WebAssembly, with call-site aliasing checks, borrow forwarding, temporary
  borrow cleanup, and cross-backend/sanitizer/allocation-failure tests.
- Added a typed-IR structural verifier invoked after parsing and optimization,
  and asserted structural tag/payload offsets and scalar layouts in generated C.
- Added `match` pattern matching with exhaustive/unreachable checks, nested
  single-payload patterns, statement-block arms and owned pattern-binding
  cleanup across evaluator, native and WebAssembly.
- Added `?` propagation for structural `Result`/`Option` values with matching
  error types, owned operand moves and early-return cleanup.
- Added match/propagation cross-backend fixtures, ownership/sanitizer/
  allocation-failure coverage, and Windows CRLF normalization for fixture reads.
- Implemented general structural `Result<T, E>` and `Option<T>` layouts,
  constructors, inspection helpers and recursive owned-value cleanup across
  the evaluator, native backend and WebAssembly, with target layout assertions.
- Interned structural type identities and recursive ownership classification.

- Added branch ownership joins, loop-local moves, break and continue cleanup,
  and safe fresh-result reassignment.
- Fixed temporary buffer leaks, argument-order ownership checks, and
  WebAssembly index and allocation-width handling.

- Added generic result type syntax for the first supported instantiations,
  preserving `IntResult` as a compatibility alias.
- Added a uniquely owned heap `Buffer` with checked growth, recoverable
  allocation and bounds failures, return-value ownership transfer, and
  compiler-inserted cleanup.
- Added native and WebAssembly tracked allocators, deterministic allocation
  failure injection, leak/double-release detection, 2,000-cycle cleanup stress,
  and generated-code AddressSanitizer/UndefinedBehaviorSanitizer coverage.
- Added consuming owned parameters, generated move-and-clear lowering, callee
  cleanup, and compile-time use-after-move diagnostics.

- Added an opaque `IntResult` type with recoverable standard-input and checked
  arithmetic operations across native and WebAssembly runtimes.
- Added runtime conformance coverage for retrying after malformed and
  out-of-range input without restarting the program.
- Added exact-version local dependencies, transitive manifest locking, and
  dependency-cycle diagnostics to the package tool.
- Added filtered, parallel, timeout-bounded test execution and formatter
  idempotence and behavior-preservation tests.
- Added a Language Server Protocol service with compiler-backed unsaved-file
  diagnostics, workspace symbols and editing/navigation features, plus a VS
  Code client and syntax grammar.
- Added deterministic source-release archives, a source-inventory SBOM,
  provenance metadata, checksums, rebuild tests, and deterministic mutation
  testing in hosted verification.

- Unified parsing, semantic analysis, evaluation, native compilation, and
  WebAssembly around a shared typed IR.
- Made runtime compilation the default on macOS, Linux, and Windows hosts.
- Added cross-backend runtime input, recursion, control-flow, failure, and
  source-location conformance checks.
- Added constant folding and dead-branch removal with fault-preservation tests.
- Added debug builds with Fleon source mappings and inspectable locals.

- Added block-local bindings and conditional returns to compile-time functions.
- Added a bundled integer math module and native repeated-literal pooling.
- Added a native size benchmark, generated regression checks, CI configuration
  and a source-install compatibility guide.

- Added local module imports, a portable evaluator and a WebAssembly output target.
- Added project formatting, cross-backend language tests, local package builds with lock files, and a native reproducibility check.

- Emit ARM64 assembly directly for compile-time output on macOS.

- Fixed chained subtraction, arithmetic starting with a local binding, and comparisons starting with a function call.

- Allowed compile-time integer function calls inside arithmetic expressions.
- Added a limited compile-time integer function declaration and call form.
- Added diagnostics for duplicate declarations and invalid function calls.
- Rejected malformed function bodies before evaluating calls.
- Rejected trailing commas in function parameters and calls with explicit diagnostics.

## 0.0.25

- Added checked unary negation for integer literals and expressions.

## 0.0.24

- Added optional semicolon statement separators.

## 0.0.23

- Added `//` single-line comments.

## 0.0.22

- Reject command-line source paths without the `.fl` extension.

## 0.0.21

- Added `fleonc --help`.

## 0.0.20

- Added `fleonc --version`.

## 0.0.19

- Added boolean negation with `!`.

## 0.0.18

- Added integer less-than-or-equal and greater-than-or-equal comparisons.

## 0.0.17

- Added integer less-than and greater-than comparisons.

## 0.0.16

- Added compile-time integer inequality comparisons.

## 0.0.15

- Added multi-statement and nested conditional blocks.

## 0.0.14

- Added compile-time boolean `if` and `else` branch selection.

## 0.0.13

- Added compile-time integer equality comparisons.

## 0.0.12

- Added boolean literals and native boolean output.

## 0.0.11

- Added checked integer division and divide-by-zero diagnostics.

## 0.0.10

- Defined multiplication precedence over addition and subtraction.
- Added parenthesized precedence regression coverage.

## 0.0.9

- Added grouped integer expressions.

## 0.0.8

- Added checked integer multiplication.

## 0.0.7

- Added checked integer subtraction.

## 0.0.6

- Added immutable compile-time integer bindings using `let`.
- Added unknown-name diagnostics and binding coverage tests.

## 0.0.5

- Added ordered multi-statement `main` bodies.
- Preserved native code generation for text and integer output.

## 0.0.4

- Added integer literals and compile-time integer addition in `print`.
- Added overflow-safe arithmetic diagnostics and compiler tests.

## 0.0.3

- Replaced the syntax pattern matcher with a lexer and parser.
- Added tested byte-positioned diagnostics for malformed source.

## 0.0.2

- Defined the complete supported language subset in `LANGUAGE.md`.
- Defined the user-facing compiler diagnostic contract in `DIAGNOSTICS.md`.
- Recorded the native target and compatibility boundary without adding
  unsupported syntax.

## 0.0.1

- Added `fleonc`, a command-line compiler for the initial Fleon source subset.
- Added an integration test that compiles and runs an ARM64 macOS executable.
- Documented the supported syntax and current limitations.
