//! Collects an XY chart's axes and series (MXY-2).

use super::{Series, SeriesKind, XAxis, XyChart, format_number};
use crate::diagnostic::Diagnostic;
use crate::flowchart::text;
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{SyntaxNode, SyntaxToken};

pub(crate) fn lower(root: &SyntaxNode) -> (XyChart, Vec<Diagnostic>) {
    let mut c = XyChart::default();
    let mut diagnostics = Vec::new();
    let mut title = None;
    for el in root.children_with_tokens() {
        if el.kind() == FRONTMATTER
            && let Some(tok) = el.as_token()
        {
            title = text::frontmatter_title(tok.text());
        }
    }
    let mut series_nodes = Vec::new();
    for node in root.children() {
        match node.kind() {
            HEADER => {
                c.horizontal = token(&node, ORIENTATION)
                    .is_some_and(|t| t.text().eq_ignore_ascii_case("horizontal"));
            }
            TITLE_STMT => title = name(&node),
            AXIS_STMT => axis(&mut c, &node, &mut diagnostics),
            SERIES_STMT => {
                if token(&node, R_BRACKET).is_none() {
                    continue;
                }
                let kind = match token(&node, SERIES_KW)
                    .map(|t| t.text().to_ascii_lowercase())
                    .as_deref()
                {
                    Some("bar") => SeriesKind::Bar,
                    _ => SeriesKind::Line,
                };
                let mut values = Vec::new();
                let mut labels = Vec::new();
                let mut seen_bracket = false;
                let mut valid = true;
                for t in tokens(&node) {
                    match t.kind() {
                        L_BRACKET => seen_bracket = true,
                        NUMBER => match t.text().parse::<f64>() {
                            Ok(v) if v.is_finite() => {
                                values.push(v);
                                labels.push(None);
                            }
                            _ => {
                                diagnostics.push(Diagnostic::new(
                                    t.text_range(),
                                    "XY chart values must be finite; ignoring this series",
                                ));
                                valid = false;
                            }
                        },
                        STRING if seen_bracket => {
                            if let Some(l) = labels.last_mut() {
                                *l = Some(text::unquote(t.text()).to_owned());
                            }
                        }
                        _ => {}
                    }
                }
                if !valid {
                    continue;
                }
                let name = tokens(&node)
                    .take_while(|t| t.kind() != L_BRACKET)
                    .find(|t| matches!(t.kind(), TEXT | STRING))
                    .map(|t| text::unquote(t.text()).trim().to_owned())
                    .filter(|s| !s.is_empty());
                c.series.push(Series {
                    kind,
                    name,
                    values,
                    labels,
                });
                series_nodes.push(node);
            }
            ACC_TITLE_STMT => c.acc_title = text_of(&node, ACC_TEXT),
            ACC_DESCR_STMT => c.acc_descr = text_of(&node, ACC_TEXT),
            _ => {}
        }
    }
    if let XAxis::Categories(cats) = &c.x_axis
        && !cats.is_empty()
    {
        for (s, node) in c.series.iter().zip(&series_nodes) {
            check_len(s, cats.len(), node, &mut diagnostics);
        }
    }
    if c.y_range.is_some() {
        let bounds = c.y_bounds();
        let n = c.positions();
        for (s, node) in c.series.iter().zip(&series_nodes) {
            check_range(s, bounds, n, node, &mut diagnostics);
        }
    }
    c.title = title.filter(|t| !t.is_empty());
    (c, diagnostics)
}

/// A series with more values than there are categories: the extra values are not drawn.
fn check_len(s: &Series, n: usize, node: &SyntaxNode, diagnostics: &mut Vec<Diagnostic>) {
    if s.values.len() > n {
        let kind = match s.kind {
            SeriesKind::Line => "line",
            SeriesKind::Bar => "bar",
        };
        diagnostics.push(Diagnostic::warning(
            node.text_range(),
            format!(
                "this `{kind}` has {} values for {n} categories; the last {} are not drawn",
                s.values.len(),
                s.values.len() - n
            ),
        ));
    }
}

