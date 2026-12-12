# Fleon engineering roadmap

## Current acceptance status

The branch-move and possible-move fixtures extend milestone 7 with ownership
joins after conditional returns. Memory fixtures additionally cover loop-local
moves, break/continue destruction, temporary cleanup, fresh-result reassignment
and argument-order checks. Milestone 7 remains partial. These changes passed
[hosted CI](https://github.com/krtvysinghhhh/Fleon/actions/runs/48986456390)
at [f100344](https://github.com/krtvysinghhhh/Fleon/commit/f10034410ea23601e538c4dfd4a97a7ae94eeb48).
The subsequent structural type-table checkpoint interns nested Result and Option
identities and classifies ownership recursively; general runtime layouts remain
open. Its local suite has passed, with hosted verification pending.

The 26 rows below track the original goals through the verified ownership checkpoint above. Hosted CI passed the compiler, native/WebAssembly runtime, memory, sanitizer, and tooling gates on macOS ARM64, Linux x86-64, and Windows x86-64. A status of Verified applies only to the boundary stated in that row. Open rows have no feature acceptance run. No external blocker is known unless identified in the row.

Reproduce the common gate with `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` and `cargo build --release`. The hosted gate also runs 48 unit tests, native compiler/runtime/debug integrations, nine fixtures per backend, 200 generated checks, 500 deterministic mutations, package/editor/release checks, and the native/WebAssembly memory suite. See [engineering checkpoint](ENGINEERING.md) and [CI definition](.github/workflows/verify.yml) for commands.

| ID and milestone | Status | Depends on | Implemented functionality, evidence and outstanding acceptance |
|---|---|---|---|
| 1. Semantic analysis | Verified | 2, 5 | `src/ir.rs` checks every function into one typed IR, including unused and mutually recursive declarations. `src/modules.rs` preserves original file, line, and Unicode-scalar column diagnostics. Assignment, scope, arguments, operations, and returns have positive and negative tests. |
| 2. Multi-statement functions and scope | Verified | — | `src/main.rs`, `tests/language/scope.fl`, `std/math.fl` exercise local bindings, nested branches and conditional returns in the evaluator. Runtime control flow has its own gate under #4. |
| 3. Runtime values and calls | Verified | 1, 9 | Default native compilation and WebAssembly execute stdin, argv, typed calls, recursion, signed boundaries, and runtime text. `tests/test_runtime_backends.py` executes the same cases without recompilation. Heap values remain under #7. |
| 4. Runtime control flow | Verified | 1, 3 | Native and WebAssembly tests verify mutable loops, break, continue, early returns, and skipped effects in short-circuit expressions. |
| 5. Modules and imports | Verified | — | `src/modules.rs` resolves relative imports into a shared function namespace. The `project`, `cycle`, `missing` and `duplicate` fixtures under `tests/language` check success and failures. |
| 6. Recoverable errors | Partial | 1, 3, 4 | `Result<Int, Int>` and `Result<Buffer, Int>` provide compatible result inspection for input, arithmetic, allocation, growth, and bounds failures. The owned-buffer acceptance case propagates failures through a function, cleans resources, and lets the caller continue. Arbitrary result types, `?`, pattern matching, and user-defined errors remain open. |
| 7. Memory safety | Partial | 1, 3 | The boundary in `docs/MEMORY.md` enforces unique ownership for heap `Buffer`: direct copies are rejected, function arguments and returns move ownership, use after move is diagnosed, mutable operations require mutable bindings, size arithmetic is checked, and cleanup covers caller/callee scopes and early returns. Native/Wasm allocation tracking, injected failures, 2,000 cleanup cycles, and ASan/UBSan tests pass. Borrowing/lifetimes, loop-carried moves, owned break/continue edges, nested/recursive ownership, and concurrency remain open. |
| 8. FFI and unsafe operations | Open | 7, 9 | Call independently compiled C with verified ABI, type layout and ownership. Enforce explicit unsafe boundaries and test wrappers. |
| 9. ARM64 runtime backend | Verified | 1 | `src/c_backend.rs`, `src/driver.rs`, `src/io.c`, and `tests/runtime.rs` pass the same-binary input/clamp/disassembly acceptance on Apple Silicon. Clang performs final ARM64 instruction selection and linking. |
| 10. Optimizer and benchmarks | Partial | 3, 9 | Native printed literals are pooled. `tools/bench_literals.py` verifies output and measures size and launch-plus-run time. Compare optimized/unoptimized execution across representative workloads and report resource use and regressions. |
| 11. Source debugging | Verified | 1, 3, 9 | `fleonc debug` emits line tables, function frames, named locals, and a macOS dSYM. `tests/debug.rs` uses LLDB to stop on a Fleon source line and read `total`. Step-over and step-out lack separate automated assertions. |
| 12. Portable compiler tests | Verified | — | `tools/fleon.py test` and `tests/language` check values and diagnostics on evaluator, native and WebAssembly backends. Extend the same corpus when runtime features land. |
| 13. Native Linux | Partial | 3, 9 | Hosted Linux x86-64 executes runtime input, calls, recursion, loops, short-circuiting, failures, and text. Linux ARM64 hardware or emulator verification remains. |
| 14. Native Windows | Partial | 3, 9 | Hosted Windows x86-64 executes the shared runtime conformance suite. Windows ARM64 remains unverified. |
| 15. WebAssembly execution | Verified | 3, 4 | Freestanding WebAssembly executes the same typed IR and runtime conformance cases under the documented Node host on Linux and Windows. Browser and alternate-host verification remain outside this boundary. |
| 16. Other CPUs and devices | Open | 9, 12 | Document the ABI and support level for each target. Separate cross-compilation, emulation and hardware execution, with tests for each claim. |
| 17. Package builds and locking | Partial | 5 | `tools/fleon.py` and `tests/test_packages.py` verify confined local snapshots, recursive locks, exact semantic versions, transitive manifests, changed dependencies, symlink guards, and dependency cycles. Registry resolution, broader constraints, fetching, and distribution remain open. |
| 18. Formatter and test runner | Partial | 12 | `tools/fleon.py` implements indentation formatting with idempotence and behavior-preservation tests. The runner supports output/diagnostic fixtures, filtering, bounded parallelism, timeouts, and evaluator/native/WebAssembly backends. Syntax-aware canonical formatting and richer test metadata remain open. |
| 19. Language server | Partial | 1, 5 | `tools/lsp.py` and `tests/test_lsp.py` exercise compiler-backed unsaved diagnostics, completion, hover, definitions, references, rename, formatting, document/workspace symbols, and shutdown over LSP framing. `editors/vscode` supplies a client and grammar. Semantic indexing across unopened modules, concurrent cancellation, incremental changes, and VS Code-host automation remain open. |
| 20. Standard library | Partial | 3, 6, 7 | `std/math.fl` covers integer min/max/clamp. The runtime now supplies a first owned integer `Buffer` with allocation, growth, length, checked indexing, and cleanup. General arrays/lists/maps/sets, runtime strings, files, time, processes, randomness, and serialization remain open. |
| 21. Networking and cryptography | Open | 6, 7, 8 | Test sockets, DNS, HTTP/TLS, cancellation, timeouts and cleanup. Validate standard cryptographic operations against known vectors using established libraries. |
| 22. Concurrency | Open | 3, 6, 7 | Define data sharing, memory visibility and lifecycle. Test scheduling, channels, synchronization, cancellation and exhaustion under contention. |
| 23. Release hardening | Partial | 12 | Hosted verification runs strict Clippy, generated checks, 500 deterministic source mutations, cross-backend runtime tests, tooling tests, and reproducible source-artifact rebuilds. Coverage-guided fuzzing, sanitizers, long stress runs, dependency audits, and target-native binary reproducibility remain open. |
| 24. Public releases and compatibility | Partial | 23 | `release/build.py`, `tests/test_release.py`, and `docs/RELEASING.md` produce and rebuild a normalized source archive with a source-inventory SBOM, provenance metadata, and SHA-256 checksums. Signing/attestation, target binaries, installation smoke tests, and a labelled public release remain open. |
| 25. Optional AI assistance | Partial | 1, 12 | `tools/assist.py` and `tests/test_assist.py` validate local proposals or a selected provider command against the compiler and project tests. Verify actual model integrations; a configured external provider or local model is required. |
| 26. Self-hosting and ecosystem | Open | 3, 4, 7, 20 | Implement compiler stages in Fleon and compare second-stage bootstrap behavior and artifacts. Independent adoption and third-party testing require external participants. |

The [original baseline at 5452e33](https://github.com/krtvysinghhhh/Fleon/blob/5452e33/ROADMAP.md) predates the runtime backend. Its recorded experimental measurements remain in [ENGINEERING.md](ENGINEERING.md).
