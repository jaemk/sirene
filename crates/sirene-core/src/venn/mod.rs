//! Mermaid venn diagrams (MVENN-*): sets drawn as circles sized and overlapped by their sizes.

pub mod layout;
mod parser;

use std::collections::{HashMap, HashSet};

use rowan::GreenNode;

pub(crate) use parser::HEADERS;

use crate::diagnostic::Diagnostic;
use crate::flowchart::text;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{SyntaxElement, SyntaxNode};

/// The most sets in one union: the layout's work grows with every pair and every region a
/// union holds.
const MAX_UNION: usize = 8;

/// The most sets: placing each one tries every point its overlaps give against every pair, so
/// the layout's work grows with the fifth power of the sets (200 took 16 s).
const MAX_SETS: usize = 64;

/// The most unions: each is a term the layout's loss computes thousands of times, and a region
/// whose label is placed with its own search.
const MAX_UNIONS: usize = 128;

/// The largest size: the layout squares areas, and a larger one overflows to NaN geometry.
const MAX_SIZE: f64 = 1e100;

/// A set (one name) or an overlap of sets (two or more).
#[derive(Debug, Clone, PartialEq)]
pub struct Subset {
    /// The set names, sorted.
    pub sets: Vec<String>,
    /// The size: the given one, or 10 divided by the square of the number of sets.
    pub size: f64,
    pub label: Option<String>,
}

/// A `text` node placed inside a set or overlap.
#[derive(Debug, Clone, PartialEq)]
pub struct TextNode {
    /// The sets of the region it sits in, sorted.
    pub sets: Vec<String>,
    pub id: String,
    pub label: Option<String>,
}

impl TextNode {
    /// The label, or the id when there is none.
    pub fn text(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }
}

/// A `style` statement: CSS-like properties for sets, overlaps, or text nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// The ids it targets, sorted: one set or text id, or the sets of an overlap.
    pub targets: Vec<String>,
    /// Property names and values in order, e.g. `("fill", "#f00")`.
    pub properties: Vec<(String, String)>,
}

/// A venn diagram (MVENN-2).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Venn {
    pub title: Option<String>,
    /// Sets and overlaps in source order.
    pub subsets: Vec<Subset>,
    pub texts: Vec<TextNode>,
    pub styles: Vec<Style>,
}

impl Venn {
    /// The last value of `property` styled on `targets` (sorted ids), if any.
    pub fn style(&self, targets: &[String], property: &str) -> Option<&str> {
        self.styles
            .iter()
            .filter(|s| s.targets == targets)
            .flat_map(|s| &s.properties)
            .filter(|(k, _)| k == property)
            .map(|(_, v)| v.as_str())
            .next_back()
    }

    /// The regions to draw: the subsets, then each pair inside a union of three or more sets
    /// that is not declared, sized a quarter of the smaller set, so the union has room (MVENN-3).
    pub fn regions(&self) -> Vec<Subset> {
        let mut out = self.subsets.clone();
        let mut sizes: HashMap<&str, f64> = HashMap::new();
        for s in &self.subsets {
            if let [set] = &s.sets[..] {
                sizes.insert(set, s.size);
            }
        }
        let size = |set: &String| sizes.get(set.as_str()).copied();
        let mut seen: HashSet<Vec<String>> = self.subsets.iter().map(|s| s.sets.clone()).collect();
        for s in &self.subsets {
            if s.sets.len() < 3 {
                continue;
            }
            for (i, a) in s.sets.iter().enumerate() {
                for b in &s.sets[i + 1..] {
                    let pair = vec![a.clone(), b.clone()];
                    if !seen.insert(pair.clone()) {
                        continue;
                    }
                    let size = match (size(a), size(b)) {
                        (Some(x), Some(y)) => x.min(y) / 4.0,
                        _ => 2.5,
                    };
                    out.push(Subset {
                        sets: pair,
                        size,
                        label: None,
                    });
                }
            }
        }
        out
    }

    /// The name a set is shown by: its label, or its id.
    pub fn name<'a>(&'a self, set: &'a str) -> &'a str {
        self.subsets
            .iter()
            .rev()
            .find(|s| s.sets.len() == 1 && s.sets[0] == set)
            .and_then(|s| s.label.as_deref())
            .unwrap_or(set)
    }
}

