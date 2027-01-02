#!/usr/bin/env python3
"""Dependency-free Fleon language server using fleonc for diagnostics."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from urllib.parse import unquote, urlparse


KEYWORDS = ["import", "fn", "struct", "main", "let", "var", "return", "if", "else", "match", "while", "for", "in", "range", "break", "continue", "print", "true", "false"]
TYPES = ["Int", "Bool", "Text", "Buffer", "IntResult", "Result", "Option"]
NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
DECL = re.compile(r"\b(?:fn|struct|let|var)\s+([A-Za-z_][A-Za-z0-9_]*)")


def path_of(uri):
    return Path(unquote(urlparse(uri).path))


def position(text, offset):
    before = text[:offset]
    return {"line": before.count("\n"), "character": len(before.rsplit("\n", 1)[-1])}


def word_at(text, pos):
    lines = text.splitlines()
    if pos["line"] >= len(lines):
        return ""
    line = lines[pos["line"]]
    at = min(pos["character"], len(line))
    left = at
    while left and (line[left - 1].isalnum() or line[left - 1] == "_"):
        left -= 1
    right = at
    while right < len(line) and (line[right].isalnum() or line[right] == "_"):
        right += 1
    return line[left:right]


def symbols(uri, text):
    result = []
    for match in DECL.finditer(text):
        name = match.group(1)
        start = match.start(1)
        pos = position(text, start)
        result.append({"name": name, "kind": 12 if text[match.start():].startswith("fn") else 13,
                       "uri": uri, "range": {"start": pos, "end": {"line": pos["line"], "character": pos["character"] + len(name)}}})
    return result


class Server:
    def __init__(self):
        self.docs = {}
        self.cancelled = set()
        self.compiler = os.environ.get("FLEONC", "fleonc")

    def send(self, value):
        data = json.dumps(value, separators=(",", ":")).encode()
        sys.stdout.buffer.write(f"Content-Length: {len(data)}\r\n\r\n".encode() + data)
        sys.stdout.buffer.flush()

    def diagnostic(self, uri, text):
        source = path_of(uri)
        handle = tempfile.NamedTemporaryFile(prefix=".fleon-lsp-", suffix=".fl", dir=source.parent, delete=False)
        temporary = Path(handle.name)
        try:
            handle.write(text.encode())
            handle.close()
            run = subprocess.run([self.compiler, temporary], capture_output=True, text=True, timeout=5)
        except (OSError, subprocess.TimeoutExpired) as error:
            return [{"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}},
                     "severity": 1, "source": "fleonc", "message": str(error)}]
        finally:
            temporary.unlink(missing_ok=True)
        if run.returncode == 0:
            return []
        message = run.stderr.strip().removeprefix("fleonc: ")
        found = re.search(r":(\d+):(\d+): (.*)$", message)
        if found:
            line, column, detail = int(found.group(1)) - 1, int(found.group(2)) - 1, found.group(3)
        else:
            line, column, detail = 0, 0, message
        return [{"range": {"start": {"line": line, "character": column},
                           "end": {"line": line, "character": column + 1}},
                 "severity": 1, "source": "fleonc", "message": detail}]

    def publish(self, uri):
        self.send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
                   "params": {"uri": uri, "diagnostics": self.diagnostic(uri, self.docs[uri])}})

    def all_symbols(self):
        result = []
        for uri, text in self.docs.items():
            result.extend(symbols(uri, text))
        return result

    def format(self, text):
        lines, depth = [], 0
        for raw in text.splitlines():
            line = raw.strip()
            syntax = re.sub(r'"[^"]*"|//.*', "", line)
            indent = max(0, depth - int(syntax.startswith("}")))
            lines.append("    " * indent + line if line else "")
            depth = max(0, depth + syntax.count("{") - syntax.count("}"))
        return "\n".join(lines).rstrip() + "\n"

    def request(self, method, params):
        doc = params.get("textDocument", {})
        uri = doc.get("uri", "")
        text = self.docs.get(uri, "")
        pos = params.get("position", {"line": 0, "character": 0})
        word = word_at(text, pos)
        indexed = self.all_symbols()
        if method == "initialize":
            return {"capabilities": {"textDocumentSync": 2, "completionProvider": {"triggerCharacters": ["."]},
                    "hoverProvider": True, "definitionProvider": True, "referencesProvider": True,
                    "renameProvider": True, "documentSymbolProvider": True, "workspaceSymbolProvider": True,
                    "documentFormattingProvider": True}}
        if method == "shutdown":
            return None
        if method == "textDocument/completion":
            names = sorted(set(KEYWORDS + TYPES + [item["name"] for item in indexed]))
            return [{"label": name, "kind": 14 if name in KEYWORDS else 3} for name in names]
        if method == "textDocument/hover":
            match = next((item for item in indexed if item["name"] == word), None)
            return {"contents": {"kind": "markdown", "value": f"`{word}` Fleon symbol"}} if match else None
        if method == "textDocument/definition":
            match = next((item for item in indexed if item["name"] == word), None)
            return {"uri": match["uri"], "range": match["range"]} if match else None
        if method in ("textDocument/references", "textDocument/rename"):
            found = []
            for target_uri, target in self.docs.items():
                for match in re.finditer(rf"\b{re.escape(word)}\b", target):
                    start = position(target, match.start())
                    end = {"line": start["line"], "character": start["character"] + len(word)}
                    found.append({"uri": target_uri, "range": {"start": start, "end": end}})
            if method.endswith("rename"):
                changes = {}
                for location in found:
                    changes.setdefault(location["uri"], []).append({"range": location["range"], "newText": params["newName"]})
                return {"changes": changes}
            return found
        if method == "textDocument/documentSymbol":
            return [{k: v for k, v in item.items() if k in ("name", "kind", "range")}
                    | {"selectionRange": item["range"]} for item in symbols(uri, text)]
        if method == "workspace/symbol":
            query = params.get("query", "").lower()
            return [{"name": item["name"], "kind": item["kind"],
                     "location": {"uri": item["uri"], "range": item["range"]}}
                    for item in indexed if query in item["name"].lower()]
        if method == "textDocument/formatting":
            end = position(text, len(text))
            return [{"range": {"start": {"line": 0, "character": 0}, "end": end}, "newText": self.format(text)}]
        return None

    def dispatch(self, message):
        method, params = message.get("method", ""), message.get("params", {})
        if method == "$/cancelRequest":
            self.cancelled.add(params.get("id"))
            return
        if method == "textDocument/didOpen":
            doc = params["textDocument"]
            self.docs[doc["uri"]] = doc["text"]
            self.publish(doc["uri"])
            return
        if method == "textDocument/didChange":
            uri = params["textDocument"]["uri"]
            self.docs[uri] = params["contentChanges"][-1]["text"]
            self.publish(uri)
            return
        if method == "textDocument/didClose":
            uri = params["textDocument"]["uri"]
            self.docs.pop(uri, None)
            self.send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": []}})
            return
        if method == "exit":
            raise SystemExit
        if "id" in message:
            request_id = message["id"]
            if request_id in self.cancelled:
                self.send({"jsonrpc": "2.0", "id": request_id, "error": {"code": -32800, "message": "Request cancelled"}})
            else:
                self.send({"jsonrpc": "2.0", "id": request_id, "result": self.request(method, params)})

    def run(self):
        while True:
            headers = {}
            while line := sys.stdin.buffer.readline():
                if line == b"\r\n":
                    break
                key, value = line.decode().split(":", 1)
                headers[key.lower()] = value.strip()
            if not headers:
                return
            self.dispatch(json.loads(sys.stdin.buffer.read(int(headers["content-length"]))))


if __name__ == "__main__":
    Server().run()
