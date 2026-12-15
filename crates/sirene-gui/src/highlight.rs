//! Colors the source pane from sirene's parsers (GUISHE-13).

use std::ops::Range;
use std::rc::Rc;

use gpui::base::input::{
    FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory, Rope,
};
use gpui::component::input::EditorState;
use gpui::{Context, HighlightStyle, SharedString, Window};
use sirene_core::diagram::Lang;
use sirene_core::highlight::{Class, highlight};

/// Highlights a source read as `lang`, or detected when `None`.
pub fn factory(lang: Option<Lang>) -> InputHighlighterFactory {
    Rc::new(move |_| {
        Some(Box::new(Highlighter {
            lang,
            spans: Vec::new(),
        }))
    })
}

/// The editor theme's name for `class`; a class it has no name for is plain text.
fn name(class: Class) -> Option<&'static str> {
    Some(match class {
        Class::Keyword => "keyword",
        Class::Comment => "comment",
        Class::Meta => "preproc",
        Class::String => "string",
        Class::Number => "number",
        Class::Operator => "operator",
        Class::Punctuation => "punctuation",
        Class::Name => "variable",
        Class::Attribute => "attribute",
        _ => return None,
    })
}

struct Highlighter {
    lang: Option<Lang>,
    spans: Vec<(Range<usize>, Class)>,
}

/// Runs covering all of `range`: the classified spans in it, and plain text between them.
fn runs(
    spans: &[(Range<usize>, Class)],
    range: &Range<usize>,
    resolver: &dyn HighlightStyleResolver,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut out = Vec::new();
    let mut at = range.start;
    let first = spans.partition_point(|(r, _)| r.end <= range.start);
    for (r, class) in &spans[first..] {
        if r.start >= range.end {
            break;
        }
        let (start, end) = (r.start.max(at), r.end.min(range.end));
        if start > at {
            out.push((at..start, HighlightStyle::default()));
        }
        out.push((
            start..end,
            name(*class)
                .and_then(|n| resolver.style(n))
                .unwrap_or_default(),
        ));
        at = end;
    }
    if at < range.end {
        out.push((at..range.end, HighlightStyle::default()));
    }
    out
}

impl InputHighlighter for Highlighter {
    fn language(&self) -> SharedString {
        "sirene".into()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
        self.spans = highlight(&text.to_string(), self.lang);
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        runs(&self.spans, range, resolver)
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use gpui::component::highlighter::HighlightTheme;

    use super::*;

    #[test]
    fn runs_cover_the_range_in_both_themes() {
        let src = "flowchart LR\n  A[\"x\"] --> B %% c\n";
        let spans = highlight(src, None);
        for theme in [
            HighlightTheme::default_light(),
            HighlightTheme::default_dark(),
        ] {
            for range in [0..src.len(), 3..20, 14..14] {
                let mut at = range.start;
                for (r, _) in runs(&spans, &range, theme.as_ref()) {
                    assert_eq!(r.start, at);
                    assert!(r.end > r.start && r.end <= range.end);
                    at = r.end;
                }
                assert_eq!(at, range.end);
            }
            for class in [Class::Keyword, Class::Comment, Class::String] {
                let style = name(class).and_then(|n| theme.style(n));
                assert!(style.is_some_and(|s| s.color.is_some()), "{class:?}");
            }
        }
    }
}
