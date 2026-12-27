# Engineering progress

Updated: 2026-12-27
Branch: `dev/language-core` (based on `main` at `61319d48f965ce1b346c5e538937aeaa640400cb`)

## Completed in this checkpoint

- Added a deterministic structural type table and layout engine in `src/types.rs`
  for `Int`, `Bool`, `Text`, `Buffer`, `Result<T, E>`, and `Option<T>`:
  checked arithmetic, nesting depth limit 64, size limit, pointer-width
  validation for native (8 bytes) and WebAssembly (4 bytes).
- Generalized parser materializability: declarations accept all structural
  layouts with `Buffer` required inside a `Result`/`Option` wrapper. Added
  context-driven constructors `Ok`, `Err`, `Some`, `None`, predicates `isOk`,
  `isErr`, `isSome`, `isNone`, `errorCode`, copy-only `valueOr`/`errorOr`, and
  `bufferTryNew` returning `Option<Buffer>`.
- Generalized the evaluator to structural tagged values and recursive cleanup.
- Generalized C lowering to emit per-type tagged structs, constructors,
  predicates, buffer-wrapper operations, static assertions for target size and
  alignment, and recursive destruction helpers; `bufferPush`, `bufferLen` and
  `bufferGet` accept `Result<Buffer, Int>` and `Option<Buffer>`.
- Extended move checking to constructor payloads and recursively owned
  wrappers; `valueOr`/`errorOr` reject copying owned payloads.
- Added cross-backend fixtures `structural-types` and `structural-owned`
  (including nested owned temporaries passed to borrowed builtins), and
  diagnostics fixtures for constructor context, constructor mismatch, option
  context, owned `valueOr`, nested moves, constructor-move rejection, predicate
  mismatch, and `errorCode` mismatch. Updated `unsupported-layout` to the bare-`Buffer` rule.
- Updated `LANGUAGE.md`, `docs/MEMORY.md`, `README.md`, `ARCHITECTURE.md`,
  `ROADMAP.md`, `SESSION_CHECKPOINT.md`, and `CHANGELOG.md`.

## Verification (local, 2026-12-27)

- `cargo fmt --check` passed.
- `cargo clippy --all-targets --all-features -- -D warnings` passed.
- `cargo test --locked` passed: 52 unit tests plus compiler, runtime, and debug
  integration tests.
- `cargo build --release --locked` passed.
- `tools/fleon.py test tests/language` passed 23/23 on each of `eval`, `wasm`,
  and `native`.
- `verify_generated.py` (200 checks), `fuzz_source.py` (500 mutations),
  `test_formatter.py`, `test_runner.py`, `test_lsp.py`, `test_release.py`,
  `test_packages.py`, `test_assist.py`, `test_runtime_backends.py`, and
  `test_memory_backends.py` (including sanitizer and injected allocation
  failure cases) passed.
- `tools/fleon.py verify-build tests/language/math.fl` passed with byte-equal
  native builds.
- New `structural-types` and `structural-owned` fixtures also passed a manual
  `FLEON_SANITIZE=1` build on macOS ARM64 (leak detection disabled on Darwin;
  allocation tracking and `fleon_assert_no_leaks` cover native leaks).

## Limitations and unverified work

- Hosted CI for this branch has not run; GitHub CLI authentication returned
  HTTP 401, so pushed/action status could not be inspected or updated.
- Result/Option propagation and pattern matching are not implemented.
- Borrowed parameters, references, general loop-carried moves, user-defined
  structs/enums, general collections, recursive types, closures, FFI, and
  concurrency remain outside the implemented boundary.
- WebAssembly layout assertions depend on the host Clang toolchain's
  `__INT64_TYPE__` alignment; generated static assertions fail the build if a
  future toolchain disagrees.
