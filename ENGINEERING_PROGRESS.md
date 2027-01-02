# Engineering progress

Updated: 2026-12-27
Branch: `dev/language-core` (based on `main` at `61319d48f965ce1b346c5e538937aeaa640400cb`; prior structural checkpoint `638405f`)

## Completed in this checkpoint

- Added a typed-IR structural verifier in `src/ir.rs` that re-checks function
  declarations, local identities, types, expressions, calls, patterns,
  propagation wrappers and drop operations. Parsing and optimization call the
  verifier, and a corruption test covers verifier rejections.
- Strengthened generated C layout assertions in `src/c_backend.rs` to check
  structural tag and payload offsets and sizes as well as size and alignment,
  and added scalar size and alignment assertions for `Int`, `Bool`, `Text` and
  `Buffer` on native and WebAssembly targets.
- Added structural pattern matching (`match`) across parser, typed IR,
  verifier, evaluator and C backend: linear single-payload patterns (`_`,
  bindings, integer/boolean/text literals, `Ok`, `Err`, `Some`, `None`),
  exhaustiveness and unreachable-arm checks, expression and statement-block arm
  bodies, terminal `return` blocks, and rejection of loop control crossing
  match-arm blocks. Owned scrutinees and pattern bindings move and are cleaned
  up after the selected arm.
- Added automatic `?` propagation for structural `Result` and `Option` values
  with matching function result wrapper types, owned operand/payload moves and
  cleanup of all owned locals and temporaries on early return.
- Added cross-backend fixtures `match-propagation`, `match-owned`,
  `match-control-ownership`, `propagate-copyable` and
  `propagate-non-wrapper` (normal, sanitizer and injected allocation-failure
  coverage) plus diagnostics for non-exhaustive, unreachable, mismatched,
  non-wrapper and owned-move match/propagation cases.
- Fixed non-owned `Result`/`Option` propagation in the C backend: `?` now
  reads the copyable payload without clearing the source, so later use of the
  original local matches the evaluator and WebAssembly.
- Normalized newline handling when comparing fixture output in
  `tests/test_memory_backends.py` so Windows checkouts with CRLF fixtures pass.
- Updated `LANGUAGE.md`, `docs/MEMORY.md`, `README.md`, `ROADMAP.md`,
  `SESSION_CHECKPOINT.md`, `CHANGELOG.md`, LSP completions and the VS Code
  grammar for the new syntax.

## Verification (local, 2026-12-27)

- `cargo fmt --check` passed.
- `cargo clippy --all-targets --all-features -- -D warnings` passed.
- `cargo test --locked` passed: 54 unit tests plus compiler, runtime, and debug
  integration tests.
- `cargo build --release --locked` passed.
- `tools/fleon.py test tests/language` passed 37/37 on each of `eval`, `wasm`
  and `native`.
- `verify_generated.py` (200 checks), `fuzz_source.py` (500 mutations),
  `test_formatter.py`, `test_runner.py`, `test_lsp.py`, `test_release.py`,
  `test_packages.py`, `test_assist.py`, `test_runtime_backends.py`, and
  `test_memory_backends.py` (including sanitizer and injected allocation
  failure cases for structural, match and propagation fixtures) passed.
- `tools/fleon.py verify-build tests/language/math.fl` passed with byte-equal
  native builds.
- New `match-*` fixtures were formatted idempotently with
  `tools/fleon.py fmt --check`.

## Hosted CI and limitations

- Prior push `638405f` failed the hosted `windows` job in
  `tests/test_memory_backends.py`: the new fixture comparison read CRLF-converted
  `.out` bytes while the native executable wrote LF. The comparison now
  normalizes CRLF to LF; hosted verification of the updated revision is
  pending.
- Borrowed parameters/references, general loop-carried moves, user-defined
  structs/enums and generic types, error-type conversion in `?`, general
  collections, recursive types, closures, FFI, concurrency and self-hosting
  remain outside the implemented boundary.
