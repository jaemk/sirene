//! Venn diagrams as text (MVENN-5): each set and overlap on a line, with its text nodes under
//! it.

use super::{Options, width};
use crate::venn::Venn;

/// Renders `chart` as text (MVENN-5).
pub fn render(chart: &Venn, _options: &Options) -> String {
    let mut rows: Vec<String> = Vec::new();
    let mut listed: Vec<&[String]> = Vec::new();
    let heading = |sets: &[String]| -> String {
        let names: Vec<&str> = sets.iter().map(|s| chart.name(s)).collect();
        names.join(" & ")
    };
    let texts = |rows: &mut Vec<String>, sets: &[String]| {
        for t in chart.texts.iter().filter(|t| t.sets == sets) {
            rows.push(format!("  - {}", t.text()));
        }
    };
    for s in &chart.subsets {
        if listed.contains(&s.sets.as_slice()) {
            continue;
        }
        listed.push(&s.sets);
        let label = chart
            .subsets
            .iter()
            .rev()
            .filter(|o| o.sets == s.sets)
            .find_map(|o| o.label.as_deref());
        rows.push(match (s.sets.len(), label) {
            (1, _) => heading(&s.sets),
            (_, Some(l)) => format!("{}: {l}", heading(&s.sets)),
            (_, None) => heading(&s.sets),
        });
        texts(&mut rows, &s.sets);
    }
    // Text nodes in regions no statement declares, between sets that are: a text naming a set
    // that is not has no region, and is not drawn.
    let declared = |set: &String| {
        chart
            .subsets
            .iter()
            .any(|s| matches!(&s.sets[..], [only] if only == set))
    };
    for t in &chart.texts {
        if !listed.contains(&t.sets.as_slice()) && t.sets.iter().all(declared) {
            listed.push(&t.sets);
            rows.push(heading(&t.sets));
            texts(&mut rows, &t.sets);
        }
    }
    let mut out = String::new();
    if let Some(t) = chart
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let w = rows.iter().map(|r| width(r)).max().unwrap_or(0);
        let pad = (w - width(t)).max(0) / 2;
        out.push_str(&" ".repeat(pad as usize));
        out.push_str(t);
        out.push('\n');
        if !rows.is_empty() {
            out.push('\n');
        }
    }
    for r in rows {
        out.push_str(r.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::venn::{Subset, TextNode};

    /// A text node in an undeclared region of declared sets is listed under that region; one
    /// naming a set no statement declares is not, as the drawing leaves it out.
    #[test]
    fn texts_of_undeclared_sets_are_left_out() {
        let set = |s: &str| Subset {
            sets: vec![s.into()],
            size: 10.0,
            label: None,
        };
        let text = |sets: &[&str], id: &str| TextNode {
            sets: sets.iter().map(|&s| s.into()).collect(),
            id: id.into(),
            label: None,
        };
        let chart = Venn {
            subsets: vec![set("A"), set("B")],
            texts: vec![text(&["A", "B"], "ab"), text(&["Q"], "orphan")],
            ..Venn::default()
        };
        assert_eq!(render(&chart, &Options::ASCII), "A\nB\nA & B\n  - ab\n");
    }
}
