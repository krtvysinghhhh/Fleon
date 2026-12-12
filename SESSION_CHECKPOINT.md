# Compiler checkpoint

Branch ownership joins now retain moves from paths that can reach the next
statement. The branch-move and possible-move fixtures exercise the accepted
and rejected cases across the evaluator, native executables and WebAssembly.

Next, replace the flat type enumeration with per-program interned structural
type identities. Preserve the existing IntResult spelling and shared IR.
General results, options, loop ownership, references and nested heap values
are still required for P0 acceptance.
