//! `sirene lsp` end to end (LSP-8): one session over the binary's stdin and stdout.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn frame(msg: &Value) -> Vec<u8> {
    let body = msg.to_string();
    format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

/// The messages in `out`, in order.
fn messages(out: &[u8]) -> Vec<Value> {
    let mut r = BufReader::new(out);
    let mut msgs = Vec::new();
    loop {
        let mut len = 0;
        let mut line = String::new();
        loop {
            line.clear();
            if r.read_line(&mut line).unwrap() == 0 {
                return msgs;
            }
            if line.trim().is_empty() {
                break;
            }
            if let Some(v) = line.strip_prefix("Content-Length:") {
                len = v.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; len];
        r.read_exact(&mut body).unwrap();
        msgs.push(serde_json::from_slice(&body).unwrap());
    }
}

/// Runs a session of `requests` (each `(method, params)`, an id given to those that want a
/// result) and returns the results by id, and the notifications the server sent.
fn session(requests: &[(&str, Value, bool)]) -> (Vec<Value>, Vec<Value>, bool) {
    let mut input = Vec::new();
    let mut id = 0;
    for (method, params, request) in requests {
        let mut msg = json!({"jsonrpc": "2.0", "method": method, "params": params});
        if *request {
            msg["id"] = json!(id);
            id += 1;
        }
        input.extend(frame(&msg));
    }
    let mut child = Command::new(assert_cmd::cargo::cargo_bin("sirene"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let out = child.wait_with_output().unwrap();
    let msgs = messages(&out.stdout);
    let mut results = vec![Value::Null; id];
    let mut notes = Vec::new();
    for m in msgs {
        match m.get("id").and_then(Value::as_u64) {
            Some(i) => results[i as usize] = m.get("result").cloned().unwrap_or(m["error"].clone()),
            None => notes.push(m),
        }
    }
    (results, notes, out.status.success())
}

fn at(uri: &str, line: u32, character: u32) -> Value {
    json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}})
}

#[test]
fn a_session() {
    let uri = "file:///work/a.mmd";
    let text = "flowchart LR\n  Alpha[Start] --> Beta\n  Beta --> Al\n  su";
    let (results, notes, ok) = session(&[
        ("initialize", json!({"capabilities": {}}), true),
        ("initialized", json!({}), false),
        (
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "mermaid", "version": 1, "text": text}}),
            false,
        ),
        ("textDocument/completion", at(uri, 3, 4), true),
        ("textDocument/completion", at(uri, 2, 13), true),
        ("textDocument/hover", at(uri, 1, 3), true),
        ("textDocument/definition", at(uri, 2, 3), true),
        (
            "textDocument/references",
            json!({"textDocument": {"uri": uri}, "position": {"line": 1, "character": 3},
                   "context": {"includeDeclaration": true}}),
            true,
        ),
        (
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}}),
            true,
        ),
        (
            "textDocument/semanticTokens/full",
            json!({"textDocument": {"uri": uri}}),
            true,
        ),
        (
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": 2},
                   "contentChanges": [{"text": "flowchart LR\n  A -->"}]}),
            false,
        ),
        ("textDocument/hover", at("file:///not/open.mmd", 0, 0), true),
        ("no/such/method", json!({}), true),
        ("shutdown", Value::Null, true),
        ("exit", Value::Null, false),
    ]);
    assert!(ok, "exits successfully after shutdown");

    let caps = &results[0]["capabilities"];
    assert_eq!(caps["positionEncoding"], "utf-16");
    assert_eq!(results[0]["serverInfo"]["name"], "sirene");

    let labels = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|i| i["label"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(labels(&results[1]), ["subgraph"]);
    assert_eq!(
        results[1][0]["textEdit"]["range"]["start"],
        json!({"line": 3, "character": 2})
    );
    assert_eq!(labels(&results[2]), ["Alpha"]);

    let hover = results[3]["contents"]["value"].as_str().unwrap();
    assert!(hover.contains("Start"), "{hover}");

    assert_eq!(results[4]["uri"], uri);
    // `Beta` is first mentioned after the arrow on line 1.
    assert_eq!(
        results[4]["range"]["start"],
        json!({"line": 1, "character": 19})
    );
    assert_eq!(results[5].as_array().unwrap().len(), 1, "{}", results[5]);

    let symbols: Vec<&str> = results[6]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(symbols.starts_with(&["Alpha", "Beta"]), "{symbols:?}");

    let data = results[7]["data"].as_array().unwrap();
    assert!(!data.is_empty() && data.len() % 5 == 0);
    // `flowchart` is the first token: line 0, column 0, 9 long, a keyword.
    assert_eq!(&data[..4], &[json!(0), json!(0), json!(9), json!(0)]);

    assert_eq!(results[8], Value::Null);
    assert_eq!(results[9]["code"], -32601);
    assert_eq!(results[10], Value::Null);

    // Diagnostics on open, none, and on change, an error for the edge without a target.
    let diags: Vec<&Value> = notes
        .iter()
        .filter(|n| n["method"] == "textDocument/publishDiagnostics")
        .collect();
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0]["params"]["diagnostics"], json!([]));
    let errors = diags[1]["params"]["diagnostics"].as_array().unwrap();
    assert!(
        !errors.is_empty() && errors[0]["severity"] == 1,
        "{errors:?}"
    );
    assert_eq!(diags[1]["params"]["version"], 2);
}

