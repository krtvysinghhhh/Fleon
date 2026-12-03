# Editor integration

Run `python3 tools/lsp.py` as a Language Server Protocol stdio process with
`FLEONC` pointing to the release compiler. Diagnostics come from the compiler
against an isolated sibling copy of the unsaved document. Completion, hover,
definitions, references, rename, symbols and formatting use a lightweight
workspace index. The index is lexical, so shadowed names and unopened imported
files can be ambiguous. Compiler diagnostics remain authoritative.

`python3 tests/test_lsp.py` exercises initialization, unsaved diagnostics,
completion, hover, navigation, references, rename, symbols and formatting.
The VS Code folder contains an LSP client, language configuration and syntax
highlighting. Run `npm install` in `editors/vscode`, then launch it as a VS
Code extension. `fleon.lspPath` locates the server relative to the workspace.
Marketplace packaging and automated VS Code-host integration remain open.
