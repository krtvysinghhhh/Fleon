# Compatibility and source releases

Fleon is experimental throughout 0.x. Pin a commit for reproducible language
behavior. Record syntax, diagnostic and target changes in CHANGELOG.md.
Diagnostic wording may change. Native ARM64 macOS requires Apple Clang.
WebAssembly hosts must implement the interface documented in README.md.

To install a checkout's compiler, run `cargo install --locked --path .`.
The Python and Node project tools run from the checkout. Import the bundled
math source through its relative path. Submit compatibility regressions with
the Fleon commit, host, smallest input and expected and observed behavior.

For a source release, test the committed tree, then archive the published
commit with `git archive --prefix=Fleon/ --format=tar.gz -o Fleon.tar.gz HEAD`.
The archive includes the compiler, library, examples, tools and test fixtures.
