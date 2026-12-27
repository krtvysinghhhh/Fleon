# Architecture

Fleon is a small compiler with one typed frontend and multiple execution/lowering paths.

## Pipeline

1. **Source loading** (`src/modules.rs`)
   - Reads UTF-8 `.fl` files.
   - Resolves relative `import` declarations.
   - Detects missing files, cycles, duplicate functions, and invalid imported entry points.

2. **Semantic analysis and typed IR** (`src/ir.rs`, `src/types.rs`)
   - Type-checks all declarations (including unused functions).
   - Builds a typed intermediate representation used by evaluation and backends.
   - Interning and target layouts for structural `Result`/`Option` types, including recursive ownership and move checks for owned values.

3. **Optimization** (`src/ir.rs` / optimizer passes)
   - Applies small IR-level optimizations (for example literal pooling) before lowering.

4. **Execution / lowering**
   - **Evaluator** (`src/eval.rs`): runs the typed IR for tests and `fleonc eval`.
   - **Native backend** (`src/c_backend.rs`, `src/driver.rs`, `src/io.c`): lowers IR to C, invokes the host C toolchain, and links a native executable.
   - **WebAssembly backend** (`src/c_backend.rs`/wasm path): lowers IR to freestanding C, links with `wasm-ld`, and runs through host imports in `tools/run-wasm.mjs`.

5. **Tooling**
   - `tools/fleon.py`: formatting, fixture tests, package lock/build, verification helpers.
   - `tools/lsp.py`: compiler-backed diagnostics and editor features over LSP.
   - `release/build.py`: deterministic source-release artifacts.

## Source layout

```text
src/
  main.rs        CLI entry
  driver.rs      compile/debug orchestration
  modules.rs     file loading and imports
  ir.rs          typed IR, checks, optimization
  types.rs       structural type table, layouts and ownership classification
  eval.rs        interpreter
  c_backend.rs   C/Wasm lowering
  io.c           native runtime support
examples/        runnable language examples
std/             small standard-library sources
tests/           compiler/runtime/tooling tests
tools/           formatter, runner, LSP, verification scripts
```

## Verification boundary

Hosted CI (`.github/workflows/verify.yml`) is the source of truth for platform claims. The repository distinguishes implemented language/runtime behavior, partially implemented milestones, and unsupported features in [ROADMAP.md](ROADMAP.md).
