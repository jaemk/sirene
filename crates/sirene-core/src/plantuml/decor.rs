//! `header`, `footer`, `caption`, and `legend` statements (PCOM-1), read by every kind that
//! reads the shared statements and by the sequence kind, the `title` of the kinds whose drawing
//! has none, the statements among the lines of the kinds whose body another reader reads, and
//! the diagnostics for the formulas.
//!
//! A statement is read where it is found and recorded in a list kept for the lowering in
//! progress; [`apply`] then wraps the lowered diagram in them. The lowering runs on one thread
//! at a time and [`Parse::lower`](super::Parse::lower) clears the list before and takes it after.

use std::cell::RefCell;
use std::collections::HashSet;

use rowan::{TextRange, TextSize};

use super::lines::{self, Common, Cursor, Line, word};
use crate::decor::{Banner, Decorated, Decorations, HAlign, Legend, VAlign};
use crate::diagnostic::Diagnostic;
use crate::diagram::Diagram;
use crate::flowchart::Delim;
use crate::syntax::SyntaxNode;

/// Which decoration a statement is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// The title of a kind that does not draw one itself.
    Title,
    Header,
    Footer,
    Caption,
    Legend,
}

/// A decoration statement read: its lines of text, each with the source range it was read
/// from, and its position.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    pub slot: Slot,
    pub lines: Vec<(String, TextRange)>,
    pub horizontal: HAlign,
    pub vertical: VAlign,
}

thread_local! {
    static READ: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
    /// The start of each line [`claim`] read as a setting.
    static SETTINGS: RefCell<HashSet<TextSize>> = RefCell::default();
}

/// Starts a lowering with no decorations or settings read.
pub(crate) fn reset() {
    READ.with_borrow_mut(Vec::clear);
    SETTINGS.with_borrow_mut(HashSet::clear);
}

/// The start of each line [`claim`] read as a setting since [`reset`], for `skin` to read.
pub(crate) fn take_settings() -> HashSet<TextSize> {
    SETTINGS.with_borrow_mut(std::mem::take)
}

/// Records a statement read.
pub(crate) fn record(item: Item) {
    READ.with_borrow_mut(|items| items.push(item));
}

/// Records the title `text`, read from `range` with its lines separated by `\n`, of a kind
/// that does not draw one itself.
pub(crate) fn title(text: &str, range: TextRange) {
    record(Item {
        slot: Slot::Title,
        lines: text.split('\n').map(|l| (l.to_owned(), range)).collect(),
        horizontal: HAlign::Center,
        vertical: VAlign::Top,
    });
}

/// The statements read since [`reset`].
pub(crate) fn take() -> Vec<Item> {
    READ.with_borrow_mut(std::mem::take)
}

fn position(word: &str) -> Option<Result<HAlign, VAlign>> {
    match word.to_ascii_lowercase().as_str() {
        "left" => Some(Ok(HAlign::Left)),
        "right" => Some(Ok(HAlign::Right)),
        "center" => Some(Ok(HAlign::Center)),
        "top" => Some(Err(VAlign::Top)),
        "bottom" => Some(Err(VAlign::Bottom)),
        _ => None,
    }
}

/// The positions in `words`, when every word is one: the last horizontal and the last
/// vertical.
fn positions(rest: &str) -> Option<(Option<HAlign>, Option<VAlign>)> {
    let (mut h, mut v) = (None, None);
    for w in rest.split_whitespace() {
        match position(w)? {
            Ok(a) => h = Some(a),
            Err(a) => v = Some(a),
        }
    }
    Some((h, v))
}

/// The closers of a block `slot` opens.
fn closers(slot: Slot) -> Option<[&'static str; 2]> {
    match slot {
        Slot::Title => Some(["end title", "endtitle"]),
        Slot::Header => Some(["end header", "endheader"]),
        Slot::Footer => Some(["end footer", "endfooter"]),
        Slot::Legend => Some(["end legend", "endlegend"]),
        Slot::Caption => None,
    }
}

fn name(slot: Slot) -> &'static str {
    match slot {
        Slot::Title => "title",
        Slot::Header => "header",
        Slot::Footer => "footer",
        Slot::Caption => "caption",
        Slot::Legend => "legend",
    }
}

