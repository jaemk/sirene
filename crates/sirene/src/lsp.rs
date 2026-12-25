//! `sirene lsp` (LSP-8): a Language Server Protocol server over stdin and stdout, answering from
//! `sirene_core::ide`.
//!
//! Messages are JSON-RPC with `Content-Length` headers, handled one at a time. Documents are
//! synced whole; positions are UTF-16 columns unless the client offers UTF-8.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lsp_types as lsp;
use serde_json::{Value, json};
use sirene_core::diagnostic::Severity;
use sirene_core::diagram::{self, Lang};
use sirene_core::highlight::{self, Class};
use sirene_core::ide::{self, CompletionKind, SymbolKind};
use sirene_core::markdown;

/// The largest message read; a larger `Content-Length` is an error, not an allocation.
const MAX_MESSAGE: usize = 256 << 20;

/// JSON-RPC error codes.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const REQUEST_FAILED: i64 = -32803;
const INTERNAL_ERROR: i64 = -32603;
const SERVER_NOT_INITIALIZED: i64 = -32002;

/// The semantic token types, indexed by [`token_type`].
const TOKEN_TYPES: [lsp::SemanticTokenType; 8] = [
    lsp::SemanticTokenType::KEYWORD,
    lsp::SemanticTokenType::COMMENT,
    lsp::SemanticTokenType::MACRO,
    lsp::SemanticTokenType::STRING,
    lsp::SemanticTokenType::NUMBER,
    lsp::SemanticTokenType::OPERATOR,
    lsp::SemanticTokenType::VARIABLE,
    lsp::SemanticTokenType::PROPERTY,
];

/// The characters that ask for completion besides letters (LSP-7).
const TRIGGERS: [&str; 7] = ["\\", "!", "#", "%", ":", "=", "@"];

/// Serves stdin and stdout until `exit`; `forced` is `--lang`, which every document is read as.
pub fn run(forced: Option<Lang>) -> ExitCode {
    let stdin = io::stdin().lock();
    let stdout = io::stdout().lock();
    match serve(stdin, stdout, forced) {
        Ok(code) => code,
        Err(e) => {
            diagnostic!(
                "error: {}",
                sirene_core::Error::with_source("language server", e).report()
            );
            ExitCode::FAILURE
        }
    }
}

/// A failed request: a JSON-RPC error code and message.
struct Failure(i64, String);

fn invalid(e: impl std::fmt::Display) -> Failure {
    Failure(INVALID_PARAMS, e.to_string())
}

fn to_value(v: impl serde::Serialize) -> Result<Value, Failure> {
    serde_json::to_value(v).map_err(|e| Failure(INTERNAL_ERROR, e.to_string()))
}

/// How a document is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// One diagram, in a language, or detected when `None`.
    Diagram(Option<Lang>),
    /// Markdown, with any number of diagram blocks and formulas (LSP-10).
    Markdown,
}

/// An open document.
struct Doc {
    text: String,
    /// The directory of the file, when it is one, for the files it includes (PPRE-6).
    dir: Option<PathBuf>,
    read: Read,
    version: i32,
}

impl Doc {
    fn complete(&self, offset: usize) -> Vec<ide::Completion> {
        match self.read {
            Read::Diagram(lang) => ide::complete(&self.text, offset, lang),
            Read::Markdown => ide::markdown::complete(&self.text, offset),
        }
    }

    fn hover(&self, offset: usize) -> Option<ide::Hover> {
        match self.read {
            Read::Diagram(lang) => ide::hover(&self.text, offset, lang),
            Read::Markdown => ide::markdown::hover(&self.text, offset),
        }
    }

    fn definition(&self, offset: usize) -> Option<Range<usize>> {
        match self.read {
            Read::Diagram(lang) => ide::definition(&self.text, offset, lang),
            Read::Markdown => ide::markdown::definition(&self.text, offset),
        }
    }

    fn references(&self, offset: usize) -> Vec<Range<usize>> {
        match self.read {
            Read::Diagram(lang) => ide::references(&self.text, offset, lang),
            Read::Markdown => ide::markdown::references(&self.text, offset),
        }
    }

    fn renamable(&self, offset: usize) -> Option<Range<usize>> {
        match self.read {
            Read::Diagram(lang) => ide::renamable(&self.text, offset, lang),
            Read::Markdown => ide::markdown::renamable(&self.text, offset),
        }
    }

    fn rename(&self, offset: usize, name: &str) -> Result<Vec<Range<usize>>, sirene_core::Error> {
        match self.read {
            Read::Diagram(lang) => ide::rename(&self.text, offset, name, lang),
            Read::Markdown => ide::markdown::rename(&self.text, offset, name),
        }
    }

    fn symbols(&self) -> Vec<ide::Symbol> {
        match self.read {
            Read::Diagram(lang) => ide::symbols(&self.text, lang),
            Read::Markdown => ide::markdown::symbols(&self.text),
        }
    }

