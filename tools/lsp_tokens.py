"""Print a language server's semantic tokens for selected lines of a file.

Usage: python -I tools/lsp_tokens.py [--server=<command>] <crate_dir> <file relative to crate>
           [line_substring | @line:col ...]

The server defaults to rust-analyzer; `--server=<command>` queries another language server.
`@line:col` (1-based) also prints go-to-definition and hover results at that position;
`!line:col` prints the edits a rename of the symbol there would make.

Starts the server over stdio, waits until it has finished loading (for rust-analyzer: including
proc-macro expansion), then prints every semantic token on lines containing any substring.
"""

import json
import pathlib
import subprocess
import sys
import threading
import queue


def main() -> None:
    args = sys.argv[1:]
    server = "rust-analyzer"
    if args and args[0].startswith("--server="):
        server = args.pop(0).split("=", 1)[1]
    crate = pathlib.Path(args[0]).resolve()
    file = crate / args[1]
    needles = args[2:]
    text = file.read_text(encoding="utf-8")

    proc = subprocess.Popen([server], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    inbox: "queue.Queue[dict]" = queue.Queue()

    def reader() -> None:
        while True:
            headers = {}
            while True:
                line = proc.stdout.readline()
                if not line:
                    return
                line = line.decode().strip()
                if not line:
                    break
                key, value = line.split(":", 1)
                headers[key.lower()] = value.strip()
            inbox.put(json.loads(proc.stdout.read(int(headers["content-length"]))))

    threading.Thread(target=reader, daemon=True).start()
    next_id = [0]

    def send(method: str, params: dict, request: bool = True) -> int:
        message = {"jsonrpc": "2.0", "method": method, "params": params}
        if request:
            next_id[0] += 1
            message["id"] = next_id[0]
        body = json.dumps(message).encode()
        proc.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        proc.stdin.flush()
        return next_id[0]

    def wait(predicate, timeout: float = 600) -> dict:
        while True:
            message = inbox.get(timeout=timeout)
            if message.get("method") in ("window/workDoneProgress/create", "client/registerCapability", "workspace/configuration"):
                result = [{}] * len(message["params"].get("items", [])) if message["method"] == "workspace/configuration" else None
                body = json.dumps({"jsonrpc": "2.0", "id": message["id"], "result": result}).encode()
                proc.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
                proc.stdin.flush()
                continue
            if predicate(message):
                return message

    init_id = send("initialize", {
        "processId": None,
        "rootUri": crate.as_uri(),
        "capabilities": {
            "textDocument": {"semanticTokens": {
                "requests": {"full": True},
                "tokenTypes": [], "tokenModifiers": [], "formats": ["relative"],
                "multilineTokenSupport": False, "overlappingTokenSupport": False,
            }},
            "experimental": {"serverStatusNotification": True},
        },
        "initializationOptions": {"cachePriming": {"enable": False}, "checkOnSave": False},
    })
    legend = wait(lambda m: m.get("id") == init_id)["result"]["capabilities"]["semanticTokensProvider"]["legend"]
    send("initialized", {}, request=False)
    send("textDocument/didOpen", {"textDocument": {"uri": file.as_uri(), "languageId": "rust", "version": 1, "text": text}}, request=False)
    if "rust-analyzer" in server:
        wait(lambda m: m.get("method") == "experimental/serverStatus" and m["params"].get("quiescent"))

    for probe in [n for n in needles if n.startswith("@")]:
        line_no, col_no = map(int, probe[1:].split(":"))
        position = {"line": line_no - 1, "character": col_no - 1}
        for method in ("textDocument/definition", "textDocument/hover"):
            request = send(method, {"textDocument": {"uri": file.as_uri()}, "position": position})
            result = wait(lambda m: m.get("id") == request).get("result")
            print(f"{probe} {method.split('/')[1]}: {json.dumps(result)[:200]}")
    for probe in [n for n in needles if n.startswith("!")]:
        line_no, col_no = map(int, probe[1:].split(":"))
        request = send("textDocument/rename", {
            "textDocument": {"uri": file.as_uri()},
            "position": {"line": line_no - 1, "character": col_no - 1},
            "newName": "renamed",
        })
        result = wait(lambda m: m.get("id") == request).get("result") or {}
        edits = [e for changes in result.get("changes", {}).values() for e in changes]
        edits += [e for doc in result.get("documentChanges", []) for e in doc.get("edits", [])]
        lines = text.splitlines()
        for edit in sorted(edits, key=lambda e: (e["range"]["start"]["line"], e["range"]["start"]["character"])):
            start, end = edit["range"]["start"], edit["range"]["end"]
            old_text = lines[start["line"]][start["character"]:end["character"]]
            print(f"{probe} rename: {start['line'] + 1}:{start['character'] + 1} {old_text!r} -> {edit['newText']!r}")
    needles = [n for n in needles if not n.startswith(("@", "!"))]

    tokens_id = send("textDocument/semanticTokens/full", {"textDocument": {"uri": file.as_uri()}})
    data = wait(lambda m: m.get("id") == tokens_id)["result"]["data"]

    lines = text.splitlines()
    line = col = 0
    for i in range(0, len(data), 5):
        d_line, d_col, length, kind, mods = data[i:i + 5]
        line += d_line
        col = col + d_col if d_line == 0 else d_col
        source = lines[line]
        if needles and not any(n in source for n in needles):
            continue
        modifiers = [m for bit, m in enumerate(legend["tokenModifiers"]) if mods >> bit & 1]
        # LSP columns are UTF-16; fine for the ASCII test files used here.
        print(f"{line + 1}:{col + 1:<3} {source[col:col + length]!r:<28} {legend['tokenTypes'][kind]} {' '.join(modifiers)}")

    send("shutdown", {})
    proc.kill()


if __name__ == "__main__":
    main()
