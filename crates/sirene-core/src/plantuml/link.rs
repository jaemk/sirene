//! PlantUML links (`A <|-- B`, `A "1" *-[#red]-> "many" B : label`), shared by the class,
//! state, and description diagrams (PUML-2), and the `[[url]]` of an item (PUML-7).

use rowan::TextRange;

use crate::diagnostic::Diagnostic;
use crate::flowchart::{Arrow, Click, Flowchart, Stroke, Style};

use super::{creole, inline, lines};

/// A link line, with its ends in drawing order: an `up` or `left` link is turned around so
/// that `from` ranks first.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Link<'a> {
    pub from: &'a str,
    pub to: &'a str,
    /// The quoted labels beside each end, such as multiplicities.
    pub from_label: Option<String>,
    pub to_label: Option<String>,
    /// The text after `:`.
    pub label: Option<String>,
    pub start: Option<Arrow>,
    pub end: Option<Arrow>,
    pub stroke: Stroke,
    /// The rank span: one less than the number of dashes, and 0 for `left` and `right`.
    pub length: u8,
    /// Cleared by `[norank]`.
    pub constraint: bool,
    pub styles: Vec<Style>,
    /// The inline style after the far end, as written (PSKIN-4); empty with none.
    pub style: &'a str,
    /// The `[[url]]` after the far end, as written; empty with none.
    pub url: &'a str,
    /// Text after those and before the label that is not read; empty with none.
    pub rest: &'a str,
    /// Heads and bracket options that are not drawn, for warnings.
    pub unknown: Vec<String>,
    /// The arrow as written, from its first head to its last.
    pub arrow: &'a str,
    /// Whether the ends were swapped by `up` or `left`: `from` was written second.
    pub turned: bool,
}

const LEFT_HEADS: &[u8] = b"<|*o#x}{+^";
const RIGHT_HEADS: &[u8] = b">|*o#x{}+^";
/// Interface sockets and balls, longest first. Only the balls `()` and `0` at an end are drawn.
const SOCKETS_LEFT: &[&str] = &["()", "(0)", "0)", ")", "0"];
const SOCKETS_RIGHT: &[&str] = &["()", "(0)", "(0", "(", "0"];
const SOCKETS_INSIDE: &[&str] = &["()", "(0)", "(0", "0)", "0"];

fn left_head(h: &str) -> Option<Option<Arrow>> {
    Some(match h {
        "" => None,
        "<" | "<<" => Some(Arrow::Point),
        "<|" | "^" => Some(Arrow::Triangle),
        "*" => Some(Arrow::Diamond),
        "o" => Some(Arrow::HollowDiamond),
        "x" => Some(Arrow::Cross),
        "+" => Some(Arrow::CirclePlus),
        "()" | "0" => Some(Arrow::HollowCircle),
        "#" => Some(Arrow::HollowSquare),
        "}|" => Some(Arrow::OneMany),
        "}o" => Some(Arrow::ZeroMany),
        "|o" => Some(Arrow::ZeroOne),
        "||" => Some(Arrow::One),
        _ => return None,
    })
}

fn right_head(h: &str) -> Option<Option<Arrow>> {
    Some(match h {
        "" => None,
        ">" | ">>" => Some(Arrow::Point),
        "|>" | "^" => Some(Arrow::Triangle),
        "*" => Some(Arrow::Diamond),
        "o" => Some(Arrow::HollowDiamond),
        "x" => Some(Arrow::Cross),
        "+" => Some(Arrow::CirclePlus),
        "()" | "0" => Some(Arrow::HollowCircle),
        "#" => Some(Arrow::HollowSquare),
        "|{" => Some(Arrow::OneMany),
        "o{" => Some(Arrow::ZeroMany),
        "o|" => Some(Arrow::ZeroOne),
        "||" => Some(Arrow::One),
        _ => return None,
    })
}