    fn highlight(&self) -> Vec<(Range<usize>, Class)> {
        match self.read {
            Read::Diagram(lang) => highlight::highlight(&self.text, lang),
            Read::Markdown => ide::markdown::highlight(&self.text),
        }
    }

    fn diagnostics(&self) -> Vec<sirene_core::diagnostic::Diagnostic> {
        match (self.read, &self.dir) {
            (Read::Diagram(lang), Some(dir)) => {
                diagram::lower_in(&self.text, lang, dir).diagnostics
            }
            (Read::Diagram(lang), None) => diagram::lower_as(&self.text, lang).diagnostics,
            (Read::Markdown, Some(dir)) => ide::markdown::diagnostics_in(&self.text, dir),
            (Read::Markdown, None) => ide::markdown::diagnostics(&self.text),
        }
    }
}

struct Server<W> {
    out: W,
    docs: HashMap<String, Doc>,
    /// Columns count UTF-8 bytes rather than UTF-16 units.
    utf8: bool,
    forced: Option<Lang>,
    initialized: bool,
    shutdown: bool,
}

/// Reads and answers messages from `input` until `exit` or the end of the input.
pub(crate) fn serve(
    input: impl BufRead,
    out: impl Write,
    forced: Option<Lang>,
) -> io::Result<ExitCode> {
    let mut input = input;
    let mut server = Server {
        out,
        docs: HashMap::new(),
        utf8: false,
        forced,
        initialized: false,
        shutdown: false,
    };
    while let Some(msg) = read_message(&mut input)? {
        // A body that is not JSON, framed correctly, is answered and the next one read.
        let msg = match msg {
            Ok(msg) => msg,
            Err(e) => {
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {"code": PARSE_ERROR, "message": format!("bad message: {e}")},
                });
                write_message(&mut server.out, &reply)?;
                continue;
            }
        };
        // Not a request, notification, or response (a batch, a non-string method): answered
        // as JSON-RPC asks, with the message's id when it has one.
        if let Some(why) = malformed(&msg) {
            let reply = json!({
                "jsonrpc": "2.0",
                "id": msg.get("id").cloned().unwrap_or(Value::Null),
                "error": {"code": INVALID_REQUEST, "message": why},
            });
            write_message(&mut server.out, &reply)?;
            continue;
        }
        let method = msg.get("method").and_then(Value::as_str);
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match (method, msg.get("id")) {
            (Some("exit"), _) => {
                return Ok(if server.shutdown {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                });
            }
            (Some(method), Some(id)) => {
                log::debug!("request {method}");
                // A bug in answering one request fails that request, not the server.
                let answer =
                    panic::catch_unwind(AssertUnwindSafe(|| server.request(method, params)))
                        .unwrap_or_else(|_| {
                            Err(Failure(INTERNAL_ERROR, format!("`{method}` panicked")))
                        });
                let reply = match answer {
                    Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                    Err(Failure(code, message)) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": code, "message": message},
                    }),
                };
                write_message(&mut server.out, &reply)?;
            }
            // Notifications before `initialize` are dropped, `exit` aside.
            (Some(method), None) if !server.initialized => {
                log::debug!("dropping notification {method} before `initialize`");
            }
            (Some(method), None) => {
                log::debug!("notification {method}");
                match panic::catch_unwind(AssertUnwindSafe(|| server.notify(method, params))) {
                    Ok(done) => done?,
                    Err(_) => log::error!("`{method}` panicked"),
                }
            }
            // A response to a request the server never sends.
            (None, _) => {}
        }
    }
    Ok(if server.shutdown {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Why `msg` is not a valid request, notification, or response, if it is not.
fn malformed(msg: &Value) -> Option<&'static str> {
    let Some(obj) = msg.as_object() else {
        return Some("a message is one JSON object; batches are not supported");
    };
    match obj.get("method") {
        Some(Value::String(_)) => None,
        Some(_) => Some("`method` is not a string"),
        // A response to a request the server never sends.
        None if obj.contains_key("result") || obj.contains_key("error") => None,
        None => Some("no `method`"),
    }
}

/// The next message, or `None` at the end of the input; a body that is not JSON is an inner error.
fn read_message(input: &mut impl BufRead) -> io::Result<Option<Result<Value, serde_json::Error>>> {
    let bad = |m: String| io::Error::new(io::ErrorKind::InvalidData, m);
    let mut len = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let header = line.trim_end();
        if header.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            len = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| bad(format!("bad header `{header}`")))?,
            );
        }
    }
    let len = len.unwrap_or(0);
    if len > MAX_MESSAGE {
        return Err(bad(format!("a message of {len} bytes")));
    }
    let mut body = vec![0; len];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)))
}

