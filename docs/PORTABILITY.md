# Native and WebAssembly targets

Fleon uses one typed IR for native and WebAssembly execution. Native builds
lower the IR to checked C and invoke the host C compiler. WebAssembly builds
use freestanding C, the Rust toolchain's `wasm-ld`, and the host functions in
`tools/run-wasm.mjs`.

Hosted verification decides target status for an exact commit. The workflow
executes runtime input, functions, recursion, mutable variables, branches,
loops, short-circuit logic, runtime text, and defined failures on:

- macOS ARM64 native and WebAssembly under Node
- Linux x86-64 native and WebAssembly under Node
- Windows x86-64 native and WebAssembly under Node

ARM64 Linux has a compatible hosted-C design but has no hardware or emulator
execution gate. ARM64 Windows, RISC-V, embedded, and freestanding native
targets are unverified. WebAssembly currently requires the documented Node
host. Use `CC`, `WASM_CC`, or `WASM_LD` to select compatible toolchain
executables. These variables accept executable paths without shell options.

Debug builds use `fleonc debug source.fl -o program`. On macOS, the compiler
also creates a sibling dSYM. The debugger test stops on a Fleon source line
and reads a renamed Fleon local.