/// The result of parsing venn source: a lossless syntax tree plus diagnostics.
#[derive(Debug, Clone)]
pub struct Parse {
    green: GreenNode,
    diagnostics: Vec<Diagnostic>,
}

/// `text` trimmed, without surrounding double quotes.
fn unquote(text: &str) -> String {
    let t = text.trim();
    t.strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(t)
        .to_owned()
}

/// The ids in a statement's `ID_LIST`, unquoted.
fn ids(node: &SyntaxNode) -> Vec<String> {
    node.children()
        .find(|n| n.kind() == ID_LIST)
        .into_iter()
        .flat_map(|l| l.children_with_tokens())
        .filter_map(SyntaxElement::into_token)
        .filter(|t| matches!(t.kind(), IDENT | STRING))
        .map(|t| unquote(t.text()))
        .collect()
}

/// The text of a `LABEL` child, unquoted and trimmed.
fn label(node: &SyntaxNode) -> Option<String> {
    let l = node.children().find(|n| n.kind() == LABEL)?;
    l.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|t| matches!(t.kind(), STRING | TEXT))
        .map(|t| unquote(t.text()))
}

/// `fill:#f00, color: red` as name and value pairs; commas inside parentheses do not split.
fn properties(css: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut push = |part: &str| {
        if let Some((k, v)) = part.split_once(':') {
            let k = k.trim();
            if !k.is_empty() {
                out.push((k.to_owned(), unquote(v)));
            }
        }
    };
    for (i, c) in css.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                push(&css[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    push(&css[start..]);
    out
}

impl Parse {
    /// Root of the syntax tree. Its text is always identical to the parsed source.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Lowers the tree to a [`Venn`], with the parser's diagnostics and any unknown sets.
    pub fn lower(&self) -> (Venn, Vec<Diagnostic>) {
        let root = self.syntax();
        let mut chart = Venn::default();
        let mut diagnostics = self.diagnostics.clone();
        let mut known: Vec<String> = Vec::new();
        let mut current: Option<Vec<String>> = None;
        // Each subset's place by its sorted sets, and how many are unions.
        let mut index: HashMap<Vec<String>, usize> = HashMap::new();
        let mut unions = 0;
        for el in root.children_with_tokens() {
            if el.kind() == FRONTMATTER
                && let Some(tok) = el.as_token()
            {
                chart.title = text::frontmatter_title(tok.text());
            }
        }
        for node in root.children() {
            match node.kind() {
                TITLE_STMT => {
                    let t = node
                        .children_with_tokens()
                        .filter_map(SyntaxElement::into_token)
                        .find(|t| t.kind() == TEXT);
                    if let Some(t) = t {
                        chart.title = Some(unquote(t.text()));
                    }
                }
                SET_STMT => {
                    let mut sets = ids(&node);
                    if sets.is_empty() {
                        continue;
                    }
                    let union = node
                        .first_token()
                        .is_some_and(|t| t.text().eq_ignore_ascii_case("union"));
                    if union {
                        sets.sort();
                        let twice: Vec<String> = (sets.windows(2))
                            .filter(|w| w[0] == w[1])
                            .map(|w| format!("`{}`", w[0]))
                            .collect();
                        if !twice.is_empty() {
                            let mut names = twice;
                            names.dedup();
                            diagnostics.push(Diagnostic::new(
                                node.text_range(),
                                format!(
                                    "a union names {} more than once; ignoring it",
                                    names.join(", ")
                                ),
                            ));
                            continue;
                        }
                        if sets.len() < 2 {
                            diagnostics.push(Diagnostic::new(
                                node.text_range(),
                                "a union needs two or more sets",
                            ));
                            continue;
                        }
                        if sets.len() > MAX_UNION {
                            diagnostics.push(Diagnostic::new(
                                node.text_range(),
                                format!("a union of more than {MAX_UNION} sets; ignoring it"),
                            ));
                            continue;
                        }
                        let unknown: Vec<&String> =
                            sets.iter().filter(|s| !known.contains(s)).collect();
                        if !unknown.is_empty() {
                            let names: Vec<String> =
                                unknown.iter().map(|s| format!("`{s}`")).collect();
                            diagnostics.push(Diagnostic::new(
                                node.text_range(),
                                format!(
                                    "unknown set {}: declare it with `set` first",
                                    names.join(", ")
                                ),
                            ));
                            continue;
                        }
                        if unions == MAX_UNIONS && !index.contains_key(&sets) {
                            diagnostics.push(Diagnostic::new(
                                node.text_range(),
                                format!("more than {MAX_UNIONS} unions; ignoring it"),
                            ));
                            continue;
                        }
                    } else if !known.contains(&sets[0]) {
                        if known.len() == MAX_SETS {
                            diagnostics.push(Diagnostic::new(
                                node.text_range(),
                                format!("more than {MAX_SETS} sets; ignoring it"),
                            ));
                            continue;
                        }
                        known.push(sets[0].clone());
                    }
                    sets.sort();
                    let number = node
                        .children_with_tokens()
                        .filter_map(SyntaxElement::into_token)
                        .find(|t| t.kind() == NUMBER);
                    let given = number
                        .as_ref()
                        .and_then(|t| t.text().trim_start_matches('+').parse::<f64>().ok());
                    let given = match (given, &number) {
                        (Some(n), Some(t)) if n > MAX_SIZE => {
                            diagnostics.push(Diagnostic::new(
                                t.text_range(),
                                "a size over 1e100; using the default size",
                            ));
                            None
                        }
                        _ => given,
                    };
                    let size = given.unwrap_or(10.0 / (sets.len() * sets.len()) as f64);
                    current = Some(sets.clone());
                    let given_label = label(&node);
                    // A repeated set or union keeps its place; the last size and label given win.
                    if let Some(&i) = index.get(&sets) {
                        let s = &mut chart.subsets[i];
                        s.size = size;
                        if given_label.is_some() {
                            s.label = given_label;
                        }
                        continue;
                    }
                    unions += usize::from(sets.len() > 1);
                    index.insert(sets.clone(), chart.subsets.len());
                    chart.subsets.push(Subset {
                        sets,
                        size,
                        label: given_label,
                    });
                }
                TEXT_STMT => {
                    let Some(id) = node
                        .children()
                        .find(|n| n.kind() == NODE)
                        .map(|n| unquote(&n.text().to_string()))
                    else {
                        continue;
                    };
                    let mut sets = ids(&node);
                    if sets.is_empty() {
                        match &current {
                            Some(c) => sets = c.clone(),
                            None => continue,
                        }
                    }
                    sets.sort();
                    // As for a union: each set named must be declared before, else the text
                    // has no region to go in.
                    let mut unknown: Vec<String> = sets
                        .iter()
                        .filter(|s| !known.contains(s))
                        .map(|s| format!("`{s}`"))
                        .collect();
                    if !unknown.is_empty() {
                        unknown.dedup();
                        diagnostics.push(Diagnostic::new(
                            node.text_range(),
                            format!(
                                "unknown set {}: declare it with `set` first",
                                unknown.join(", ")
                            ),
                        ));
                        continue;
                    }
                    chart.texts.push(TextNode {
                        sets,
                        id,
                        label: label(&node),
                    });
                }
                STYLE_STMT => {
                    let mut targets = ids(&node);
                    targets.sort();
                    let css = node
                        .children_with_tokens()
                        .filter_map(SyntaxElement::into_token)
                        .find(|t| t.kind() == STYLE_TEXT)
                        .map(|t| t.text().to_owned())
                        .unwrap_or_default();
                    chart.styles.push(Style {
                        targets,
                        properties: properties(&css),
                    });
                }
                _ => {}
            }
        }
        log::debug!("lowered a venn diagram");
        (chart, diagnostics)
    }
}

/// Parses venn source. Never fails; problems are reported as diagnostics.
pub fn parse(src: &str) -> Parse {
    let (green, diagnostics) = parser::parse(src);
    Parse { green, diagnostics }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_are_bounded() {
        let mut src = String::from("venn-beta\n");
        for i in 0..MAX_SETS + 2 {
            src.push_str(&format!("set S{i}\n"));
        }
        src.push_str("set S0 : 5\n");
        let (venn, d) = parse(&src).lower();
        let sets = venn.subsets.iter().filter(|s| s.sets.len() == 1).count();
        assert_eq!(sets, MAX_SETS);
        assert_eq!(venn.subsets[0].size, 5.0, "a known set can be set again");
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(d[0].message.contains("more than 64 sets"));
    }

    /// A repeated set or union is one subset, in its first place, with the last size and label
    /// given; so repeating a union adds no work to the layout.
    #[test]
    fn repeats_merge() {
        let mut src = String::from("venn-beta\nset A[\"Apple\"]\nset B\nset C\n");
        for _ in 0..1000 {
            src.push_str("union C,B,A\n");
        }
        src.push_str("union A,B[\"both\"]:2\nset A:5\nunion B,A\n");
        let (venn, d) = parse(&src).lower();
        assert!(d.is_empty(), "{d:?}");
        let got: Vec<(Vec<&str>, f64, Option<&str>)> = (venn.subsets.iter())
            .map(|s| {
                let sets = s.sets.iter().map(String::as_str).collect();
                (sets, s.size, s.label.as_deref())
            })
            .collect();
        assert_eq!(
            got,
            [
                (vec!["A"], 5.0, Some("Apple")),
                (vec!["B"], 10.0, None),
                (vec!["C"], 10.0, None),
                (vec!["A", "B", "C"], 10.0 / 9.0, None),
                (vec!["A", "B"], 2.5, Some("both")),
            ]
        );
        // The union's pairs other than `A & B` are added once each.
        let regions = venn.regions();
        assert_eq!(regions.len(), 7);
        assert_eq!(regions[5].sets, ["A", "C"]);
        assert_eq!(regions[6].sets, ["B", "C"]);
    }

    #[test]
    fn a_union_naming_a_set_twice_is_an_error() {
        let src = "venn-beta\nset A:10\nset B:10\nunion A,A:5\nunion B,A,B:2\nunion A,B\n";
        let (venn, d) = parse(src).lower();
        let messages: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "a union names `A` more than once; ignoring it",
                "a union names `B` more than once; ignoring it",
            ]
        );
        assert_eq!(venn.subsets.len(), 3);
        assert_eq!(venn.regions().len(), 3);
    }

    /// A `text` naming a set not declared before it is an error and left out, as a union is.
    #[test]
    fn text_naming_an_unknown_set_is_an_error() {
        let src = "venn-beta\nset A\ntext Q q1[\"orphan\"]\ntext B,A,B q2\nset B\ntext A,B q3\n";
        let (venn, d) = parse(src).lower();
        let messages: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "unknown set `Q`: declare it with `set` first",
                "unknown set `B`: declare it with `set` first",
            ]
        );
        let ids: Vec<&str> = venn.texts.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["q3"]);
    }

    #[test]
    fn unions_are_bounded() {
        let mut src = String::from("venn-beta\n");
        for i in 0..MAX_SETS {
            src.push_str(&format!("set S{i}\n"));
        }
        let mut unions = 0;
        'all: for i in 0..MAX_SETS {
            for j in i + 1..MAX_SETS {
                src.push_str(&format!("union S{i},S{j}\n"));
                unions += 1;
                if unions == MAX_UNIONS + 2 {
                    break 'all;
                }
            }
        }
        // A union already given can be given again.
        src.push_str("union S0,S1:1\n");
        let (venn, d) = parse(&src).lower();
        assert_eq!(venn.subsets.len(), MAX_SETS + MAX_UNIONS);
        assert_eq!(venn.subsets[MAX_SETS].size, 1.0);
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(d[0].message.contains("more than 128 unions"));
    }

    #[test]
    fn style_properties() {
        assert_eq!(
            properties("fill:#f00, color: \"red\" ,stroke: rgb(1, 2, 3),bad"),
            [
                ("fill".to_owned(), "#f00".to_owned()),
                ("color".to_owned(), "red".to_owned()),
                ("stroke".to_owned(), "rgb(1, 2, 3)".to_owned()),
            ]
        );
    }
}