fn write_message(out: &mut impl Write, msg: &Value) -> io::Result<()> {
    let body = msg.to_string();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()
}

/// How a document is read: in `--lang`; as Markdown for a `.md` or `.markdown` file or the
/// `markdown` language id; else in its file extension's language or the client's language id,
/// or detected.
fn doc_read(forced: Option<Lang>, uri: &str, language_id: &str) -> Read {
    let id = language_id.to_ascii_lowercase();
    if forced.is_none() && (markdown::is_markdown(Path::new(uri)) || id == "markdown") {
        return Read::Markdown;
    }
    Read::Diagram(
        forced
            .or_else(|| Lang::of_path(Path::new(uri)))
            .or(match id.as_str() {
                "mermaid" => Some(Lang::Mermaid),
                "dot" | "graphviz" => Some(Lang::Dot),
                "plantuml" | "puml" => Some(Lang::PlantUml),
                "latex" | "tex" => Some(Lang::Latex),
                _ => None,
            }),
    )
}

/// The directory of the file a `file:` URI names; `None` for another URI, and for a file of another
/// machine.
fn directory(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    let hex = |b: Option<&u8>| char::from(*b?).to_digit(16);
    let bytes = path.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while let Some(&b) = bytes.get(i) {
        match (b, hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    let path = String::from_utf8(out).ok()?;
    let path = path.starts_with('/').then_some(path)?;
    // `/C:/a.puml` is `C:/a.puml` on Windows.
    let path = match cfg!(windows) {
        true => &path[1..],
        false => &path,
    };
    Path::new(path).parent().map(Path::to_path_buf)
}

/// Converts between byte offsets and protocol positions in one text. Lines end at `\n`, `\r\n`,
/// or a lone `\r`, as the protocol counts them.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
    utf8: bool,
    /// The last position found: its line, offset, and column, so a later offset on the same
    /// line counts from there rather than from the line start.
    last: Cell<(usize, usize, u32)>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str, utf8: bool) -> Self {
        let bytes = text.as_bytes();
        let starts = std::iter::once(0)
            .chain(
                (bytes.iter().enumerate())
                    .filter(|&(i, &b)| {
                        b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
                    })
                    .map(|(i, _)| i + 1),
            )
            .collect();
        Lines {
            text,
            starts,
            utf8,
            last: Cell::new((0, 0, 0)),
        }
    }

    /// The width of `s` in columns.
    fn width(&self, s: &str) -> u32 {
        let n = if self.utf8 {
            s.len()
        } else {
            s.encode_utf16().count()
        };
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    fn position(&self, offset: usize) -> lsp::Position {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = self
            .starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1);
        let start = self.starts.get(line).copied().unwrap_or(0);
        let (last_line, last_offset, last_col) = self.last.get();
        let col = if last_line == line && (start..=offset).contains(&last_offset) {
            last_col.saturating_add(
                self.text
                    .get(last_offset..offset)
                    .map_or(0, |s| self.width(s)),
            )
        } else {
            self.text.get(start..offset).map_or(0, |s| self.width(s))
        };
        self.last.set((line, offset, col));
        lsp::Position::new(u32::try_from(line).unwrap_or(u32::MAX), col)
    }

    fn range(&self, r: Range<usize>) -> lsp::Range {
        lsp::Range::new(self.position(r.start), self.position(r.end))
    }

    /// The offset of `p`, clamped to its line and the text.
    fn offset(&self, p: lsp::Position) -> usize {
        let Some(&start) = self.starts.get(p.line as usize) else {
            return self.text.len();
        };
        // A line ends before its `\n`, `\r\n`, or lone `\r`.
        let end = self
            .starts
            .get(p.line as usize + 1)
            .map_or(self.text.len(), |&e| e - 1);
        let end = if self.text[start..end].ends_with('\r') {
            end - 1
        } else {
            end
        };
        let mut col = 0u32;
        for (i, c) in self.text[start..end].char_indices() {
            if col >= p.character {
                return start + i;
            }
            col += if self.utf8 {
                c.len_utf8() as u32
            } else {
                c.len_utf16() as u32
            };
        }
        end
    }
}

