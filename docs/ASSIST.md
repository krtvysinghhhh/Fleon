# Optional compiler-checked suggestions

`tools/assist.py` takes a proposed replacement for one Fleon file, checks it
against the compiler evaluator and exact expected outputs, and prints a JSON
object containing the candidate source, explanation and passed cases. Review
the output before editing your working tree. This tool never applies edits.

To check an existing suggestion entirely offline:

```sh
python3 tools/assist.py --compiler ./target/release/fleonc \
  --root tests/language/project --source math/math.fl --case main.fl \
  --instruction "Review the double function" --proposal ./candidate.fl
```

Each case is a project-relative Fleon entry point with a sibling `.out`
expectation and must include the edited file in its import graph. Pass
`--case` multiple times for multiple inputs. Candidate code is evaluated in
temporary directories with only the referenced Fleon files. No native or
WebAssembly program generated from the candidate is executed. Passing the
selected tests only establishes their observed behavior.

To obtain a suggestion from a local model or another provider, replace
`--proposal ./candidate.fl` with `--provider /path/to/trusted-adapter [args]`
as the last option. The adapter receives a JSON object on stdin with
`source`, `instruction` and the first test's compiler `diagnostic`. Return
JSON with the replacement `source` and optional `explanation` on stdout.
The adapter is an explicitly selected executable running with your normal
account privileges. A hosted adapter may transmit these inputs externally.
Use a local adapter for offline processing. No network client, model, key or
provider is required by the compiler or by offline proposal validation.