/// Reads the statement at `line` when it is a `title`, `header`, `footer`, `caption`, or
/// `legend` that is drawn, with its block. The forms:
///
/// - `title text`, or `title` and the lines up to `end title`;
/// - `header text`, `header: text`, `left|right|center header text`;
/// - `header`, `header left|right|center`, `left|right|center header`, and the lines up to
///   `end header` (the same for `footer`);
/// - `caption text`;
/// - `legend [top|bottom] [left|right|center]` and the lines up to `end legend`, or
///   `legend [top|bottom] [left|right|center] [:] text` on one line.
///
/// Anything else is not read: `None`, with nothing consumed.
pub(crate) fn statement(line: &Line, cursor: &mut Cursor, d: &mut Vec<Diagnostic>) -> Option<Item> {
    let t = line.text.as_str();
    let first = word(t);
    let rest = t[first.len()..].trim_start();
    let (prefix, slot, rest) = match first.to_ascii_lowercase().as_str() {
        "title" => (None, Slot::Title, rest),
        "header" => (None, Slot::Header, rest),
        "footer" => (None, Slot::Footer, rest),
        "caption" => (None, Slot::Caption, rest),
        "legend" => (None, Slot::Legend, rest),
        side @ ("left" | "right" | "center") => {
            let side = position(side)?.ok()?;
            let second = word(rest);
            let slot = match second.to_ascii_lowercase().as_str() {
                "header" => Slot::Header,
                "footer" => Slot::Footer,
                _ => return None,
            };
            (Some(side), slot, rest[second.len()..].trim_start())
        }
        _ => return None,
    };
    let default = match slot {
        Slot::Header => HAlign::Right,
        _ => HAlign::Center,
    };
    let mut item = Item {
        slot,
        lines: Vec::new(),
        horizontal: prefix.unwrap_or(default),
        vertical: VAlign::Bottom,
    };
    // A block: nothing, or only positions, after the keyword. A header or footer has no
    // vertical position, and one with a position before its keyword takes none after it.
    let pos = positions(rest).filter(|(_, v)| slot == Slot::Legend || v.is_none());
    let bare = slot == Slot::Title || prefix.is_some();
    let block = if slot == Slot::Caption || (bare && !rest.is_empty()) {
        None
    } else {
        pos
    };
    if let Some((h, v)) = block {
        if let Some(h) = h {
            item.horizontal = h;
        }
        if let Some(v) = v {
            item.vertical = v;
        }
        let closers = closers(slot)?;
        let (body, end) = cursor.until(&closers);
        if end.is_none() {
            d.push(Diagnostic::new(
                line.range,
                format!("unclosed `{}`: expected `{}`", name(slot), closers[0]),
            ));
        }
        for l in body {
            push_lines(&mut item, &l.text, l.range);
        }
        return Some(item);
    }
    let mut rest = rest;
    if slot == Slot::Legend {
        // `legend [top|bottom] [left|right|center] text`: the legend on one line.
        while let Some(p) = position(word(rest)) {
            match p {
                Ok(h) => item.horizontal = h,
                Err(v) => item.vertical = v,
            }
            rest = rest[word(rest).len()..].trim_start();
        }
    }
    let text = rest.strip_prefix(':').unwrap_or(rest).trim();
    if text.is_empty() {
        return None;
    }
    push_lines(&mut item, text, line.range);
    Some(item)
}

/// A kind whose body another reader reads, and so what in its lines can be a statement that the
/// kinds share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Raw {
    Json,
    Yaml,
    Dot,
    Ebnf,
    Regex,
    Salt,
    Board,
    Wire,
}

/// Whether `line` starts at the start of its line in `src`.
fn unindented(line: &Line, src: &str) -> bool {
    let at = usize::from(line.range.start());
    at == 0 || src.as_bytes().get(at - 1) == Some(&b'\n')
}

