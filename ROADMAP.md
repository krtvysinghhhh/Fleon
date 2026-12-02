# Fleon engineering roadmap

## Runtime checkpoint

At [ebe3486](https://github.com/krtvysinghhhh/Fleon/commit/ebe3486), the
[Linux, Windows and macOS verification jobs passed](https://github.com/krtvysinghhhh/Fleon/actions/runs/46820470938).
Milestones 1, 3, 4 and 9 have an experimental native implementation in
`src/runtime.rs`. The runtime path checks unused functions and supports
integer input, arguments, recursion, mutable locals, loops and short-circuit
conditions. The executed stdin acceptance case is in `tests/runtime.rs`.
Module diagnostics still use flattened byte positions. Linux and Windows
execute static-output programs under `tests/portable.rs`. General runtime
execution on those hosts and WebAssembly remains open. Local package locks
now compile verified snapshots. Optional suggestion validation is documented
in `docs/ASSIST.md`; real-provider integration is unverified.

## Original baseline

The table records evidence at [5452e33](https://github.com/krtvysinghhhh/Fleon/commit/5452e33fbae79c46974ca45481619f6feeea9ac5). Its [hosted verification succeeded](https://github.com/krtvysinghhhh/Fleon/actions/runs/46672198110). Use [ENGINEERING.md](ENGINEERING.md) for reproduction commands, measurement conditions and the compiler pipeline. A passing run covers only the behaviors its tests exercise. Open rows have no implementation checkpoint or acceptance CI result. A dependency ID identifies prerequisite work. Unless explicitly listed, no external blocker is known.

| ID and milestone | Status | Depends on | Existing evidence and next acceptance gate |
|---|---|---|---|
| 1. Semantic analysis | In progress | 2, 5 | `src/main.rs` checks signatures, argument types and selected calls. Check every body, including unused and mutually recursive declarations, with lexical source locations and negative tests. |
| 2. Multi-statement functions and scope | Verified | — | `src/main.rs`, `tests/language/scope.fl`, `std/math.fl` exercise local bindings, nested branches and conditional returns in the evaluator. Runtime control flow has its own gate under #4. |
| 3. Runtime values and calls | Open | 1, 9 | Execute the same binary with different stdin and argument values. Verify typed calls, stack frames, recursion, signed boundaries and runtime text. |
| 4. Runtime control flow | Open | 1, 3 | Test mutable loops, break, continue, early returns and short-circuit expressions. Unselected paths must have no observable effects. |
| 5. Modules and imports | Verified | — | `src/modules.rs` resolves relative imports into a shared function namespace. The `project`, `cycle`, `missing` and `duplicate` fixtures under `tests/language` check success and failures. |
| 6. Recoverable errors | Open | 1, 3, 4 | Programs return typed failures, propagate or handle them, clean up resources and continue after invalid input. |
| 7. Memory safety | Open | 1, 3 | Specify initialization, allocation, lifetimes, aliasing, mutation and cleanup. Test bounds, allocation failure and thread access against those rules. |
| 8. FFI and unsafe operations | Open | 7, 9 | Call independently compiled C with verified ABI, type layout and ownership. Enforce explicit unsafe boundaries and test wrappers. |
| 9. ARM64 runtime backend | In progress | 1 | `src/main.rs` emits ARM64 instructions for precomputed output. Inspect disassembly and run stdin through a real call to clamp and a runtime branch in one executable. Extend to stack locals, loops, arithmetic and I/O. |
| 10. Optimizer and benchmarks | In progress | 3, 9 | Native printed literals are pooled. `tools/bench_literals.py` verifies output and measures size and launch-plus-run time. Compare optimized/unoptimized execution across representative workloads and report resource use and regressions. |
| 11. Source debugging | Open | 1, 3, 9 | In a debugger, break on a Fleon source line, step through a call, inspect a local and continue. Verify symbols, line tables and stack frames. |
| 12. Portable compiler tests | Verified | — | `tools/fleon.py test` and `tests/language` check values and diagnostics on evaluator, native and WebAssembly backends. Extend the same corpus when runtime features land. |
| 13. Native Linux | Open | 3, 9 | Build and execute ELF programs on named Linux targets, including ABI, I/O and linking checks. Hosted Linux evaluator and Wasm checks do not exercise ELF code generation. |
| 14. Native Windows | Open | 3, 9 | Build and run PE/COFF programs on Windows. Exercise Windows ABI, paths, processes and libraries. |
| 15. WebAssembly execution | In progress | 3, 4 | `src/wasm.rs` and `tools/run-wasm.mjs` pass the original compile-time output suite. Expanded gate requires runtime values, calls, control flow and memory with host parity. |
| 16. Other CPUs and devices | Open | 9, 12 | Document the ABI and support level for each target. Separate cross-compilation, emulation and hardware execution, with tests for each claim. |
| 17. Package builds and locking | In progress | 5 | `tools/fleon.py` builds local packages and checks hashes. `tests/language/project` is the working fixture. Verify dependency confinement, symlink handling and deterministic resolution under negative tests. |
| 18. Formatter and test runner | In progress | 12 | `tools/fleon.py` implements indentation formatting, check mode, stdout and diagnostic fixtures. Automate preservation and idempotence checks and run fixtures against the runtime backends. |
| 19. Language server | Open | 1, 5 | Protocol and editor tests must demonstrate diagnostics on unsaved edits, symbols, completion, hover, definitions, references, rename, formatting and cancellation. |
| 20. Standard library | In progress | 3, 6, 7 | `std/math.fl` and `tests/language/math.fl` cover integer min, max and clamp. Add runtime strings, collections, math, files, time, processes, randomness and serialization with defined failure behavior. |
| 21. Networking and cryptography | Open | 6, 7, 8 | Test sockets, DNS, HTTP/TLS, cancellation, timeouts and cleanup. Validate standard cryptographic operations against known vectors using established libraries. |
| 22. Concurrency | Open | 3, 6, 7 | Define data sharing, memory visibility and lifecycle. Test scheduling, channels, synchronization, cancellation and exhaustion under contention. |
| 23. Release hardening | In progress | 12 | `tools/verify_generated.py`, `tests/compiler.rs` and the verification workflow cover seeded cases, cross-backend behavior and same-toolchain reproducibility. Expand fuzzing, stress tests, static analysis and release-artifact checks. |
| 24. Public releases and compatibility | In progress | 23 | `COMPATIBILITY.md` documents experimental source installation. Verify versioned specs, signed or attested provenance, checksums, binary artifacts, smoke tests and a labelled release from a tested commit. |
| 25. Optional AI assistance | Open | 1, 12 | Keep compilation offline. Validate opt-in, privacy, local/provider-independent adapters and suggested edits against compiler and project tests. |
| 26. Self-hosting and ecosystem | Open | 3, 4, 7, 20 | Implement compiler stages in Fleon and compare second-stage bootstrap behavior and artifacts. Independent adoption and third-party testing require external participants. |

The six historically implemented subsets were #2, #5, #12, #15, #17 and #18. The current acceptance criteria explicitly expand #15, #17 and #18, so their earlier evidence is retained while those expansions are in progress.