#[test]
fn utf8_positions_when_offered() {
    let uri = "file:///b.dot";
    let text = "digraph { é [sh";
    let (results, _, _) = session(&[
        (
            "initialize",
            json!({"capabilities": {"general": {"positionEncodings": ["utf-8", "utf-16"]}}}),
            true,
        ),
        (
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "plaintext", "version": 1, "text": text}}),
            false,
        ),
        (
            "textDocument/completion",
            at(uri, 0, text.len() as u32),
            true,
        ),
    ]);
    assert_eq!(results[0]["capabilities"]["positionEncoding"], "utf-8");
    assert_eq!(results[1][0]["label"], "shape");
    let start = text.len() - 2;
    assert_eq!(
        results[1][0]["textEdit"]["range"]["start"]["character"],
        start
    );
}

#[test]
fn ranged_changes_close_and_shutdown() {
    let uri = "file:///c.mmd";
    let refs = |line, character, include| {
        json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character},
               "context": {"includeDeclaration": include}})
    };
    let (results, notes, ok) = session(&[
        ("initialize", json!({"capabilities": {}}), true),
        (
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "mermaid", "version": 1,
                   "text": "flowchart LR\n  A --> B"}}),
            false,
        ),
        // Replace `B` with `A`: a cycle, one name mentioned twice.
        (
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [
                {"range": {"start": {"line": 1, "character": 8}, "end": {"line": 1, "character": 9}},
                 "text": "A"}]}),
            false,
        ),
        ("textDocument/references", refs(1, 2, true), true),
        ("textDocument/references", refs(1, 2, false), true),
        ("textDocument/didChange", json!({"bad": true}), false),
        (
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
            false,
        ),
        ("textDocument/references", refs(1, 2, true), true),
        ("shutdown", Value::Null, true),
        ("textDocument/hover", at(uri, 0, 0), true),
        ("exit", Value::Null, false),
    ]);
    assert!(ok);
    assert_eq!(results[1].as_array().unwrap().len(), 2, "{}", results[1]);
    assert_eq!(results[2].as_array().unwrap().len(), 1, "{}", results[2]);
    assert_eq!(results[3], Value::Null);
    assert_eq!(results[5]["code"], -32600);
    // Diagnostics on open, the change, and none on close.
    let last = notes
        .iter()
        .rfind(|n| n["method"] == "textDocument/publishDiagnostics")
        .unwrap();
    assert_eq!(last["params"]["diagnostics"], json!([]));
    assert_eq!(notes.len(), 3, "{notes:?}");
}

#[test]
fn exit_without_shutdown_fails() {
    let (_, _, ok) = session(&[("exit", Value::Null, false)]);
    assert!(!ok);
}

