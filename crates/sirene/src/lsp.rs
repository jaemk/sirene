//! `sirene lsp` (LSP-8): a Language Server Protocol server over stdin and stdout, answering from
//! `sirene_core::ide`.
//!
//! Messages are JSON-RPC with `Content-Length` headers, handled one at a time. Documents are
//! synced whole; positions are UTF-16 columns unless the client offers UTF-8.

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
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
        match self.read {
            Read::Diagram(lang) => diagram::lower_as(&self.text, lang).diagnostics,
            Read::Markdown => ide::markdown::diagnostics(&self.text),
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

/// Converts between byte offsets and protocol positions in one text.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
    utf8: bool,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str, utf8: bool) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Lines { text, starts, utf8 }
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
        let offset = offset.min(self.text.len());
        let line = self.starts.partition_point(|&s| s <= offset) - 1;
        let start = self.starts[line];
        let col = self.text.get(start..offset).map_or(0, |s| self.width(s));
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
        // A line ends before its `\n` or `\r\n`.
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
            let end = lines.text[start..range.end]
                .find('\n')
                .map_or(range.end, |i| start + i);
            let piece = lines.text.get(start..end).unwrap_or("");
            let length = lines.width(piece.trim_end_matches('\r'));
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
            start = end + 1;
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