/// Whether a link's shaft starts at byte `i`.
fn shaft_starts(b: &[u8], i: usize) -> bool {
    let next = b.get(i + 1).copied();
    let prev = i.checked_sub(1).map(|p| b[p]);
    match b[i] {
        b'-' => true,
        b'.' => {
            let head = |p: u8| match p {
                // A head needs a name before it.
                b'o' | b'x' => i >= 2 && gap(Some(b[i - 2])),
                _ => LEFT_HEADS.contains(&p),
            };
            matches!(next, Some(b'.' | b'[' | b'>' | b'|'))
                || prev.is_some_and(|p| p.is_ascii_whitespace() || head(p))
        }
        // A bold `==` or dotted `~~` shaft, doubled so `a = 1` is not a link.
        // `=up=>` puts a direction word between the two.
        c @ (b'=' | b'~') => {
            let word = b[i + 1..]
                .iter()
                .take_while(|b| b.is_ascii_alphabetic())
                .count();
            next.is_some_and(|n| n == c || n == b'[')
                || (word > 0 && b.get(i + 1 + word) == Some(&c))
        }
        _ => false,
    }
}

/// The byte where the shaft starts, outside quotes, brackets, and parentheses, before any `:`.
fn find_shaft(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    // A `:actor:` end.
    if b.first() == Some(&b':') {
        i = 1 + s[1..].find(':')? + 1;
    }
    let mut depth = 0usize;
    let mut quoted = false;
    while i < b.len() {
        let c = b[i];
        if quoted {
            quoted = c != b'"';
        } else if c == b'"' {
            quoted = true;
        } else if matches!(c, b'(' | b'[') {
            depth += 1;
        } else if matches!(c, b')' | b']') {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            if c == b':' {
                if b.get(i + 1) == Some(&b':') {
                    i += 2;
                    continue;
                }
                return None;
            }
            if i > 0 && shaft_starts(b, i) {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Whether byte `c` may come right before or after a head `o` or `x`, which otherwise ends or
/// starts a name.
fn gap(c: Option<u8>) -> bool {
    c.is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'"' | b')' | b']' | b'(' | b'['))
}

/// The byte index of the label's `:` in `s`, outside quotes and brackets, skipping a leading
/// `:actor:`.
fn label_colon(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    if b.first() == Some(&b':') {
        i = 1 + s[1..].find(':')? + 1;
    }
    let (mut depth, mut quoted) = (0usize, false);
    while i < b.len() {
        match b[i] {
            b'"' => quoted = !quoted,
            b'(' | b'[' if !quoted => depth += 1,
            b')' | b']' if !quoted => depth = depth.saturating_sub(1),
            b':' if !quoted && depth == 0 => {
                if b.get(i + 1) == Some(&b':') {
                    i += 2;
                    continue;
                }
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Where the name of a link's far end stops in `s`, outside quotes and brackets: at a `#` after a
/// space, a `<<` or `[[` that is closed, or the label's `:`.
fn tail_start(s: &str) -> usize {
    let colon = label_colon(s).unwrap_or(s.len());
    let b = &s.as_bytes()[..colon];
    let (last_url, last_stereotype) = (s.rfind("]]"), s.rfind(">>"));
    let (mut depth, mut quoted) = (0usize, false);
    let end = (0..b.len()).find(|&i| {
        // The end is not empty.
        let named = i > 0 && !quoted && depth == 0;
        let twice = b.get(i + 1) == Some(&b[i]);
        match b[i] {
            b'#' if named && b[i - 1].is_ascii_whitespace() => return true,
            b'<' if named && twice && last_stereotype > Some(i) => return true,
            b'[' if named && twice && last_url > Some(i) => return true,
            b'"' => quoted = !quoted,
            b'(' | b'[' if !quoted => depth += 1,
            b')' | b']' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
        false
    });
    end.unwrap_or(colon)
}

/// `s` split at the `[[url]]` it ends with, which is empty with none.
pub(crate) fn split_url(s: &str) -> (&str, &str) {
    let t = s.trim_end();
    match t.strip_suffix("]]").and_then(|b| b.rfind("[[")) {
        Some(at) if !t[at..t.len() - 2].contains(']') => (&s[..at], &t[at..]),
        _ => (s, ""),
    }
}

/// The `[[url]]` that `s` starts with, and the text after it. All of `s` when it is not closed.
pub(crate) fn leading_url(s: &str) -> (&str, &str) {
    let end = s.find("]]").map_or(s.len(), |i| i + 2);
    (&s[..end], s[end..].trim_start())
}

/// The link and tooltip that `[[url{tooltip} text]]` gives the item it is written after (PUML-7):
/// none for other text. It opens in the whole window, as PlantUML's do. `at` is where it is, for a
/// warning about a URL that is not drawn.
pub(crate) fn click(
    s: &str,
    at: TextRange,
    d: &mut Vec<Diagnostic>,
) -> (Option<Click>, Option<String>) {
    let (click, tooltip) = read_click(s);
    if let Some(problem) = click.as_ref().and_then(Click::problem) {
        d.push(Diagnostic::warning(at, problem));
    }
    (click, tooltip)
}

fn read_click(s: &str) -> (Option<Click>, Option<String>) {
    let inner = s
        .trim()
        .strip_prefix("[[")
        .and_then(|s| s.strip_suffix("]]"));
    match inner.and_then(creole::link_parts) {
        Some((url, tooltip, _)) if !url.is_empty() => {
            let click = Click::Link {
                url: url.to_owned(),
                target: Some("_top".to_owned()),
            };
            (Some(click), tooltip.map(lines::text))
        }
        _ => (None, None),
    }
}

/// The link of the first `[[url text]]` in an item's text, which the item gets when it has none of
/// its own (PUML-7). One that is not drawn is left out.
pub(super) fn in_text(text: &str) -> (Option<Click>, Option<String>) {
    let (click, tooltip) = creole::first_link(text).map_or((None, None), read_click);
    (click.filter(|c| c.problem().is_none()), tooltip)
}

/// Gives each item of `chart` with no link of its own the first one in its text.
pub(super) fn links_in_text(chart: &mut Flowchart) {
    for n in &mut chart.nodes {
        if n.click.is_none() {
            (n.click, n.tooltip) = in_text(&n.label.text);
        }
    }
    for e in &mut chart.edges {
        if e.click.is_none() {
            (e.click, e.tooltip) = e.label.as_ref().map_or((None, None), |l| in_text(&l.text));
        }
    }
    for s in &mut chart.subgraphs {
        if s.click.is_none() {
            (s.click, s.tooltip) = in_text(&s.title.text);
        }
    }
}

/// What follows an arrow.
struct FarEnd<'a> {
    end: &'a str,
    style: &'a str,
    url: &'a str,
    /// What is before the `:` and is none of these.
    rest: &'a str,
    /// The text after a `:`.
    label: Option<&'a str>,
}

/// Reads `END #style <<stereotype>> [[url]] : label`, with the parts between the end and the label
/// in any order. A stereotype is only for the settings, which are not by stereotype for links.
fn far_end(s: &str) -> FarEnd<'_> {
    let at = tail_start(s);
    let (end, mut tail) = s.split_at(at);
    let (mut style, mut url) = ("", "");
    loop {
        tail = tail.trim_start();
        if tail.starts_with('#') {
            (style, tail) = inline::split(tail);
        } else if let Some((_, after)) = lines::leading_stereotype(tail) {
            tail = after;
        } else if tail.starts_with("[[") && tail.contains("]]") {
            (url, tail) = leading_url(tail);
        } else {
            break;
        }
    }
    let colon = if tail.starts_with(':') {
        Some(0)
    } else {
        label_colon(tail)
    };
    FarEnd {
        end,
        style,
        url,
        rest: tail[..colon.unwrap_or(tail.len())].trim(),
        label: colon.map(|i| &tail[i + 1..]),
    }
}

/// A trailing `"label"` of `s`, when text is left before it.
fn trailing_quote(s: &str) -> (&str, Option<String>) {
    let s = s.trim_end();
    if let Some(body) = s.strip_suffix('"')
        && let Some(open) = body.rfind('"')
        && !body[..open].trim().is_empty()
    {
        return (
            body[..open].trim_end(),
            Some(lines::text(&body[open + 1..])),
        );
    }
    (s, None)
}

/// A leading `"label"` of `s`, when text is left after it.
fn leading_quote(s: &str) -> (&str, Option<String>) {
    let s = s.trim_start();
    if let Some(body) = s.strip_prefix('"')
        && let Some(close) = body.find('"')
        && !body[close + 1..].trim().is_empty()
    {
        return (
            body[close + 1..].trim_start(),
            Some(lines::text(&body[..close])),
        );
    }
    (s, None)
}

/// Reads a link line, or `None` when `s` has no arrow between two ends.
pub(crate) fn link(s: &str) -> Option<Link<'_>> {
    let b = s.as_bytes();
    let p = find_shaft(s)?;
    // Heads before the shaft, at most two, and an `o` or `x` only after a gap.
    let mut left = p;
    while left > 0 && p - left < 2 && LEFT_HEADS.contains(&b[left - 1]) {
        left -= 1;
    }
    while left < p && matches!(b[left], b'o' | b'x') && (left == 0 || !gap(Some(b[left - 1]))) {
        left += 1;
    }
    // An interface socket or ball before the shaft (`I )- [C]`), after a gap.
    if left == p
        && let Some(t) = SOCKETS_LEFT
            .iter()
            .find(|t| s[..p].ends_with(**t) && p > t.len() && gap(Some(b[p - t.len() - 1])))
    {
        left -= t.len();
    }
    // The shaft: dashes or dots, one `[options]`, and direction words between them.
    let mut q = p;
    let (mut dashes, mut dots, mut bold) = (0u8, false, false);
    let mut options = None;
    let mut direction = None;
    let mut inside = None;
    while q < b.len() {
        // A socket or ball between two parts of the shaft (`-(0-`).
        if q > p
            && inside.is_none()
            && let Some(t) = SOCKETS_INSIDE.iter().find(|t| {
                s[q..].starts_with(**t)
                    && matches!(b.get(q + t.len()), Some(b'-' | b'.' | b'=' | b'~'))
            })
        {
            inside = Some(*t);
            q += t.len();
            continue;
        }
        match b[q] {
            b'-' => dashes = dashes.saturating_add(1),
            b'.' | b'~' => {
                dashes = dashes.saturating_add(1);
                dots = true;
            }
            b'=' => {
                dashes = dashes.saturating_add(1);
                bold = true;
            }
            b'[' => {
                let close = q + s[q..].find(']')?;
                options = Some(&s[q + 1..close]);
                q = close;
            }
            c if c.is_ascii_alphabetic() => {
                let w = lines::word(&s[q..]);
                let after = b.get(q + w.len()).copied();
                let dir = w.to_ascii_lowercase();
                let known = [
                    "up", "u", "down", "d", "do", "left", "l", "le", "right", "r", "ri",
                ];
                if !known.contains(&dir.as_str())
                    || !matches!(after, Some(b'-' | b'.' | b'=' | b'~' | b'['))
                {
                    break;
                }
                direction = Some(dir);
                q += w.len();
                continue;
            }
            _ => break,
        }
        q += 1;
    }
    // Heads after the shaft.
    let mut right = q;
    while right < b.len() && right - q < 2 && RIGHT_HEADS.contains(&b[right]) {
        right += 1;
    }
    while right > q
        && matches!(b[right - 1], b'o' | b'x')
        && (right == b.len() || !gap(Some(b[right])))
    {
        right -= 1;
    }
    // An interface socket or ball after the shaft (`[C] -( I`), before a gap.
    if right == q
        && let Some(t) = SOCKETS_RIGHT.iter().find(|t| {
            s[q..].starts_with(**t) && q + t.len() < b.len() && gap(b.get(q + t.len()).copied())
        })
    {
        right += t.len();
    }
    let mut unknown = Vec::new();
    if let Some(t) = inside {
        unknown.push(format!("head `{t}`"));
    }
    let head = |h: &str, f: fn(&str) -> Option<Option<Arrow>>, unknown: &mut Vec<String>| {
        f(h).unwrap_or_else(|| {
            unknown.push(format!("head `{h}`"));
            None
        })
    };
    let start = head(&s[left..p], left_head, &mut unknown);
    let end = head(&s[q..right], right_head, &mut unknown);

    let (from, from_label) = trailing_quote(&s[..left]);
    let far = far_end(s[right..].trim_start());
    let style = far.style;
    let label = far.label.map(|l| lines::text(l.trim()));
    let (to, to_label) = leading_quote(far.end);
    let (from, to) = (from.trim(), to.trim());
    if from.is_empty() || to.is_empty() {
        return None;
    }

    let mut link = Link {
        from,
        to,
        from_label,
        to_label,
        label: label.filter(|l| !l.is_empty()),
        start,
        end,
        stroke: if bold {
            Stroke::Thick
        } else if dots {
            Stroke::Dotted
        } else {
            Stroke::Normal
        },
        length: dashes.saturating_sub(1).min(10),
        constraint: true,
        styles: Vec::new(),
        style,
        url: far.url,
        rest: far.rest,
        unknown,
        arrow: &s[left..right],
        turned: false,
    };
    for option in options.into_iter().flat_map(|o| o.split([',', ';'])) {
        let o = option.trim();
        match o.to_ascii_lowercase().as_str() {
            "" | "plain" => {}
            "dashed" | "dotted" => link.stroke = Stroke::Dotted,
            "bold" => link.stroke = Stroke::Thick,
            "hidden" => link.stroke = Stroke::Invisible,
            "norank" => link.constraint = false,
            t if t.starts_with("thickness=") => {
                if t["thickness=".len()..]
                    .parse::<f32>()
                    .is_ok_and(|w| w >= 2.0)
                {
                    link.stroke = Stroke::Thick;
                }
            }
            _ if o.starts_with('#') => match lines::color(o) {
                Some(c) => link.styles.push(Style {
                    property: "stroke".into(),
                    value: c,
                }),
                None => link.unknown.push(format!("color `{o}`")),
            },
            _ => link.unknown.push(format!("style `{o}`")),
        }
    }
    if !style.is_empty() {
        let (styles, stroke, unknown) = inline::link(style);
        link.styles.extend(styles);
        link.stroke = stroke.unwrap_or(link.stroke);
        link.unknown.extend(unknown);
    }
    match direction.as_deref() {
        Some("up" | "u") => link.turn(),
        Some("left" | "l" | "le") => {
            link.turn();
            link.length = 0;
        }
        Some("right" | "r" | "ri") => link.length = 0,
        _ => {}
    }
    Some(link)
}

impl Link<'_> {
    /// Reports the parts of the link on `line` that are not drawn, and those that are not read.
    pub fn report(&self, line: &lines::Line, d: &mut Vec<Diagnostic>) {
        for item in &self.unknown {
            d.push(Diagnostic::warning(
                line.range_of(self.arrow),
                format!("`{}`: {item} is not drawn; ignoring it", self.arrow),
            ));
        }
        lines::leftover(line, self.rest, d);
    }

    /// Swaps the ends, keeping what is drawn.
    fn turn(&mut self) {
        std::mem::swap(&mut self.from, &mut self.to);
        std::mem::swap(&mut self.from_label, &mut self.to_label);
        std::mem::swap(&mut self.start, &mut self.end);
        self.turned = !self.turned;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Ends<'a> = (&'a str, &'a str, Option<Arrow>, Option<Arrow>, u8);

    fn ends(s: &str) -> Option<Ends<'_>> {
        link(s).map(|l| (l.from, l.to, l.start, l.end, l.length))
    }

    #[test]
    fn heads_and_lengths() {
        use Arrow::*;
        assert_eq!(ends("A <|-- B"), Some(("A", "B", Some(Triangle), None, 1)));
        assert_eq!(ends("A<|--B"), Some(("A", "B", Some(Triangle), None, 1)));
        assert_eq!(ends("Foo--Bar"), Some(("Foo", "Bar", None, None, 1)));
        assert_eq!(ends("A *--- B"), Some(("A", "B", Some(Diamond), None, 2)));
        assert_eq!(
            ends("A o-- B"),
            Some(("A", "B", Some(HollowDiamond), None, 1))
        );
        assert_eq!(
            ends("A --o B"),
            Some(("A", "B", None, Some(HollowDiamond), 1))
        );
        assert_eq!(ends("A -> B"), Some(("A", "B", None, Some(Point), 0)));
        assert_eq!(ends("A ..|> B"), Some(("A", "B", None, Some(Triangle), 1)));
        assert_eq!(
            ends("A |o--o{ B"),
            Some(("A", "B", Some(ZeroOne), Some(ZeroMany), 1))
        );
        assert_eq!(
            ends("[*] --> S1"),
            Some(("[*]", "S1", None, Some(Point), 1))
        );
        assert_eq!(
            ends("(Use) <.. :Actor:"),
            Some(("(Use)", ":Actor:", Some(Point), None, 1))
        );
        assert_eq!(
            ends("[A-1] --> [B]"),
            Some(("[A-1]", "[B]", None, Some(Point), 1))
        );
        assert_eq!(
            ends("a.b.C ..> D"),
            Some(("a.b.C", "D", None, Some(Point), 1))
        );
        assert_eq!(ends("x-->o"), Some(("x", "o", None, Some(Point), 1)));
        assert_eq!(
            ends("x.y.Z <|-- o.A"),
            Some(("x.y.Z", "o.A", Some(Triangle), None, 1))
        );
        // `up` and `left` turn the link around.
        assert_eq!(ends("A -up-> B"), Some(("B", "A", Some(Point), None, 1)));
        assert_eq!(ends("A -left-> B"), Some(("B", "A", Some(Point), None, 0)));
        assert_eq!(ends("A -r-> B"), Some(("A", "B", None, Some(Point), 0)));
        assert_eq!(ends("A : x-y"), None);
        assert_eq!(ends("A -->"), None);
        assert_eq!(ends("class A"), None);
    }

    #[test]
    fn labels_and_options() {
        let l = link("A \"1\" *-[#red,dashed]-> \"many\" B : has >").unwrap();
        assert_eq!((l.from, l.to), ("A", "B"));
        assert_eq!(l.from_label.as_deref(), Some("1"));
        assert_eq!(l.to_label.as_deref(), Some("many"));
        assert_eq!(l.label.as_deref(), Some("has >"));
        assert_eq!(l.stroke, Stroke::Dotted);
        assert_eq!(l.styles[0].value, "#ff0000");
        assert_eq!(l.arrow, "*-[#red,dashed]->");
        let l = link("\"Long name\" -[hidden,norank,wavy]- B").unwrap();
        assert_eq!(l.from, "\"Long name\"");
        assert_eq!(l.stroke, Stroke::Invisible);
        assert!(!l.constraint);
        assert_eq!(l.unknown, ["style `wavy`"]);
        let l = link("A ::: B").map(|l| l.from);
        assert_eq!(l, None);
        assert_eq!(link("A::x --> B").map(|l| l.from), Some("A::x"));
    }

    #[test]
    fn urls_are_not_part_of_an_end() {
        let parts = |s: &'static str| {
            let l = link(s).unwrap();
            (l.to, l.style, l.url, l.label)
        };
        let url = "[[https://a.b/c#d the page]]";
        let label = || Some("x".to_owned());
        assert_eq!(
            parts("A --> B [[https://a.b/c#d the page]] : x"),
            ("B", "", url, label())
        );
        assert_eq!(
            parts("A --> B [[https://a.b/c#d the page]]"),
            ("B", "", url, None)
        );
        assert_eq!(
            parts("A --> \"1\" [B] #red [[https://a.b/c#d the page]] : x"),
            ("[B]", "#red", url, label())
        );
        assert_eq!(parts("A --> B #red : x"), ("B", "#red", "", label()));
        assert_eq!(parts("A --> [B] : x"), ("[B]", "", "", label()));
        assert_eq!(
            parts("A --> B : [[u x]]"),
            ("B", "", "", Some("[[u x]]".to_owned()))
        );
    }

    #[test]
    fn stereotypes_are_not_part_of_an_end() {
        let url = "[[https://a.b/c#d the page]]";
        for s in [
            format!("A --> B <<s>> #red {url} : x"),
            format!("A --> B #red <<s t>> {url}: x"),
            format!("A --> B<<s>>{url}#red:x"),
            format!("A --> \"1\" B {url} <<a:b>> #red : x"),
            format!("B <-up- A <<s>> #red {url} : x"),
        ] {
            let l = link(&s).unwrap();
            assert_eq!([l.from, l.to], ["A", "B"], "{s}");
            assert_eq!((l.style, l.url, l.rest), ("#red", url, ""), "{s}");
            assert_eq!(l.label.as_deref(), Some("x"), "{s}");
        }
        // Text between them, and parts that nothing closes.
        for (s, to, rest) in [
            ("A --> B <<s>> nope : x", "B", "nope"),
            ("A --> B #red nope : x", "B", "nope"),
            ("A --> B [[u]] <<s : x", "B", "<<s"),
            ("A --> [B] #red [[u : x", "[B]", "[[u : x"),
            ("A --> List<Set<T>> : x", "List<Set<T>>", ""),
            ("A --> \"a <<b>> #c\" : x", "\"a <<b>> #c\"", ""),
        ] {
            let l = link(s).unwrap();
            assert_eq!((l.to, l.rest), (to, rest), "{s}");
        }
    }

    #[test]
    fn text_after_an_end_is_an_error() {
        let messages = |body: &str| -> Vec<String> {
            let src = format!("@startuml\n{body}\n@enduml\n");
            let (_, d) = super::super::parse(&src).lower();
            d.into_iter().map(|d| d.message).collect()
        };
        for (first, link) in [
            ("class A", "A --> B"),
            ("state A", "A --> B"),
            ("node A", "A --> B"),
            ("node A", "[A b] --> (B)"),
        ] {
            let none: [&str; 0] = [];
            assert_eq!(messages(&format!("{first}\n{link} <<s>> : x")), none);
            assert_eq!(
                messages(&format!("{first}\n{link} <<s>> nope : x")),
                ["unexpected `nope`"]
            );
        }
        // The names of components are one word, or have brackets.
        assert_eq!(messages("node A\nA --> B nope : x"), ["unexpected `nope`"]);
        assert_eq!(messages("node A\nA nope --> B"), ["unexpected `nope`"]);
    }

    #[test]
    fn interface_sockets_are_read_not_drawn() {
        type Parts<'a> = (&'a str, &'a str, Option<Arrow>, Option<Arrow>, Vec<String>);
        fn parts(s: &str) -> Parts<'_> {
            let l = link(s).unwrap();
            (l.from, l.to, l.start, l.end, l.unknown)
        }
        let none = None::<Arrow>;
        assert_eq!(
            parts("[A] -( [D]"),
            ("[A]", "[D]", none, none, vec!["head `(`".to_owned()])
        );
        assert_eq!(
            parts("[B] --(0 [C]"),
            ("[B]", "[C]", none, none, vec!["head `(0`".to_owned()])
        );
        assert_eq!(
            parts("I )- [B]"),
            ("I", "[B]", none, none, vec!["head `)`".to_owned()])
        );
        assert_eq!(parts("[A] 0)-- [B]").4, ["head `0)`"]);
        let ball = Some(Arrow::HollowCircle);
        assert_eq!(parts("I ()-- [B]"), ("I", "[B]", ball, none, vec![]));
        assert_eq!(parts("[B] --0 I"), ("[B]", "I", none, ball, vec![]));
        assert_eq!(parts("[A] -(0- [B]").4, ["head `(0`"]);
        assert_eq!(parts("[A] -(0)-> [B]").3, Some(Arrow::Point));
        // Names and use cases next to a shaft are not sockets.
        assert_eq!(parts("(Use)-- B").0, "(Use)");
        assert_eq!(parts("A -- (Use)").1, "(Use)");
        assert_eq!(parts("A -- 0").1, "0");
        assert_eq!(parts("Node0 -- B").0, "Node0");
    }

    #[test]
    fn square_and_containment_ends() {
        let ends = |s: &str| {
            let l = link(s).unwrap();
            assert!(l.unknown.is_empty(), "{s}: {:?}", l.unknown);
            (l.start, l.end)
        };
        assert_eq!(ends("A #-- B"), (Some(Arrow::HollowSquare), None));
        assert_eq!(ends("A --# B"), (None, Some(Arrow::HollowSquare)));
        assert_eq!(ends("A +-- B"), (Some(Arrow::CirclePlus), None));
        assert_eq!(ends("A --+ B"), (None, Some(Arrow::CirclePlus)));
    }

    #[test]
    fn bold_and_dotted_shafts() {
        let l = link("A ==> B").unwrap();
        assert_eq!(
            (l.from, l.to, l.stroke, l.length),
            ("A", "B", Stroke::Thick, 1)
        );
        let l = link("A ~~> B").unwrap();
        assert_eq!((l.from, l.to, l.stroke), ("A", "B", Stroke::Dotted));
        let l = link("A =up=> B").unwrap();
        assert_eq!((l.from, l.to, l.stroke), ("B", "A", Stroke::Thick));
        let l = link("A =[#red]=> B").unwrap();
        assert_eq!(l.stroke, Stroke::Thick);
        assert_eq!(link("A <|== B").map(|l| l.stroke), Some(Stroke::Thick));
        // A single `=` is not a shaft.
        assert_eq!(link("a = 1").map(|l| l.from), None);
        assert_eq!(link("== title ==").map(|l| l.from), None);
    }
}