/// Whether `line`, which starts an `item` (a block or not), can be a decoration in a `raw` body,
/// and not that body's own syntax.
fn claimable(raw: Raw, line: &Line, (item, block): (&Item, bool), src: &str) -> bool {
    let after = &line.text[word(&line.text).len()..];
    // `title-case` and `header, x` are the body's.
    if !(after.is_empty() || after.starts_with(|c: char| c.is_whitespace() || c == ':')) {
        return false;
    }
    let rest = after.trim_start();
    match raw {
        Raw::Json | Raw::Board | Raw::Wire => true,
        // A line of a graph has an edge, a bracket, a brace, an assignment, or a semicolon. Its
        // title is its `label`.
        Raw::Dot => {
            item.slot != Slot::Title
                && !line.text.contains(['{', '}', '[', ']', ';', '='])
                && !line.text.contains("->")
        }
        // `Title | "name"` is a row of cells.
        Raw::Salt => block || !line.text.contains('|'),
        // `header = "x";` is a rule.
        Raw::Ebnf => !["=", ":=", "::="].iter().any(|d| rest.starts_with(d)),
        // `header: x` is a mapping, and an indented line may continue a value.
        Raw::Yaml => !rest.starts_with(':') && unindented(line, src),
        // Every line is a regex, `header x` included: only `title x` and a block with its closer
        // are not.
        Raw::Regex => block || item.slot == Slot::Title,
    }
}

/// Whether `line` is a setting in a `raw` body, for [`lines::common`] to read.
fn is_setting(raw: Raw, line: &Line, src: &str) -> bool {
    // No line of data starts with a bare word, so what PlantUML passes over there is a setting.
    let in_data = || lines::is_setting(line) || ["hide", "scale", "skin"].contains(&&*line.word());
    match raw {
        Raw::Dot => false,
        Raw::Json => in_data(),
        // `skinparam x: 1` is a mapping.
        Raw::Yaml => {
            let key = line.text.contains(": ") || line.text.ends_with(':');
            in_data() && !key && unindented(line, src)
        }
        Raw::Salt => lines::is_setting(line) && !line.text.contains('|'),
        Raw::Ebnf | Raw::Regex | Raw::Board | Raw::Wire => lines::is_setting(line),
    }
}

/// Whether an EBNF body is in a rule or a `(* comment *)`, whose lines are all its own, after the
/// lines read so far.
#[derive(Default)]
struct Rules {
    rule: bool,
    comment: bool,
}

impl Rules {
    fn read(&mut self, line: &str) {
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            let n = if self.comment {
                let end = rest.find("*)");
                self.comment = end.is_none();
                end.map_or(rest.len(), |n| n + 2)
            } else if rest.starts_with("(*") {
                self.comment = true;
                2
            } else {
                if !c.is_whitespace() {
                    self.rule = c != ';';
                }
                // A quoted text and a `? special ?` may hold a `;`.
                let end = if matches!(c, '"' | '\'' | '?') {
                    rest[1..].find(c)
                } else {
                    None
                };
                end.map_or(c.len_utf8(), |n| n + 2)
            };
            rest = &rest[n..];
        }
    }
}

