# Compiler checkpoint

Branch ownership joins now retain moves from paths that can reach the next
statement. The branch-move and possible-move fixtures exercise the accepted
and rejected cases across the evaluator, native executables and WebAssembly.

Loop-local moves, break/continue cleanup, fresh-result reassignment, temporary
destruction and argument-order diagnostics are implemented. Large Wasm indexes
no longer truncate. General loop-carried moves, structural type identities,
general results/options, references and nested heap values remain required for
P0 acceptance. Next: intern structural types with a per-program type table.