#[test]
fn markdown_documents() {
    let uri = "file:///work/README.md";
    let text = "# Notes\n\n```mermaid\nflowchart LR\n  Alpha --> Beta\n  Al\n```\n\n> ```dot\n> digraph { a -> }\n> ```\n";
    let (results, notes, ok) = session(&[
        ("initialize", json!({"capabilities": {}}), true),
        (
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "markdown", "version": 1, "text": text}}),
            false,
        ),
        ("textDocument/completion", at(uri, 5, 4), true),
        (
            "textDocument/references",
            json!({"textDocument": {"uri": uri},
            "position": {"line": 4, "character": 3}, "context": {"includeDeclaration": true}}),
            true,
        ),
        (
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}}),
            true,
        ),
        (
            "textDocument/semanticTokens/full",
            json!({"textDocument": {"uri": uri}}),
            true,
        ),
        ("shutdown", Value::Null, true),
        ("exit", Value::Null, false),
    ]);
    assert!(ok);
    // `Al` on line 5 completes to `Alpha`, replacing columns 2 to 4.
    let items = results[1].as_array().unwrap();
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["label"], "Alpha");
    assert_eq!(
        items[0]["textEdit"]["range"]["start"],
        json!({"line": 5, "character": 2})
    );
    let refs = results[2].as_array().unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(
        refs[0]["range"]["start"],
        json!({"line": 4, "character": 2})
    );
    let names: Vec<&Value> = results[3]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["name"])
        .collect();
    assert_eq!(names, ["Alpha", "Beta", "Al", "a"]);
    // The first token is `flowchart`, on line 3; the Markdown around it has none.
    let data = results[4]["data"].as_array().unwrap();
    assert_eq!(&data[..3], &[json!(3), json!(0), json!(9)]);
    // The DOT block's error is on its line, past the `> `.
    let diags = &notes[0]["params"]["diagnostics"];
    let errors = diags.as_array().unwrap();
    assert!(!errors.is_empty(), "{diags}");
    assert_eq!(errors[0]["range"]["start"]["line"], 9);
    assert!(errors[0]["range"]["start"]["character"].as_u64().unwrap() >= 2);
}

#[test]
fn highlights_and_renames() {
    let uri = "file:///work/a.mmd";
    let text = "flowchart LR\n  A[é] --> B\n  B --> A\n  style A fill:#f00\n";
    let rename = |line, character, name| {
        json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character},
               "newName": name})
    };
    let (results, _, ok) = session(&[
        ("initialize", json!({"capabilities": {}}), true),
        (
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "mermaid", "version": 1, "text": text}}),
            false,
        ),
        ("textDocument/documentHighlight", at(uri, 1, 2), true),
        ("textDocument/prepareRename", at(uri, 2, 8), true),
        ("textDocument/prepareRename", at(uri, 0, 3), true),
        ("textDocument/rename", rename(1, 2, "start"), true),
        ("textDocument/rename", rename(1, 2, "B"), true),
        ("shutdown", Value::Null, true),
        ("exit", Value::Null, false),
    ]);
    assert!(ok);
    assert_eq!(
        results[0]["capabilities"]["documentHighlightProvider"],
        true
    );
    assert_eq!(
        results[0]["capabilities"]["renameProvider"]["prepareProvider"],
        true
    );
    let range = |line: u32, start: u32, end: u32| json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}});
    let mentions = [range(1, 2, 3), range(2, 8, 9), range(3, 8, 9)];
    let marks: Vec<Value> = mentions.iter().map(|r| json!({"range": r})).collect();
    assert_eq!(results[1], json!(marks));
    assert_eq!(results[2], mentions[1]);
    assert_eq!(results[3], Value::Null);
    let edits: Vec<Value> = mentions
        .iter()
        .map(|r| json!({"range": r, "newText": "start"}))
        .collect();
    assert_eq!(results[4], json!({"changes": {uri: edits}}));
    assert_eq!(results[5]["code"], -32803);
    assert_eq!(results[5]["message"], "the diagram already has a `B`");
}

/// A document's `!include`s are read from its directory (PPRE-6), whose name may be encoded.
#[test]
fn included_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("my docs");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("b.puml"), "participant Shop\n").unwrap();
    let base = format!("file://{}/my%20docs", tmp.path().display());
    let text = "@startuml\n!include b.puml\n!include c.puml\nA -> B\n@enduml\n";
    let open = |name: &str, text: &str| {
        (
            "textDocument/didOpen",
            json!({"textDocument": {"uri": format!("{base}/{name}"), "languageId": "x",
                   "version": 1, "text": text}}),
            false,
        )
    };
    let markdown = format!("# A\n\n```plantuml\n{text}```\n");
    let (_, notes, _) = session(&[
        ("initialize", json!({"capabilities": {}}), true),
        open("a.puml", text),
        open("a.md", &markdown),
        ("shutdown", Value::Null, true),
        ("exit", Value::Null, false),
    ]);
    let found: Vec<(&Value, &Value)> = (notes.iter())
        .filter(|n| n["method"] == "textDocument/publishDiagnostics")
        .flat_map(|n| n["params"]["diagnostics"].as_array().unwrap())
        .map(|d| (&d["message"], &d["range"]["start"]["line"]))
        .collect();
    let message = json!("cannot read `c.puml`: no such file");
    assert_eq!(found, [(&message, &json!(2)), (&message, &json!(5))]);
}