/// Reads the decorations and settings among the lines of a `raw` kind's body, records them, and
/// gives the start of each line they use, for [`lines::body`] to blank. A block with no closer is
/// left to the body's reader.
pub(crate) fn claim(root: &SyntaxNode, raw: Raw, d: &mut Vec<Diagnostic>) -> HashSet<TextSize> {
    let src = root.text().to_string();
    let all = lines::read(root);
    // The last closer of each block, so that whether a block ends is known without reading the
    // lines after it (linear time).
    let last = |is: &dyn Fn(&Line) -> bool| all.iter().rposition(is).map_or(0, |i| i + 1);
    let ends = [Slot::Title, Slot::Header, Slot::Footer, Slot::Legend].map(|slot| {
        let closers = closers(slot).unwrap_or_default();
        (slot, last(&|l| closers.contains(&l.squeezed().as_str())))
    });
    let style_end = last(&|l| l.text.to_ascii_lowercase().contains("</style>"));
    let mut claimed = HashSet::new();
    let mut rules = Rules::default();
    let mut cursor = Cursor::new(all);
    while let Some(line) = cursor.next() {
        let at = cursor.position();
        let mut setting = false;
        let read = !(rules.rule || rules.comment) && {
            // A first read with no lines after it tells a block (which reads one line) from a
            // one-line statement (which reads none).
            let mut empty = Cursor::new(Vec::new());
            let item = statement(&line, &mut empty, &mut Vec::new());
            let block = empty.position() != 0;
            let item = item.filter(|item| {
                let closed = ends.iter().any(|(s, end)| *s == item.slot && *end > at);
                (!block || closed) && claimable(raw, &line, (item, block), &src)
            });
            match item {
                Some(_) if block => statement(&line, &mut cursor, d).map(record).is_some(),
                Some(item) => {
                    record(item);
                    true
                }
                None => {
                    // An open `<style>` is a regex.
                    let open = raw == Raw::Regex && line.text.starts_with('<') && style_end < at;
                    setting = !open
                        && is_setting(raw, &line, &src)
                        && !matches!(lines::common(&line, &mut cursor, d), Common::No);
                    setting
                }
            }
        };
        if read {
            let block = cursor.ranges_since(at);
            let lines = || block.iter().chain([&line.range]).map(|r| r.start());
            if setting {
                SETTINGS.with_borrow_mut(|s| s.extend(lines()));
            }
            claimed.extend(lines());
        } else if raw == Raw::Ebnf {
            rules.read(&line.text);
        }
    }
    claimed
}

/// Adds the lines of `text`, where `\n` breaks a line outside a formula, read from `range`. In a
/// header or footer `%page%` and `%lastpage%` are 1: a diagram is one page.
fn push_lines(item: &mut Item, text: &str, range: TextRange) {
    let paged = matches!(item.slot, Slot::Header | Slot::Footer);
    for l in super::creole::newlines(text).split('\n') {
        let line = if paged && l.contains('%') {
            l.replace("%page%", "1").replace("%lastpage%", "1")
        } else {
            l.to_owned()
        };
        item.lines.push((line, range));
    }
}

/// `diagram` with the decorations in `items` around it, and the diagnostics for their
/// formulas. A diagram with none is as it was. Of each kind the last statement is kept.
pub(crate) fn apply(
    diagram: Diagram,
    items: Vec<Item>,
    root: &SyntaxNode,
) -> (Diagram, Vec<Diagnostic>) {
    let mut decor = Decorations::default();
    let text = |item: &Item| {
        item.lines
            .iter()
            .map(|(l, _)| l.clone())
            .collect::<Vec<_>>()
    };
    for item in &items {
        let banner = || Banner {
            lines: text(item),
            align: item.horizontal,
        };
        match item.slot {
            Slot::Title => {
                let written = item.lines.iter().any(|(l, _)| !l.trim().is_empty());
                decor.title = written.then(banner);
            }
            Slot::Header => decor.header = Some(banner()),
            Slot::Footer => decor.footer = Some(banner()),
            Slot::Caption => decor.caption = Some(banner()),
            Slot::Legend => {
                decor.legend = Some(Legend {
                    lines: text(item),
                    horizontal: item.horizontal,
                    vertical: item.vertical,
                });
            }
        }
    }
    if decor.is_empty() || matches!(diagram, Diagram::Equation(_)) {
        return (diagram, Vec::new());
    }
    let diagnostics = diagnose(&items, &decor, root);
    let wrapped = Diagram::Decorated(Box::new(Decorated { diagram, decor }));
    (wrapped, diagnostics)
}