impl<W: Write> Server<W> {
    fn lines<'a>(&self, text: &'a str) -> Lines<'a> {
        Lines::new(text, self.utf8)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, Failure> {
        if self.shutdown {
            return Err(Failure(INVALID_REQUEST, "the server is shut down".into()));
        }
        if !self.initialized && method != "initialize" {
            return Err(Failure(
                SERVER_NOT_INITIALIZED,
                "`initialize` comes first".into(),
            ));
        }
        match method {
            "initialize" if self.initialized => {
                Err(Failure(INVALID_REQUEST, "already initialized".into()))
            }
            "initialize" => self.initialize(params),
            "shutdown" => {
                self.shutdown = true;
                Ok(Value::Null)
            }
            "textDocument/completion" => {
                let p: lsp::CompletionParams = serde_json::from_value(params).map_err(invalid)?;
                self.at(&p.text_document_position, |doc, lines, offset| {
                    let items: Vec<lsp::CompletionItem> = doc
                        .complete(offset)
                        .into_iter()
                        .map(|c| lsp::CompletionItem {
                            kind: Some(completion_kind(c.kind)),
                            detail: c.detail,
                            text_edit: Some(lsp::CompletionTextEdit::Edit(lsp::TextEdit {
                                range: lines.range(c.replace),
                                new_text: c.label.clone(),
                            })),
                            label: c.label,
                            ..Default::default()
                        })
                        .collect();
                    to_value(lsp::CompletionResponse::Array(items))
                })
            }
            "textDocument/hover" => {
                let p: lsp::HoverParams = serde_json::from_value(params).map_err(invalid)?;
                self.at(&p.text_document_position_params, |doc, lines, offset| {
                    to_value(doc.hover(offset).map(|h| lsp::Hover {
                        contents: lsp::HoverContents::Markup(lsp::MarkupContent {
                            kind: lsp::MarkupKind::Markdown,
                            value: h.text,
                        }),
                        range: Some(lines.range(h.range)),
                    }))
                })
            }
            "textDocument/definition" => {
                let p: lsp::GotoDefinitionParams =
                    serde_json::from_value(params).map_err(invalid)?;
                let uri = p.text_document_position_params.text_document.uri.clone();
                self.at(&p.text_document_position_params, |doc, lines, offset| {
                    to_value(doc.definition(offset).map(|r| {
                        lsp::GotoDefinitionResponse::Scalar(lsp::Location::new(
                            uri.clone(),
                            lines.range(r),
                        ))
                    }))
                })
            }
            "textDocument/references" => {
                let p: lsp::ReferenceParams = serde_json::from_value(params).map_err(invalid)?;
                let uri = p.text_document_position.text_document.uri.clone();
                let skip = usize::from(!p.context.include_declaration);
                self.at(&p.text_document_position, |doc, lines, offset| {
                    let refs: Vec<lsp::Location> = doc
                        .references(offset)
                        .into_iter()
                        .skip(skip)
                        .map(|r| lsp::Location::new(uri.clone(), lines.range(r)))
                        .collect();
                    to_value(refs)
                })
            }
            "textDocument/documentHighlight" => {
                let p: lsp::DocumentHighlightParams =
                    serde_json::from_value(params).map_err(invalid)?;
                self.at(&p.text_document_position_params, |doc, lines, offset| {
                    let marks: Vec<lsp::DocumentHighlight> = doc
                        .references(offset)
                        .into_iter()
                        .map(|r| lsp::DocumentHighlight {
                            range: lines.range(r),
                            kind: None,
                        })
                        .collect();
                    to_value(marks)
                })
            }
            "textDocument/prepareRename" => {
                let p: lsp::TextDocumentPositionParams =
                    serde_json::from_value(params).map_err(invalid)?;
                self.at(&p, |doc, lines, offset| {
                    to_value(doc.renamable(offset).map(|r| lines.range(r)))
                })
            }
            "textDocument/rename" => {
                let p: lsp::RenameParams = serde_json::from_value(params).map_err(invalid)?;
                let uri = p.text_document_position.text_document.uri.as_str();
                self.at(&p.text_document_position, |doc, lines, offset| {
                    let edits: Vec<Value> = doc
                        .rename(offset, &p.new_name)
                        .map_err(|e| Failure(REQUEST_FAILED, e.to_string()))?
                        .into_iter()
                        .map(|r| json!({"range": lines.range(r), "newText": p.new_name}))
                        .collect();
                    Ok(json!({"changes": {uri: edits}}))
                })
            }
            "textDocument/documentSymbol" => {
                let p: lsp::DocumentSymbolParams =
                    serde_json::from_value(params).map_err(invalid)?;
                let Some(doc) = self.docs.get(p.text_document.uri.as_str()) else {
                    return Ok(Value::Null);
                };
                let lines = self.lines(&doc.text);
                #[allow(deprecated, reason = "`deprecated` is a required field")]
                let symbols: Vec<lsp::DocumentSymbol> = doc
                    .symbols()
                    .into_iter()
                    .map(|s| lsp::DocumentSymbol {
                        detail: (s.label != s.name).then(|| s.label.replace('\n', " ")),
                        name: s.name,
                        kind: symbol_kind(s.kind),
                        tags: None,
                        deprecated: None,
                        range: lines.range(s.range.clone()),
                        selection_range: lines.range(s.range),
                        children: None,
                    })
                    .collect();
                to_value(lsp::DocumentSymbolResponse::Nested(symbols))
            }
            "textDocument/semanticTokens/full" => {
                let p: lsp::SemanticTokensParams =
                    serde_json::from_value(params).map_err(invalid)?;
                let Some(doc) = self.docs.get(p.text_document.uri.as_str()) else {
                    return Ok(Value::Null);
                };
                let lines = self.lines(&doc.text);
                to_value(lsp::SemanticTokens {
                    result_id: None,
                    data: tokens(&lines, &doc.highlight()),
                })
            }
            _ => Err(Failure(METHOD_NOT_FOUND, format!("no method `{method}`"))),
        }
    }

    /// Answers about the position in `p`, or `null` for a document that is not open.
    fn at(
        &self,
        p: &lsp::TextDocumentPositionParams,
        answer: impl FnOnce(&Doc, &Lines, usize) -> Result<Value, Failure>,
    ) -> Result<Value, Failure> {
        let Some(doc) = self.docs.get(p.text_document.uri.as_str()) else {
            return Ok(Value::Null);
        };
        let lines = self.lines(&doc.text);
        let offset = lines.offset(p.position);
        answer(doc, &lines, offset)
    }

    fn initialize(&mut self, params: Value) -> Result<Value, Failure> {
        let p: lsp::InitializeParams = serde_json::from_value(params).map_err(invalid)?;
        self.initialized = true;
        self.utf8 = p
            .capabilities
            .general
            .and_then(|g| g.position_encodings)
            .is_some_and(|e| e.contains(&lsp::PositionEncodingKind::UTF8));
        let capabilities = lsp::ServerCapabilities {
            position_encoding: Some(if self.utf8 {
                lsp::PositionEncodingKind::UTF8
            } else {
                lsp::PositionEncodingKind::UTF16
            }),
            text_document_sync: Some(lsp::TextDocumentSyncCapability::Kind(
                lsp::TextDocumentSyncKind::FULL,
            )),
            completion_provider: Some(lsp::CompletionOptions {
                trigger_characters: Some(TRIGGERS.iter().map(|s| (*s).to_owned()).collect()),
                ..Default::default()
            }),
            hover_provider: Some(lsp::HoverProviderCapability::Simple(true)),
            definition_provider: Some(lsp::OneOf::Left(true)),
            references_provider: Some(lsp::OneOf::Left(true)),
            document_highlight_provider: Some(lsp::OneOf::Left(true)),
            rename_provider: Some(lsp::OneOf::Right(lsp::RenameOptions {
                prepare_provider: Some(true),
                work_done_progress_options: Default::default(),
            })),
            document_symbol_provider: Some(lsp::OneOf::Left(true)),
            semantic_tokens_provider: Some(
                lsp::SemanticTokensServerCapabilities::SemanticTokensOptions(
                    lsp::SemanticTokensOptions {
                        legend: lsp::SemanticTokensLegend {
                            token_types: TOKEN_TYPES.to_vec(),
                            token_modifiers: Vec::new(),
                        },
                        full: Some(lsp::SemanticTokensFullOptions::Bool(true)),
                        range: None,
                        work_done_progress_options: Default::default(),
                    },
                ),
            ),
            ..Default::default()
        };
        // Not an `InitializeResult`: the GUI's `lsp-types` features add fields to it that a
        // headless build does not have.
        Ok(json!({
            "capabilities": to_value(capabilities)?,
            "serverInfo": {"name": "sirene", "version": env!("CARGO_PKG_VERSION")},
        }))
    }

    fn notify(&mut self, method: &str, params: Value) -> io::Result<()> {
        // A malformed notification has no one to answer; it is logged and skipped.
        let parse = |what| log::warn!("skipping a malformed {what} notification");
        match method {
            "textDocument/didOpen" => {
                let Ok(p) = serde_json::from_value::<lsp::DidOpenTextDocumentParams>(params) else {
                    parse(method);
                    return Ok(());
                };
                let d = p.text_document;
                let read = doc_read(self.forced, d.uri.as_str(), &d.language_id);
                self.docs.insert(
                    d.uri.as_str().to_owned(),
                    Doc {
                        text: d.text,
                        dir: directory(d.uri.as_str()),
                        read,
                        version: d.version,
                    },
                );
                self.publish(&d.uri)
            }
            "textDocument/didChange" => {
                let Ok(p) = serde_json::from_value::<lsp::DidChangeTextDocumentParams>(params)
                else {
                    parse(method);
                    return Ok(());
                };
                let utf8 = self.utf8;
                let Some(doc) = self.docs.get_mut(p.text_document.uri.as_str()) else {
                    return Ok(());
                };
                for change in p.content_changes {
                    match change.range {
                        Some(r) => {
                            let lines = Lines::new(&doc.text, utf8);
                            let (start, end) = (lines.offset(r.start), lines.offset(r.end));
                            doc.text.replace_range(start..end.max(start), &change.text);
                        }
                        None => doc.text = change.text,
                    }
                }
                doc.version = p.text_document.version;
                self.publish(&p.text_document.uri)
            }
            "textDocument/didClose" => {
                let Ok(p) = serde_json::from_value::<lsp::DidCloseTextDocumentParams>(params)
                else {
                    parse(method);
                    return Ok(());
                };
                self.docs.remove(p.text_document.uri.as_str());
                let params =
                    lsp::PublishDiagnosticsParams::new(p.text_document.uri, Vec::new(), None);
                self.send("textDocument/publishDiagnostics", &params)
            }
            _ => Ok(()),
        }
    }

    /// Publishes the diagnostics of the open document `uri` (LANGS-8).
    fn publish(&mut self, uri: &lsp::Uri) -> io::Result<()> {
        let Some(doc) = self.docs.get(uri.as_str()) else {
            return Ok(());
        };
        let lines = self.lines(&doc.text);
        let diagnostics = doc
            .diagnostics()
            .into_iter()
            .map(|d| lsp::Diagnostic {
                range: lines.range(usize::from(d.range.start())..usize::from(d.range.end())),
                severity: Some(match d.severity {
                    Severity::Error => lsp::DiagnosticSeverity::ERROR,
                    _ => lsp::DiagnosticSeverity::WARNING,
                }),
                source: Some("sirene".to_owned()),
                message: d.message,
                ..Default::default()
            })
            .collect();
        let params =
            lsp::PublishDiagnosticsParams::new(uri.clone(), diagnostics, Some(doc.version));
        self.send("textDocument/publishDiagnostics", &params)
    }

    fn send(&mut self, method: &str, params: &impl serde::Serialize) -> io::Result<()> {
        let msg = json!({"jsonrpc": "2.0", "method": method, "params": params});
        write_message(&mut self.out, &msg)
    }
}

