//! A minimal language server that provides semantic tokens for expressions inside fstrs format
//! strings. Run it next to rust-analyzer; it answers nothing else.

mod highlight;

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut output = io::stdout().lock();
    let mut documents: HashMap<String, String> = HashMap::new();

    while let Some(message) = read_message(&mut input)? {
        let method = message["method"].as_str().unwrap_or_default();
        let params = &message["params"];
        let id = message.get("id").cloned();
        let result = match method {
            "initialize" => Some(json!({
                "capabilities": {
                    "textDocumentSync": 1,
                    "semanticTokensProvider": {
                        "legend": { "tokenTypes": highlight::TOKEN_TYPES, "tokenModifiers": [] },
                        "full": true,
                        "range": false,
                    },
                },
                "serverInfo": { "name": "fstrs-ls", "version": env!("CARGO_PKG_VERSION") },
            })),
            "textDocument/didOpen" => {
                let document = &params["textDocument"];
                documents.insert(
                    uri(document),
                    document["text"].as_str().unwrap_or_default().to_owned(),
                );
                None
            }
            "textDocument/didChange" => {
                // Full sync: the last change holds the whole text.
                if let Some(text) = params["contentChanges"].as_array().and_then(|c| c.last()) {
                    documents.insert(
                        uri(&params["textDocument"]),
                        text["text"].as_str().unwrap_or_default().to_owned(),
                    );
                }
                None
            }
            "textDocument/didClose" => {
                documents.remove(&uri(&params["textDocument"]));
                None
            }
            "textDocument/semanticTokens/full" => {
                let text = documents
                    .get(&uri(&params["textDocument"]))
                    .map_or("", String::as_str);
                Some(json!({ "data": encode(text, &highlight::highlights(text)) }))
            }
            "shutdown" => Some(Value::Null),
            "exit" => return Ok(()),
            _ => None,
        };
        let Some(id) = id else { continue };
        let response = match result {
            Some(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            None => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("unsupported: {method}") } })
            }
        };
        write_message(&mut output, &response)?;
    }
    Ok(())
}

fn uri(document: &Value) -> String {
    document["uri"].as_str().unwrap_or_default().to_owned()
}

/// LSP relative encoding: `[delta line, delta start, length, type, modifiers]` per token, with
/// columns and lengths in UTF-16 code units.
fn encode(text: &str, highlights: &[highlight::Highlight]) -> Vec<u32> {
    let utf16 = |s: &str| s.encode_utf16().count() as u32;
    let mut data = Vec::with_capacity(highlights.len() * 5);
    let (mut line, mut line_start, mut scanned) = (0u32, 0usize, 0usize);
    let (mut prev_line, mut prev_col) = (0u32, 0u32);
    for h in highlights {
        for (offset, _) in text[scanned..h.start].match_indices('\n') {
            line += 1;
            line_start = scanned + offset + 1;
        }
        scanned = h.start;
        let col = utf16(&text[line_start..h.start]);
        let delta_col = if line == prev_line {
            col - prev_col
        } else {
            col
        };
        data.extend([
            line - prev_line,
            delta_col,
            utf16(&text[h.start..h.end]),
            h.kind.index(),
            0,
        ]);
        (prev_line, prev_col) = (line, col);
    }
    data
}

fn read_message(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut header = String::new();
        if input.read_line(&mut header)? == 0 {
            return Ok(None);
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let mut body = vec![0; length.unwrap_or(0)];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

fn write_message(output: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}