/// A diagnostic for each formula of the decorations that is drawn and does not typeset (and
/// without the `math` feature, for each one), on the formula where it is written.
fn diagnose(items: &[Item], decor: &Decorations, root: &SyntaxNode) -> Vec<Diagnostic> {
    let src = root.text().to_string();
    let mut used = HashSet::new();
    let mut out = Vec::new();
    // The statements that were not replaced by a later one of their kind.
    let last = |slot: Slot| items.iter().rev().find(|i| i.slot == slot);
    let kept = [
        (Slot::Title, decor.title.is_some()),
        (Slot::Header, decor.header.is_some()),
        (Slot::Footer, decor.footer.is_some()),
        (Slot::Caption, decor.caption.is_some()),
        (Slot::Legend, decor.legend.is_some()),
    ];
    for (slot, present) in kept {
        let Some(item) = last(slot).filter(|_| present) else {
            continue;
        };
        for (line, range) in &item.lines {
            out.extend(crate::flowchart::formula::errors_among(
                &src,
                [line.clone()],
                &[*range],
                &mut used,
                root.text_range(),
                Delim::Latex,
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(s: &str) -> Line {
        Line {
            text: s.to_owned(),
            range: TextRange::default(),
        }
    }

    fn read(first: &str, rest: &[&str]) -> (Option<Item>, Vec<String>, Option<String>) {
        let mut cursor = Cursor::new(rest.iter().map(|s| line(s)).collect());
        let mut d = Vec::new();
        let item = statement(&line(first), &mut cursor, &mut d);
        let msgs = d.into_iter().map(|d| d.message).collect();
        (item, msgs, cursor.next().map(|l| l.text))
    }

    fn texts(item: &Item) -> Vec<&str> {
        item.lines.iter().map(|(l, _)| l.as_str()).collect()
    }

    #[test]
    fn one_line_forms_have_default_positions() {
        let (h, ..) = read("header Page 1", &[]);
        let h = h.unwrap();
        assert_eq!((h.slot, h.horizontal), (Slot::Header, HAlign::Right));
        assert_eq!(texts(&h), ["Page 1"]);
        let (f, ..) = read("footer: the end", &[]);
        let f = f.unwrap();
        assert_eq!((f.slot, f.horizontal), (Slot::Footer, HAlign::Center));
        assert_eq!(texts(&f), ["the end"]);
        let (c, ..) = read("caption Figure 1", &[]);
        assert_eq!(c.unwrap().horizontal, HAlign::Center);
    }

    #[test]
    fn a_title_is_a_line_or_a_block() {
        for (src, want) in [
            ("title Page 1", vec!["Page 1"]),
            ("title: a\\nb", vec!["a", "b"]),
            // Positions are text for a title.
            ("title left", vec!["left"]),
        ] {
            let (item, _, next) = read(src, &["x"]);
            let item = item.unwrap();
            assert_eq!((item.slot, item.horizontal), (Slot::Title, HAlign::Center));
            assert_eq!(texts(&item), want, "{src}");
            assert_eq!(next.as_deref(), Some("x"));
        }
        let (item, msgs, next) = read("Title", &["a", "b", "endtitle", "after"]);
        assert_eq!(texts(&item.unwrap()), ["a", "b"]);
        assert!(msgs.is_empty());
        assert_eq!(next.as_deref(), Some("after"));
    }

    #[test]
    fn a_position_before_the_keyword_sets_the_alignment() {
        for (src, want) in [
            ("left header x", HAlign::Left),
            ("Center Header x", HAlign::Center),
            ("right footer x", HAlign::Right),
        ] {
            let (item, ..) = read(src, &[]);
            let item = item.unwrap();
            assert_eq!(item.horizontal, want, "{src}");
            assert_eq!(texts(&item), ["x"], "{src}");
        }
    }

    #[test]
    fn blocks_run_to_their_closer() {
        let (h, msgs, next) = read("header", &["a", "b", "end header", "after"]);
        let h = h.unwrap();
        assert_eq!(texts(&h), ["a", "b"]);
        assert!(msgs.is_empty());
        assert_eq!(next.as_deref(), Some("after"));
        let (f, ..) = read("left footer", &["x", "endfooter"]);
        let f = f.unwrap();
        assert_eq!((f.horizontal, texts(&f)), (HAlign::Left, vec!["x"]));
        let (f, ..) = read("footer right", &["x", "End  Footer"]);
        assert_eq!(f.unwrap().horizontal, HAlign::Right);
    }

    #[test]
    fn an_unclosed_block_is_one_error() {
        let (item, msgs, _) = read("legend", &["a"]);
        assert!(item.is_some());
        assert_eq!(msgs, ["unclosed `legend`: expected `end legend`"]);
    }

    #[test]
    fn legend_positions() {
        for (src, h, v) in [
            ("legend", HAlign::Center, VAlign::Bottom),
            ("legend left", HAlign::Left, VAlign::Bottom),
            ("legend right", HAlign::Right, VAlign::Bottom),
            ("legend top", HAlign::Center, VAlign::Top),
            ("legend top left", HAlign::Left, VAlign::Top),
            ("legend bottom right", HAlign::Right, VAlign::Bottom),
            ("LEGEND Top Right", HAlign::Right, VAlign::Top),
            ("legend center", HAlign::Center, VAlign::Bottom),
        ] {
            let (item, ..) = read(src, &["x", "endlegend"]);
            let item = item.unwrap_or_else(|| panic!("{src}"));
            assert_eq!((item.horizontal, item.vertical), (h, v), "{src}");
            assert_eq!(texts(&item), ["x"], "{src}");
        }
    }

    #[test]
    fn a_legend_with_text_on_its_line_is_one_line() {
        let (item, _, next) = read("legend hello", &["x"]);
        let item = item.unwrap();
        assert_eq!(texts(&item), ["hello"]);
        assert_eq!(
            (item.horizontal, item.vertical),
            (HAlign::Center, VAlign::Bottom)
        );
        assert_eq!(next.as_deref(), Some("x"));
        let (item, ..) = read("legend top left : a\\nb", &[]);
        let item = item.unwrap();
        assert_eq!(texts(&item), ["a", "b"]);
        assert_eq!(
            (item.horizontal, item.vertical),
            (HAlign::Left, VAlign::Top)
        );
    }

    #[test]
    fn a_backslash_n_breaks_a_line_outside_a_formula() {
        let (h, ..) = read("header a\\nb <latex>x \\neq y</latex>", &[]);
        assert_eq!(texts(&h.unwrap()), ["a", "b <latex>x \\neq y</latex>"]);
    }

    #[test]
    fn claim_is_linear_in_the_body() {
        let mut src = String::from("@startregex\nheader\nh\nend header\n");
        for i in 0..20000 {
            src.push_str(&format!("{i}\n"));
            if i % 1000 == 0 {
                src.push_str("legend\n");
            }
        }
        src.push_str("footer\nf\nendfooter\n@endregex\n");
        let root = super::super::parse(&src).syntax();
        for raw in [Raw::Regex, Raw::Json] {
            reset();
            let start = cpu_time::ThreadTime::now();
            let claimed = claim(&root, raw, &mut Vec::new());
            assert!(
                start.elapsed().as_secs() < 5,
                "{raw:?}: {:?}",
                start.elapsed()
            );
            let items = take();
            let slots: Vec<Slot> = items.iter().map(|i| i.slot).collect();
            // The `legend` lines have no closer and are left to the body.
            assert_eq!(slots, [Slot::Header, Slot::Footer], "{raw:?}");
            assert_eq!(texts(&items[0]), ["h"]);
            assert_eq!(texts(&items[1]), ["f"]);
            assert_eq!(claimed.len(), 6, "{raw:?}");
        }
    }

    #[test]
    fn a_block_claims_up_to_its_first_closer() {
        let src =
            "@startjson\nheader x\nlegend\na\nend legend\n[1]\nlegend\nb\nendlegend\n@endjson\n";
        let root = super::super::parse(src).syntax();
        reset();
        let claimed = claim(&root, Raw::Json, &mut Vec::new());
        let items = take();
        let lines: Vec<Vec<&str>> = items.iter().map(texts).collect();
        assert_eq!(lines, [vec!["x"], vec!["a"], vec!["b"]]);
        assert_eq!(claimed.len(), 7);
    }

    #[test]
    fn other_statements_are_not_read() {
        for s in ["titles x", "left x", "note left", "headers x", "caption"] {
            assert!(read(s, &[]).0.is_none(), "{s}");
        }
        assert!(read("left header", &["x", "end header"]).0.is_some());
        // `top` is text for a header, which has no vertical position.
        let (h, ..) = read("header top", &[]);
        assert_eq!(texts(&h.unwrap()), ["top"]);
    }
}
