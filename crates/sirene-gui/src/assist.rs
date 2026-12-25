//! Completion, hover, and go to definition in the source pane (LSP-7), from `sirene_core::ide`.

use std::rc::Rc;

use anyhow::Result;
use gpui::base::input::{
    CompletionProvider, DefinitionProvider, HoverProvider, Rope, RopeExt as _,
};
use gpui::component::input::EditorState;
use gpui::{App, Task, Window};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    Hover, HoverContents, LocationLink, MarkupContent, MarkupKind, TextEdit, Uri,
};
use sirene_core::diagram::Lang;
use sirene_core::ide::{self, CompletionKind};

/// Answers the source pane's requests for a source read as `lang`, or detected when `None`.
struct Assist {
    lang: Option<Lang>,
}

/// Sets the editor's completion, hover, and definition providers for `lang`.
pub fn install(state: &mut EditorState, lang: Option<Lang>) {
    let assist = Rc::new(Assist { lang });
    let lsp = state.lsp_mut();
    lsp.completion_provider = Some(assist.clone());
    lsp.hover_provider = Some(assist.clone());
    lsp.definition_provider = Some(assist);
}

/// Whether typing `c` asks for completions: a letter, or a character that starts a TeX command,
/// a PlantUML directive, builtin, or color, or comes before a value.
pub fn is_trigger(c: char) -> bool {
    c.is_alphabetic() || matches!(c, '_' | '\\' | '!' | '#' | '%' | ':' | '=' | '@')
}

fn range(text: &Rope, r: std::ops::Range<usize>) -> lsp_types::Range {
    lsp_types::Range {
        start: text.offset_to_position(r.start),
        end: text.offset_to_position(r.end),
    }
}

/// The protocol's kind for a completion item.
pub fn kind(kind: CompletionKind) -> CompletionItemKind {
    match kind {
        CompletionKind::Header => CompletionItemKind::MODULE,
        CompletionKind::Keyword | CompletionKind::Directive => CompletionItemKind::KEYWORD,
        CompletionKind::Name => CompletionItemKind::VARIABLE,
        CompletionKind::Shape => CompletionItemKind::ENUM_MEMBER,
        CompletionKind::Class => CompletionItemKind::CLASS,
        CompletionKind::Theme | CompletionKind::Value => CompletionItemKind::VALUE,
        CompletionKind::Attribute => CompletionItemKind::PROPERTY,
        CompletionKind::Color => CompletionItemKind::COLOR,
        CompletionKind::Function | CompletionKind::Command => CompletionItemKind::FUNCTION,
        _ => CompletionItemKind::TEXT,
    }
}

/// The completion items at `offset`.
fn items(text: &Rope, offset: usize, lang: Option<Lang>) -> Vec<CompletionItem> {
    let src = text.to_string();
    ide::complete(&src, offset, lang)
        .into_iter()
        .map(|c| CompletionItem {
            kind: Some(kind(c.kind)),
            detail: c.detail,
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range: range(text, c.replace),
                new_text: c.label.clone(),
            })),
            label: c.label,
            ..Default::default()
        })
        .collect()
}

impl CompletionProvider for Assist {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let (text, lang) = (text.clone(), self.lang);
        cx.background_executor()
            .spawn(async move { Ok(CompletionResponse::Array(items(&text, offset, lang))) })
    }

    fn is_completion_trigger(&self, _offset: usize, new_text: &str, cx: &mut App) -> bool {
        let mut chars = new_text.chars();
        crate::settings::config(cx).completion
            && matches!((chars.next(), chars.next()), (Some(c), None) if is_trigger(c))
    }
}

impl HoverProvider for Assist {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let (text, lang) = (text.clone(), self.lang);
        cx.background_executor().spawn(async move {
            let src = text.to_string();
            Ok(ide::hover(&src, offset, lang).map(|h| Hover {
                contents: HoverContents::Markup(MarkupContent {
                    kind: MarkupKind::Markdown,
                    value: h.text,
                }),
                range: Some(range(&text, h.range)),
            }))
        })
    }
}

/// The location go to definition reports for the source pane's own text.
fn source_uri() -> Option<Uri> {
    "sirene:source".parse().ok()
}

/// Where the name at `offset` is first mentioned, from the mention at `offset`.
fn definitions(text: &Rope, offset: usize, lang: Option<Lang>) -> Vec<LocationLink> {
    let src = text.to_string();
    let refs = ide::references(&src, offset, lang);
    let (Some(target), Some(origin), Some(uri)) = (
        refs.first(),
        refs.iter().find(|r| r.start <= offset && offset <= r.end),
        source_uri(),
    ) else {
        return Vec::new();
    };
    vec![LocationLink {
        origin_selection_range: Some(range(text, origin.clone())),
        target_uri: uri,
        target_range: range(text, target.clone()),
        target_selection_range: range(text, target.clone()),
    }]
}

impl DefinitionProvider for Assist {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<LocationLink>>> {
        let (text, lang) = (text.clone(), self.lang);
        cx.background_executor()
            .spawn(async move { Ok(definitions(&text, offset, lang)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_replace_the_typed_word() {
        let text = Rope::from("flowchart LR\n  A --> B\n  sub");
        let got = items(&text, text.len(), None);
        assert_eq!(got.len(), 1);
        let Some(CompletionTextEdit::Edit(edit)) = &got[0].text_edit else {
            panic!("{got:?}");
        };
        assert_eq!(edit.new_text, "subgraph");
        assert_eq!(edit.range.start, lsp_types::Position::new(2, 2));
        assert_eq!(edit.range.end, lsp_types::Position::new(2, 5));
    }

    #[test]
    fn definitions_go_to_the_first_mention() {
        let text = Rope::from("flowchart LR\n  A --> B\n  B --> C");
        let got = definitions(&text, text.len() - 7, None);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].target_selection_range.start,
            lsp_types::Position::new(1, 8)
        );
        assert_eq!(
            got[0].origin_selection_range.map(|r| r.start),
            Some(lsp_types::Position::new(2, 2))
        );
    }

    #[test]
    fn triggers() {
        for c in ['a', 'Z', '\\', '!', '#', '%', ':', '=', '@'] {
            assert!(is_trigger(c), "{c}");
        }
        for c in [' ', '\n', '1', '"', '[', '-'] {
            assert!(!is_trigger(c), "{c}");
        }
    }
}