/// The protocol's kind for a completion item.
fn completion_kind(kind: CompletionKind) -> lsp::CompletionItemKind {
    use lsp::CompletionItemKind as K;
    match kind {
        CompletionKind::Header => K::MODULE,
        CompletionKind::Keyword | CompletionKind::Directive => K::KEYWORD,
        CompletionKind::Name => K::VARIABLE,
        CompletionKind::Shape => K::ENUM_MEMBER,
        CompletionKind::Class => K::CLASS,
        CompletionKind::Theme | CompletionKind::Value => K::VALUE,
        CompletionKind::Attribute => K::PROPERTY,
        CompletionKind::Color => K::COLOR,
        CompletionKind::Function | CompletionKind::Command => K::FUNCTION,
        _ => K::TEXT,
    }
}

fn symbol_kind(kind: SymbolKind) -> lsp::SymbolKind {
    match kind {
        SymbolKind::Cluster => lsp::SymbolKind::NAMESPACE,
        SymbolKind::Participant => lsp::SymbolKind::CLASS,
        SymbolKind::Branch => lsp::SymbolKind::ENUM_MEMBER,
        _ => lsp::SymbolKind::OBJECT,
    }
}

/// The index into [`TOKEN_TYPES`] of a class; punctuation has none.
fn token_type(class: Class) -> Option<u32> {
    Some(match class {
        Class::Keyword => 0,
        Class::Comment => 1,
        Class::Meta => 2,
        Class::String => 3,
        Class::Number => 4,
        Class::Operator => 5,
        Class::Name => 6,
        Class::Attribute => 7,
        // Punctuation, and classes the protocol has no token type for.
        _ => return None,
    })
}

