import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class Client:
    def __init__(self, path):
        env = os.environ | {"FLEONC": str(ROOT / "target/release/fleonc")}
        self.process = subprocess.Popen([sys.executable, ROOT / "tools/lsp.py"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env)
        self.uri = path.as_uri()

    def send(self, message):
        data = json.dumps(message).encode()
        self.process.stdin.write(f"Content-Length: {len(data)}\r\n\r\n".encode() + data)
        self.process.stdin.flush()

    def read(self):
        length = 0
        while line := self.process.stdout.readline():
            if line == b"\r\n": break
            if line.lower().startswith(b"content-length:"): length = int(line.split(b":", 1)[1])
        return json.loads(self.process.stdout.read(length))

    def request(self, request_id, method, params):
        self.send({"jsonrpc": "2.0", "id": request_id, "method": method, "params": params})
        return self.read()["result"]

    def close(self):
        self.send({"jsonrpc": "2.0", "method": "exit"})
        self.process.wait(timeout=5)
        self.process.stdin.close()
        self.process.stdout.close()


class Lsp(unittest.TestCase):
    def test_protocol_features_and_unsaved_diagnostics(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "main.fl"
            client = Client(path)
            caps = client.request(1, "initialize", {})["capabilities"]
            self.assertTrue(caps["renameProvider"])
            source = "fn double(x: Int) -> Int { return x * 2 }\nfn main() { print(double(21)) }\n"
            client.send({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": client.uri, "text": source}}})
            self.assertEqual(client.read()["params"]["diagnostics"], [])
            params = {"textDocument": {"uri": client.uri}, "position": {"line": 1, "character": 23}}
            labels = [x["label"] for x in client.request(2, "textDocument/completion", params)]
            self.assertIn("double", labels)
            self.assertIn("while", labels)
            self.assertEqual(client.request(3, "textDocument/definition", params)["range"]["start"]["line"], 0)
            self.assertEqual(len(client.request(4, "textDocument/references", params)), 2)
            edit = client.request(5, "textDocument/rename", params | {"newName": "twice"})
            self.assertEqual(len(edit["changes"][client.uri]), 2)
            self.assertTrue(client.request(6, "textDocument/hover", params))
            self.assertEqual(client.request(7, "textDocument/documentSymbol", {"textDocument": {"uri": client.uri}})[0]["name"], "double")
            self.assertTrue(client.request(8, "workspace/symbol", {"query": "dou"}))
            formatted = client.request(9, "textDocument/formatting", {"textDocument": {"uri": client.uri}})[0]["newText"]
            self.assertEqual(formatted, source)
            invalid = source.replace("double(21)", "double(false)")
            client.send({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {"textDocument": {"uri": client.uri}, "contentChanges": [{"text": invalid}]}})
            diagnostic = client.read()["params"]["diagnostics"][0]
            self.assertIn("expected Int argument", diagnostic["message"])
            self.assertEqual(diagnostic["range"]["start"]["line"], 1)
            client.close()


if __name__ == "__main__": unittest.main()