/// A series with values outside the `y-axis` range `(lo, hi)`: they are drawn at the range's
/// ends. `n` is the chart's number of positions; values past it are not drawn.
fn check_range(
    s: &Series,
    (lo, hi): (f64, f64),
    n: usize,
    node: &SyntaxNode,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let outside = s
        .values
        .iter()
        .take(n)
        .filter(|&&v| v < lo || v > hi)
        .count();
    if outside > 0 {
        let kind = match s.kind {
            SeriesKind::Line => "line",
            SeriesKind::Bar => "bar",
        };
        diagnostics.push(Diagnostic::warning(
            node.text_range(),
            format!(
                "this `{kind}` has {outside} of its values outside the y-axis range {} to {}; \
                 they are drawn at its ends",
                format_number(lo),
                format_number(hi)
            ),
        ));
    }
}

fn axis(c: &mut XyChart, node: &SyntaxNode, diagnostics: &mut Vec<Diagnostic>) {
    let x = token(node, AXIS_KW).is_some_and(|t| t.text().eq_ignore_ascii_case("x-axis"));
    // A list or range that did not parse leaves the axis as it was, apart from its title.
    let title = tokens(node)
        .take_while(|t| !matches!(t.kind(), L_BRACKET | NUMBER))
        .find(|t| matches!(t.kind(), TEXT | STRING))
        .map(|t| text::unquote(t.text()).trim().to_owned())
        .filter(|s| !s.is_empty());
    let mut numbers = Vec::new();
    let mut valid = true;
    for t in tokens(node).filter(|t| t.kind() == NUMBER) {
        match t.text().parse::<f64>() {
            Ok(v) if v.is_finite() => numbers.push(v),
            _ => {
                diagnostics.push(Diagnostic::new(
                    t.text_range(),
                    "XY chart axis values must be finite; ignoring this range",
                ));
                valid = false;
            }
        }
    }
    if !valid {
        numbers.clear();
    }
    let range = match numbers[..] {
        [lo, hi] if lo > hi => {
            diagnostics.push(Diagnostic::warning(
                node.text_range(),
                format!(
                    "the range runs down from {} to {}; drawing it from {} to {}",
                    format_number(lo),
                    format_number(hi),
                    format_number(hi),
                    format_number(lo)
                ),
            ));
            Some((hi, lo))
        }
        [lo, hi] => Some((lo, hi)),
        _ => None,
    };
    let list = token(node, L_BRACKET).is_some();
    if x {
        c.x_title = title;
        if list && token(node, R_BRACKET).is_some() {
            let cats = tokens(node)
                .skip_while(|t| t.kind() != L_BRACKET)
                .filter(|t| matches!(t.kind(), TEXT | STRING))
                .map(|t| text::unquote(t.text()).trim().to_owned())
                .collect();
            c.x_axis = XAxis::Categories(cats);
        } else if let Some((min, max)) = range {
            c.x_axis = XAxis::Range { min, max };
        }
    } else {
        c.y_title = title;
        if list {
            diagnostics.push(Diagnostic::new(
                node.text_range(),
                "the y-axis takes a range (`min --> max`), not categories",
            ));
        }
        if range.is_some() {
            c.y_range = range;
        }
    }
}

fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children_with_tokens().filter_map(|e| e.into_token())
}

fn token(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    tokens(node).find(|t| t.kind() == kind)
}

fn text_of(node: &SyntaxNode, kind: SyntaxKind) -> Option<String> {
    token(node, kind).map(|t| t.text().trim().to_owned())
}

/// The first `TEXT` or `STRING`, unquoted and trimmed.
fn name(node: &SyntaxNode) -> Option<String> {
    tokens(node)
        .find(|t| matches!(t.kind(), TEXT | STRING))
        .map(|t| text::unquote(t.text()).trim().to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn many_series_with_a_y_range_lower_quickly() {
        // 40000 series on a numeric x-axis: over 10 s when each series' range check walked
        // every series.
        let mut src = String::from("xychart-beta\n  x-axis 0 --> 10\n  y-axis 0 --> 100\n");
        for _ in 0..40_000 {
            src.push_str("  line [1, 2, 3, 4, 5]\n");
        }
        src.push_str("  line [1, 200, 3]\n");
        let started = cpu_time::ThreadTime::now();
        let (c, diagnostics) = crate::xychart::parse(&src).lower();
        let elapsed = started.elapsed();
        assert_eq!(c.series.len(), 40_001);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "this `line` has 1 of its values outside the y-axis range 0 to 100; they are drawn \
              at its ends"
            ]
        );
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "lowering took {elapsed:?}"
        );
    }
}