/// The highlighting spans as semantic tokens, split at line ends and delta-encoded.
fn tokens(lines: &Lines, spans: &[(Range<usize>, Class)]) -> Vec<lsp::SemanticToken> {
    let mut out = Vec::new();
    let (mut prev_line, mut prev_col) = (0u32, 0u32);
    for (range, class) in spans {
        let Some(token_type) = token_type(*class) else {
            continue;
        };
        let mut start = range.start;
        while start < range.end {
            let Some(rest) = lines.text.get(start..range.end) else {
                break;
            };
            let end = rest.find(['\n', '\r']).map_or(range.end, |i| start + i);
            let piece = lines.text.get(start..end).unwrap_or("");
            let length = lines.width(piece);
            if length > 0 {
                let p = lines.position(start);
                let delta_start = if p.line == prev_line {
                    p.character - prev_col
                } else {
                    p.character
                };
                out.push(lsp::SemanticToken {
                    delta_line: p.line - prev_line,
                    delta_start,
                    length,
                    token_type,
                    token_modifiers_bitset: 0,
                });
                (prev_line, prev_col) = (p.line, p.character);
            }
            // Past the line break, `\r\n` as one.
            let crlf = lines.text.get(end..).is_some_and(|s| s.starts_with("\r\n"));
            start = end + if crlf { 2 } else { 1 };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_round_trip_in_both_encodings() {
        let text = "a\nhé𝄞x\r\nlast";
        for utf8 in [false, true] {
            let lines = Lines::new(text, utf8);
            // Not between a `\r` and its `\n`, which no position names.
            for (offset, _) in text
                .char_indices()
                .filter(|&(i, _)| !text[..i].ends_with('\r'))
            {
                assert_eq!(
                    lines.offset(lines.position(offset)),
                    offset,
                    "{offset} {utf8}"
                );
            }
        }
        let utf16 = Lines::new(text, false);
        // `𝄞` is two UTF-16 units and four bytes.
        assert_eq!(
            utf16.position(text.find('x').unwrap()),
            lsp::Position::new(1, 4)
        );
        let utf8 = Lines::new(text, true);
        assert_eq!(
            utf8.position(text.find('x').unwrap()),
            lsp::Position::new(1, 7)
        );
        // Past the end of a line or the text, clamped.
        assert_eq!(utf16.offset(lsp::Position::new(0, 9)), 1);
        // Before a line's `\r\n`.
        assert_eq!(
            utf16.offset(lsp::Position::new(1, 9)),
            text.find('\r').unwrap()
        );
        assert_eq!(utf16.offset(lsp::Position::new(9, 0)), text.len());
    }

    #[cfg(unix)]
    #[test]
    fn directories() {
        let of = |uri| directory(uri).map(|d| d.display().to_string());
        assert_eq!(of("file:///a/b%20c/d.puml").as_deref(), Some("/a/b c"));
        assert_eq!(of("file://localhost/a/d.puml").as_deref(), Some("/a"));
        assert_eq!(
            of("file:///a/%C3%A9/50%/d.puml").as_deref(),
            Some("/a/\u{e9}/50%")
        );
        assert_eq!(of("file:///a/%FF/d.puml"), None);
        assert_eq!(of("file://server/a/d.puml"), None);
        assert_eq!(of("untitled:Untitled-1"), None);
    }

    #[test]
    fn languages() {
        let read = |uri, id| doc_read(None, uri, id);
        assert_eq!(
            read("file:///a/b.puml", "plaintext"),
            Read::Diagram(Some(Lang::PlantUml))
        );
        assert_eq!(
            read("untitled:1", "graphviz"),
            Read::Diagram(Some(Lang::Dot))
        );
        assert_eq!(
            doc_read(Some(Lang::Mermaid), "file:///a.dot", "dot"),
            Read::Diagram(Some(Lang::Mermaid))
        );
        assert_eq!(read("untitled:1", "plaintext"), Read::Diagram(None));
        assert_eq!(read("file:///a/README.md", "plaintext"), Read::Markdown);
        assert_eq!(read("untitled:1", "markdown"), Read::Markdown);
        assert_eq!(
            doc_read(Some(Lang::Dot), "file:///a.md", "markdown"),
            Read::Diagram(Some(Lang::Dot))
        );
    }

    #[test]
    fn tokens_split_at_line_ends() {
        let text = "ab\ncd";
        let lines = Lines::new(text, false);
        let got = tokens(&lines, &[(0..5, Class::Comment), (5..5, Class::Name)]);
        let got: Vec<(u32, u32, u32)> = got
            .iter()
            .map(|t| (t.delta_line, t.delta_start, t.length))
            .collect();
        assert_eq!(got, [(0, 0, 2), (1, 0, 2)]);
    }

    /// `\n`, `\r\n`, and a lone `\r` each end a line, as LSP counts them.
    #[test]
    fn lone_cr_ends_a_line() {
        let text = "ab\rcd\r\ne\r";
        let lines = Lines::new(text, false);
        assert_eq!(lines.position(3), lsp::Position::new(1, 0));
        assert_eq!(lines.position(4), lsp::Position::new(1, 1));
        assert_eq!(lines.position(7), lsp::Position::new(2, 0));
        assert_eq!(lines.position(9), lsp::Position::new(3, 0));
        assert_eq!(lines.offset(lsp::Position::new(0, 9)), 2);
        assert_eq!(lines.offset(lsp::Position::new(1, 9)), 5);
        assert_eq!(lines.offset(lsp::Position::new(2, 0)), 7);
        let got: Vec<(u32, u32, u32)> = tokens(&lines, &[(0..text.len(), Class::Comment)])
            .iter()
            .map(|t| (t.delta_line, t.delta_start, t.length))
            .collect();
        assert_eq!(got, [(0, 0, 2), (1, 0, 2), (1, 0, 1)]);
        // The parser's lone-`\r` line break is where the diagnostic lands.
        let (got, _) = replies(&[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
            r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.mmd","languageId":"mermaid","version":1,"text":"flowchart LR\r  a --> \r"}}}"#,
        ]);
        let start = &got[1]["params"]["diagnostics"][0]["range"]["start"];
        assert_eq!(
            (&start["line"], &start["character"]),
            (&json!(1), &json!(7)),
            "{start}"
        );
    }

    /// A position found after another on its line counts from it, and agrees with a fresh index
    /// in any order.
    #[test]
    fn positions_reuse_the_last_one() {
        let text = "ab\r\nhé𝄞x y\rz\n\nlong é line\r\n";
        for utf8 in [false, true] {
            let lines = Lines::new(text, utf8);
            let offsets = (0..=text.len() + 2).chain((0..=text.len()).rev());
            for o in offsets.chain([12, 14, 13, 20, 16, 1]) {
                let fresh = Lines::new(text, utf8).position(o);
                assert_eq!(lines.position(o), fresh, "offset {o} utf8 {utf8}");
            }
        }
        // Many tokens on one long line take linear time.
        let text: String = (0..20_000).map(|i| format!("a{i}->b{i};")).collect();
        let lines = Lines::new(&text, false);
        let spans: Vec<(Range<usize>, Class)> = (0..text.len() - 2)
            .step_by(4)
            .map(|i| (i..i + 2, Class::Name))
            .collect();
        assert_eq!(tokens(&lines, &spans).len(), spans.len());
    }

    /// JSON-RPC's Invalid Request answers a message that is not a request, notification, or
    /// response; a response is ignored.
    #[test]
    fn invalid_requests_are_answered() {
        let (got, _) = replies(&[
            r#"{"jsonrpc":"2.0","id":4,"method":5}"#,
            r#"[{"jsonrpc":"2.0","id":5,"method":"shutdown"}]"#,
            r#"{"jsonrpc":"2.0","id":6}"#,
            r#"{"jsonrpc":"2.0","id":7,"result":null}"#,
            r#"{"jsonrpc":"2.0","method":[]}"#,
        ]);
        let got: Vec<(Value, Value)> = got
            .iter()
            .map(|m| (m["id"].clone(), m["error"]["code"].clone()))
            .collect();
        assert_eq!(
            got,
            [
                (json!(4), json!(INVALID_REQUEST)),
                (Value::Null, json!(INVALID_REQUEST)),
                (json!(6), json!(INVALID_REQUEST)),
                (Value::Null, json!(INVALID_REQUEST)),
            ]
        );
    }

    /// Notifications before `initialize` are dropped, and nothing is sent before its reply.
    #[test]
    fn notifications_wait_for_initialize() {
        let (got, code) = replies(&[
            r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.mmd","languageId":"mermaid","version":1,"text":"flowchart LR\n  a -->\n"}}}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///a.mmd"}}}"#,
            r#"{"jsonrpc":"2.0","method":"exit"}"#,
        ]);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0]["id"], 1);
        // The document was never opened.
        assert_eq!(got[1]["result"], Value::Null);
        assert_eq!(code, ExitCode::FAILURE);
    }

    #[test]
    fn malformed_input() {
        let run = |input: &str| serve(input.as_bytes(), Vec::new(), None);
        assert!(run("Content-Length: x\r\n\r\n").is_err());
        assert!(run("Content-Length: 99999999999\r\n\r\n").is_err());
        assert!(run("Content-Length: 5\r\n\r\n{]").is_err());
        assert_eq!(run("").ok(), Some(ExitCode::FAILURE));
    }

    /// The replies to `bodies`, each framed, and the exit code.
    fn replies(bodies: &[&str]) -> (Vec<Value>, ExitCode) {
        let input: String = bodies
            .iter()
            .map(|b| format!("Content-Length: {}\r\n\r\n{b}", b.len()))
            .collect();
        let mut out = Vec::new();
        let code = serve(input.as_bytes(), &mut out, None).unwrap();
        let out = String::from_utf8(out).unwrap();
        let msgs = out
            .split("Content-Length: ")
            .filter_map(|m| m.split_once("\r\n\r\n"))
            .map(|(_, body)| serde_json::from_str(body).unwrap())
            .collect();
        (msgs, code)
    }

    #[test]
    fn bad_bodies_and_order() {
        let (got, code) = replies(&[
            r#"{"jsonrpc":"2.0","id":1,"method":"shutdown"}"#,
            "{]",
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"capabilities":{}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"capabilities":{}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"shutdown"}"#,
            r#"{"jsonrpc":"2.0","method":"exit"}"#,
        ]);
        assert_eq!(got[0]["error"]["code"], SERVER_NOT_INITIALIZED);
        assert_eq!(got[1]["error"]["code"], PARSE_ERROR);
        assert_eq!(got[1]["id"], Value::Null);
        assert!(got[2]["result"]["capabilities"].is_object());
        assert_eq!(got[3]["error"]["code"], INVALID_REQUEST);
        assert_eq!(got[4]["result"], Value::Null);
        assert_eq!(code, ExitCode::SUCCESS);
    }
}
