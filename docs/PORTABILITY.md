# Native targets

The static frontend resolves a program to UTF-8 output at compile time. On
Linux x86-64 and AArch64, Fleon emits assembly for the host ABI and invokes
the system C compiler driver to assemble and link it with libc. On Windows
x86-64 it emits C and invokes Clang with the Windows SDK and C runtime.
Use `CC` to override the compiler executable. The override takes an
executable name or path, without shell options. Linkers and platform libraries
must already be installed. Windows uses binary stdout mode to retain LF bytes
in redirected output.

```sh
cargo test --test portable
cargo build --release
```

On each supported host the integration test builds twice into a directory
whose name contains spaces, checks the executable format and machine ID,
executes it and compares exact output. It also checks a failed compilation
preserves the last executable. Use the hosted results for the exact revision
to establish execution coverage. Compiling the Rust driver on a different
host does not verify the generated executable.

Host-native code generation here covers static Fleon programs. The experimental
runtime ARM64 macOS backend has a separate test and support boundary. Use an
explicit `-o program.exe` on Windows.
