# Releasing Fleon

Fleon releases remain experimental throughout 0.x. A release candidate must
come from a clean, pushed commit whose complete hosted workflow passed. Run the
local verification gate first, then create deterministic source artifacts:

```sh
python3 release/build.py --output dist
python3 tests/test_release.py
```

The builder uses only files tracked by Git. It normalizes archive ownership,
permissions, order, and timestamps to the source commit. It emits a source
archive, source inventory SBOM, provenance statement, and SHA-256 checksum
file. The SBOM records that the Rust package currently has no third-party Rust
dependencies. It is an inventory, not a vulnerability or license audit.

Before publishing, verify every checksum on a second machine, extract the
archive, build with `cargo build --release --locked`, and run native and Wasm
smoke tests. Attach only artifacts built from the tagged commit. Published
native binaries require their own target-specific reproducibility and smoke
checks, which this source-release builder does not provide.
