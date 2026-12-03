# Fleon engineering roadmap

## Current acceptance status

The 26 rows below track the original goals against commit [faed88c](https://github.com/krtvysinghhhh/Fleon/commit/faed88c). Its [hosted CI run](https://github.com/krtvysinghhhh/Fleon/actions/runs/46922739360) passed runtime native and WebAssembly execution on macOS ARM64, Linux x86-64, and Windows x86-64. A status of Verified applies only to the boundary stated in that row. Open rows have no feature acceptance run. No external blocker is known unless identified in the row.

Reproduce the common gate with `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` and `cargo build --release`. Evidence includes 42 unit tests, three executed native integrations on macOS, nine fixtures per backend and 200 generated checks. See [engineering checkpoint](ENGINEERING.md) and [CI definition](.github/workflows/verify.yml) for commands. Package and suggestion-specific checks are `python3 tests/test_packages.py` and `python3 tests/test_assist.py`.

| ID and milestone | Status | Depends on | Implemented functionality, evidence and outstanding acceptance |
|---|---|---|---|
| 1. Semantic analysis | Verified | 2, 5 | `src/ir.rs` checks every function into one typed IR, including unused and mutually recursive declarations. `src/modules.rs` preserves original file, line, and Unicode-scalar column diagnostics. Assignment, scope, arguments, operations, and returns have positive and negative tests. |
| 2. Multi-statement functions and scope | Verified | — | `src/main.rs`, `tests/language/scope.fl`, `std/math.fl` exercise local bindings, nested branches and conditional returns in the evaluator. Runtime control flow has its own gate under #4. |
| 3. Runtime values and calls | Verified | 1, 9 | Default native compilation and WebAssembly execute stdin, argv, typed calls, recursion, signed boundaries, and runtime text. `tests/test_runtime_backends.py` executes the same cases without recompilation. Heap values remain under #7. |
| 4. Runtime control flow | Verified | 1, 3 | Native and WebAssembly tests verify mutable loops, break, continue, early returns, and skipped effects in short-circuit expressions. |
| 5. Modules and imports | Verified | — | `src/modules.rs` resolves relative imports into a shared function namespace. The `project`, `cycle`, `missing` and `duplicate` fixtures under `tests/language` check success and failures. |
| 6. Recoverable errors | Partial | 1, 3, 4 | `IntResult` supports explicit recovery from stdin syntax/range failures and checked arithmetic failures on native and WebAssembly; conformance tests continue after two invalid lines. General result types, propagation, resource cleanup, and user-defined errors remain open. |
| 7. Memory safety | Open | 1, 3 | Specify initialization, allocation, lifetimes, aliasing, mutation and cleanup. Test bounds, allocation failure and thread access against those rules. |
| 8. FFI and unsafe operations | Open | 7, 9 | Call independently compiled C with verified ABI, type layout and ownership. Enforce explicit unsafe boundaries and test wrappers. |
| 9. ARM64 runtime backend | Verified | 1 | `src/c_backend.rs`, `src/driver.rs`, `src/io.c`, and `tests/runtime.rs` pass the same-binary input/clamp/disassembly acceptance on Apple Silicon. Clang performs final ARM64 instruction selection and linking. |
| 10. Optimizer and benchmarks | Partial | 3, 9 | Native printed literals are pooled. `tools/bench_literals.py` verifies output and measures size and launch-plus-run time. Compare optimized/unoptimized execution across representative workloads and report resource use and regressions. |
| 11. Source debugging | Verified | 1, 3, 9 | `fleonc debug` emits line tables, function frames, named locals, and a macOS dSYM. `tests/debug.rs` uses LLDB to stop on a Fleon source line and read `total`. Step-over and step-out lack separate automated assertions. |
| 12. Portable compiler tests | Verified | — | `tools/fleon.py test` and `tests/language` check values and diagnostics on evaluator, native and WebAssembly backends. Extend the same corpus when runtime features land. |
| 13. Native Linux | Partial | 3, 9 | Hosted Linux x86-64 executes runtime input, calls, recursion, loops, short-circuiting, failures, and text. Linux ARM64 hardware or emulator verification remains. |
| 14. Native Windows | Partial | 3, 9 | Hosted Windows x86-64 executes the shared runtime conformance suite. Windows ARM64 remains unverified. |
| 15. WebAssembly execution | Verified | 3, 4 | Freestanding WebAssembly executes the same typed IR and runtime conformance cases under the documented Node host on Linux and Windows. Browser and alternate-host verification remain outside this boundary. |
| 16. Other CPUs and devices | Open | 9, 12 | Document the ABI and support level for each target. Separate cross-compilation, emulation and hardware execution, with tests for each claim. |
| 17. Package builds and locking | Partial | 5 | `tools/fleon.py` and `tests/test_packages.py` verify local snapshots, locks, changed dependencies and path confinement. Add versioned resolution, dependency cycles and distribution. |
| 18. Formatter and test runner | Partial | 12 | `tools/fleon.py` implements indentation formatting, check mode, stdout and diagnostic fixtures. Automate preservation and idempotence checks and run fixtures against the runtime backends. |
| 19. Language server | Open | 1, 5 | Protocol and editor tests must demonstrate diagnostics on unsaved edits, symbols, completion, hover, definitions, references, rename, formatting and cancellation. |
| 20. Standard library | Partial | 3, 6, 7 | `std/math.fl` and `tests/language/math.fl` cover integer min, max and clamp. Add runtime strings, collections, math, files, time, processes, randomness and serialization with defined failure behavior. |
| 21. Networking and cryptography | Open | 6, 7, 8 | Test sockets, DNS, HTTP/TLS, cancellation, timeouts and cleanup. Validate standard cryptographic operations against known vectors using established libraries. |
| 22. Concurrency | Open | 3, 6, 7 | Define data sharing, memory visibility and lifecycle. Test scheduling, channels, synchronization, cancellation and exhaustion under contention. |
| 23. Release hardening | Partial | 12 | `tools/verify_generated.py`, `tests/compiler.rs` and the verification workflow cover seeded cases, cross-backend behavior and same-toolchain reproducibility. Expand fuzzing, stress tests, static analysis and release-artifact checks. |
| 24. Public releases and compatibility | Partial | 23 | `COMPATIBILITY.md` documents experimental source installation. Verify versioned specs, signed or attested provenance, checksums, binary artifacts, smoke tests and a labelled release from a tested commit. |
| 25. Optional AI assistance | Partial | 1, 12 | `tools/assist.py` and `tests/test_assist.py` validate local proposals or a selected provider command against the compiler and project tests. Verify actual model integrations; a configured external provider or local model is required. |
| 26. Self-hosting and ecosystem | Open | 3, 4, 7, 20 | Implement compiler stages in Fleon and compare second-stage bootstrap behavior and artifacts. Independent adoption and third-party testing require external participants. |

The [original baseline at 5452e33](https://github.com/krtvysinghhhh/Fleon/blob/5452e33/ROADMAP.md) predates the runtime backend. Its recorded experimental measurements remain in [ENGINEERING.md](ENGINEERING.md).
