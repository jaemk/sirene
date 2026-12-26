//! The statement lines of the line-read PlantUML kinds (PUML-2), and the statements every kind
//! shares: titles, settings, preprocessor directives, and the `left to right direction` switch.

use rowan::{TextRange, TextSize};

use crate::diagnostic::Diagnostic;
use crate::flowchart::{Direction, Flowchart, Label, NoteSide, Style};
use crate::syntax::{SyntaxKind, SyntaxNode};

/// One statement line, trimmed, with its range in the source.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub text: String,
    pub range: TextRange,
}

impl Line {
    /// The range of `part` when it points into this line, or the full line otherwise.
    pub fn range_of(&self, part: &str) -> TextRange {
        subslice_offset(&self.text, part).map_or(self.range, |at| {
            let start = self.range.start() + TextSize::new(at as u32);
            TextRange::at(start, TextSize::new(part.len() as u32))
        })
    }

    /// The first word, lowercased.
    pub fn word(&self) -> String {
        word(&self.text).to_ascii_lowercase()
    }

    /// The text after the first word, trimmed.
    pub fn after_word(&self) -> &str {
        self.text[word(&self.text).len()..].trim()
    }

    /// The text lowercased with each run of whitespace as one space, to match closers such as
    /// `end note`.
    pub fn squeezed(&self) -> String {
        squeeze(&self.text)
    }
}

pub(crate) fn subslice_offset(text: &str, part: &str) -> Option<usize> {
    (part.as_ptr() as usize)
        .checked_sub(text.as_ptr() as usize)
        .filter(|&at| at <= text.len() && part.len() <= text.len() - at)
}

/// The word at the start of `s`: letters, digits, and `_`.
pub(crate) fn word(s: &str) -> &str {
    &s[..s
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(s.len())]
}

/// `s` lowercased with each run of whitespace as one space.
pub(crate) fn squeeze(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Whether `s` starts with the keyword `kw`, in any case, followed by a non-word character.
pub(crate) fn keyword<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let w = word(s);
    w.eq_ignore_ascii_case(kw)
        .then(|| s[w.len()..].trim_start())
}

/// The name and the `[[url]]` in `url of NAME is [[url]]` (or with `for`, or without `is`), which
/// gives an element a link (PUML-7).
pub(crate) fn url_of(line: &str) -> Option<(&str, &str)> {
    let rest = (["url", "urlof", "urlfor"].iter()).find_map(|kw| keyword(line, kw))?;
    let rest = (["of", "for"].iter())
        .find_map(|kw| keyword(rest, kw))
        .unwrap_or(rest);
    let (name, url) = rest.split_at(rest.find("[[")?);
    let url = url.trim_end();
    let name = match name.trim_end().rsplit_once(char::is_whitespace) {
        Some((name, is)) if is.eq_ignore_ascii_case("is") => name.trim_end(),
        _ => name.trim_end(),
    };
    let quoted = (name.strip_prefix('"').and_then(|n| n.strip_suffix('"')))
        .is_some_and(|n| !n.is_empty() && !n.contains('"'));
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
    let named = quoted || (!name.is_empty() && name.chars().all(plain));
    (named && url.ends_with("]]")).then_some((name, url))
}

/// `s` split around its first standalone word `kw` (in any case, outside quotes, not at the
/// start): the text before it and the text after it, trimmed.
pub(crate) fn keyword_split<'a>(s: &'a str, kw: &str) -> Option<(&'a str, &'a str)> {
    let lower = s.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut quoted = false;
    for (at, c) in lower.char_indices() {
        if c == '"' {
            quoted = !quoted;
        }
        let end = at + kw.len();
        if !quoted
            && at > 0
            && b[at - 1].is_ascii_whitespace()
            && lower[at..].starts_with(kw)
            && (end == b.len() || b[end].is_ascii_whitespace())
        {
            return Some((s[..at].trim(), s[end..].trim()));
        }
    }
    None
}

/// `s` split at a caption's `:` (one not followed by a letter, digit, or `_`, so `:name`
/// anchors and `1:15` times stay): the text before it, and the caption.
pub(crate) fn caption(s: &str) -> (&str, Option<String>) {
    let b = s.as_bytes();
    // A `:` written in a formula is not a caption's.
    let formulas = super::creole::latex_tags(s);
    for (i, c) in s.char_indices() {
        if c == ':'
            && !formulas.iter().any(|r| r.contains(&i))
            && !b
                .get(i + 1)
                .is_some_and(|n| n.is_ascii_alphanumeric() || *n == b'_')
        {
            return (s[..i].trim(), Some(text(s[i + 1..].trim())));
        }
    }
    (s.trim(), None)
}

/// The statement lines of a line-read document.
pub(crate) fn read(root: &SyntaxNode) -> Vec<Line> {
    root.descendants()
        .filter(|n| n.kind() == SyntaxKind::TEXT_STMT)
        .map(|n| Line {
            text: n.text().to_string(),
            range: n.text_range(),
        })
        .collect()
}

/// The document's statement lines that `keep` accepts, at their source offsets, with everything
/// else (the `@start` and `@end` lines, comments, the lines not kept) blanked, so offsets and
/// columns stay the source's. For the kinds read by another language's reader.
pub(crate) fn body(root: &SyntaxNode, mut keep: impl FnMut(&Line) -> bool) -> String {
    let src = root.text().to_string();
    let mut body = String::with_capacity(src.len());
    let mut at = 0;
    for line in read(root) {
        if keep(&line) {
            let start = usize::from(line.range.start());
            body.extend(
                src[at..start]
                    .bytes()
                    .map(|b| if b == b'\n' { '\n' } else { ' ' }),
            );
            body.push_str(&line.text);
            at = start + line.text.len();
        }
    }
    body.extend(
        src[at..]
            .bytes()
            .map(|b| if b == b'\n' { '\n' } else { ' ' }),
    );
    body
}

/// A PlantUML color (`#red`, `#LightBlue`, `#ff8800`, `red`) as `#rrggbb`; a gradient such as
/// `#red/blue` or `#red|blue` gives its first color.
pub(crate) fn color(s: &str) -> Option<String> {
    let s = s.strip_prefix('#').unwrap_or(s);
    let s = s.split(['/', '|', '\\', '-']).next().unwrap_or(s);
    if matches!(s.len(), 3 | 6 | 8) && s.chars().all(|c| c.is_ascii_hexdigit()) {
        return crate::dot::lower::color(&format!("#{s}")).map(crate::dot::lower::hex);
    }
    // The CSS names win over X11's: `green` is dark.
    crate::scene::parse_color(s)
        .or_else(|| crate::dot::lower::color(s))
        .map(crate::dot::lower::hex)
}

/// [`color`] as a scene's color.
pub(crate) fn color_of(s: &str) -> Option<crate::scene::Color> {
    crate::scene::parse_color(&color(s)?)
}

/// `\n` in PlantUML text breaks the line, except inside a `<latex>` or `<math>` formula; other escapes are
/// kept as written.
pub(crate) fn text(s: &str) -> String {
    super::creole::newlines(s)
}

/// A `"quoted"` string's contents, or `s` itself.
pub(crate) fn unquote(s: &str) -> &str {
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}

/// The text of a `(...)` group at the start of `s`, and the rest after it, for `if (x)`,
/// `then (yes)`, and the like. Parentheses nest.
pub(crate) fn parens(s: &str) -> Option<(&str, &str)> {
    let body = s.strip_prefix('(')?;
    let mut depth = 1;
    for (i, c) in body.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&body[..i], body[i + 1..].trim_start()));
                }
            }
            _ => {}
        }
    }
    None
}

/// Where an unquoted name ends: at whitespace, a body, a color, a stereotype or generics, a
/// link, or a single `:` (`a::B` is one name).
pub(crate) fn name_end(s: &str) -> usize {
    let b = s.as_bytes();
    s.char_indices()
        .find(|&(i, c)| {
            c.is_whitespace()
                || matches!(c, '{' | '#' | '<' | '[')
                || (c == ':' && b.get(i + 1) != Some(&b':') && (i == 0 || b[i - 1] != b':'))
        })
        .map_or(s.len(), |(i, _)| i)
}

/// A name with an optional display string: `A`, `"Long name"`, `"Long name" as A`,
/// `A as "Long name"`, `Box<T>`. Returns the id, the label, and the rest of the line.
pub(crate) fn name(s: &str) -> Option<(String, String, &str)> {
    let s = s.trim_start();
    let (first, rest) = if let Some(body) = s.strip_prefix('"') {
        let close = body.find('"')?;
        (&s[..close + 2], body[close + 1..].trim_start())
    } else {
        let mut end = name_end(s);
        // Generics: `Box<T>` but not a stereotype `<<s>>`.
        if s[end..].starts_with('<') && !s[end..].starts_with("<<") {
            let mut depth = 0;
            for (i, c) in s[end..].char_indices() {
                match c {
                    '<' => depth += 1,
                    '>' => {
                        depth -= 1;
                        if depth == 0 {
                            end += i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        (&s[..end], s[end..].trim_start())
    };
    if first.is_empty() {
        return None;
    }
    let display = unquote(first);
    if let Some(after) = keyword(rest, "as") {
        let (alias, rest) = match after.strip_prefix('"') {
            Some(body) => {
                let close = body.find('"')?;
                (&after[..close + 2], body[close + 1..].trim_start())
            }
            None => {
                let end = name_end(after);
                (&after[..end], after[end..].trim_start())
            }
        };
        if unquote(alias).is_empty() {
            return None;
        }
        // `"Display" as Id` or `Id as "Display"`.
        let (id, label) = if first.starts_with('"') || !alias.starts_with('"') {
            (unquote(alias), display)
        } else {
            (display, unquote(alias))
        };
        return Some((id.to_owned(), text(label), rest));
    }
    Some((id_of(display), text(display), rest))
}

/// The id a name refers to: the text without quotes or generics.
pub(crate) fn id_of(s: &str) -> String {
    let s = unquote(s.trim());
    match s.find('<') {
        Some(at) if at > 0 => s[..at].to_owned(),
        _ => s.to_owned(),
    }
}

/// A stereotype's name, without a `(S,#color)` spot.
pub(crate) fn stereotype(s: &str) -> String {
    let s = s.trim();
    let s = match s.strip_prefix('(') {
        Some(r) => r.find(')').map_or(s, |i| r[i + 1..].trim()),
        None => s,
    };
    s.to_owned()
}

/// Reads a statement's lines one at a time.
#[derive(Clone)]
pub(crate) struct Cursor {
    lines: Vec<Line>,
    at: usize,
}

impl Cursor {
    /// The ranges of the lines read since `from` (a [`Cursor::position`]).
    pub fn ranges_since(&self, from: usize) -> Vec<TextRange> {
        self.lines
            .get(from..self.at.min(self.lines.len()))
            .unwrap_or_default()
            .iter()
            .map(|l| l.range)
            .collect()
    }

    /// How many lines have been read.
    pub fn position(&self) -> usize {
        self.at
    }

    pub fn new(lines: Vec<Line>) -> Self {
        Self { lines, at: 0 }
    }

    pub fn next(&mut self) -> Option<Line> {
        let line = self.lines.get(self.at).cloned();
        self.at += 1;
        line
    }

    /// The line `n` lines after the next one.
    pub fn peek(&self, n: usize) -> Option<&Line> {
        self.lines.get(self.at + n)
    }

    /// Reads past the lines of a JSON value that starts in `first`, up to the one that closes its
    /// last bracket; `false` when the input ends before it.
    pub fn skip_json(&mut self, first: &str) -> bool {
        let mut depth = 0i64;
        let mut line = first.to_owned();
        loop {
            let mut quoted = false;
            let mut chars = line.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' if quoted => {
                        chars.next();
                    }
                    '"' => quoted = !quoted,
                    '{' | '[' if !quoted => depth += 1,
                    '}' | ']' if !quoted => depth -= 1,
                    _ => {}
                }
            }
            if depth <= 0 {
                return true;
            }
            match self.next() {
                Some(next) => line = next.text,
                None => return false,
            }
        }
    }

    /// The lines up to one whose squeezed text is one of `closers`, and that closer; `None` for
    /// the closer when the input ends first.
    pub fn until(&mut self, closers: &[&str]) -> (Vec<Line>, Option<Line>) {
        let mut body = Vec::new();
        while let Some(line) = self.next() {
            if closers.contains(&line.squeezed().as_str()) {
                return (body, Some(line));
            }
            body.push(line);
        }
        (body, None)
    }
}

/// Reads past a `json Name { ... }` object that starts on `line`, with a warning: they are not
/// drawn. `false` when `line` is something else.
pub(crate) fn json_object(line: &Line, cursor: &mut Cursor, d: &mut Vec<Diagnostic>) -> bool {
    let Some(rest) = keyword(&line.text, "json") else {
        return false;
    };
    let Some(at) = rest.find(['{', '[']) else {
        return false;
    };
    if super::link::link(&rest[..at]).is_some() {
        return false;
    }
    if !cursor.skip_json(&rest[at..]) {
        d.push(Diagnostic::new(
            line.range,
            "unclosed `json` body: expected `}`",
        ));
    }
    d.push(Diagnostic::warning(
        line.range,
        "`json` objects are not drawn yet; ignoring it",
    ));
    true
}

/// A `note` statement, which the line-read kinds read alike (PCLS-8, PSTA-6, PDSC-6).
#[derive(Debug, PartialEq)]
pub(crate) enum NoteStmt {
    /// `note "text" as N`, or `note as N` ... `end note`: a note of its own, `N` its id.
    Free {
        id: Option<String>,
        text: String,
        styles: Vec<Style>,
        range: TextRange,
    },
    /// `note on link : text`: more label for the last link.
    OnLink { text: String },
    /// `note left of A : text`, or a block to `end note`; with no `of`, the target is the
    /// element declared last. `target` is as written, for the kind to resolve.
    Attached {
        side: NoteSide,
        target: Option<String>,
        text: String,
        styles: Vec<Style>,
        range: TextRange,
    },
}

/// The inline style at the start of `s` (PSKIN-4), and what follows it.
pub(crate) fn leading_color<'a>(
    line: &Line,
    s: &'a str,
    d: &mut Vec<Diagnostic>,
) -> (Vec<Style>, &'a str) {
    if !s.starts_with('#') {
        return (Vec::new(), s);
    }
    let (spec, rest) = super::inline::split(s);
    let styles = super::inline::element(spec, line.range_of(spec), d);
    (styles, rest.trim_start())
}

/// `color` as a fill; `None`, with a warning at `at`, for one that is not known.
pub(crate) fn fill(value: &str, at: TextRange, d: &mut Vec<Diagnostic>) -> Option<Style> {
    let Some(c) = color(value) else {
        d.push(Diagnostic::warning(
            at,
            format!("unknown color `{value}`; drawing the default"),
        ));
        return None;
    };
    Some(Style {
        property: "fill".into(),
        value: c,
    })
}

/// The end of a note's target at the start of `s`: a bracketed `(x)`, `[x]`, `:x:`, a quoted
/// name, or a name.
fn note_target(s: &str) -> Option<(&str, &str)> {
    let close = match s.as_bytes().first()? {
        b'(' => ')',
        b'[' => ']',
        b':' => ':',
        _ => {
            let (_, _, rest) = name(s)?;
            let end = s.len() - rest.len();
            return Some((s[..end].trim_end(), rest));
        }
    };
    let end = s[1..].find(close)? + 2;
    Some((&s[..end], s[end..].trim_start()))
}

/// Reads a `note` statement and its block, if it has one; `None` after an error.
pub(crate) fn note(line: &Line, cursor: &mut Cursor, d: &mut Vec<Diagnostic>) -> Option<NoteStmt> {
    let r = line.after_word();
    let side_word = word(r).to_ascii_lowercase();
    let side = match side_word.as_str() {
        "left" | "top" => Some(NoteSide::Before),
        "right" | "bottom" => Some(NoteSide::After),
        _ => None,
    };
    let r = if side.is_some() {
        r[side_word.len()..].trim_start()
    } else {
        r
    };
    let link_rest = keyword(r, "on").and_then(|x| keyword(x, "link"));
    let on_link = link_rest.is_some();
    let (target, r) = match keyword(r, "of").and_then(note_target) {
        Some((t, rest)) if side.is_some() => (Some(t.to_owned()), rest),
        _ => (None, r),
    };
    let r = link_rest.unwrap_or(r);
    let (mut styles, r) = leading_color(line, r, d);
    let block = |cursor: &mut Cursor, d: &mut Vec<Diagnostic>| {
        let (body, end) = cursor.until(&["end note", "endnote"]);
        let Some(end) = end else {
            d.push(Diagnostic::new(
                line.range,
                "unclosed `note`: expected `end note`",
            ));
            return None;
        };
        let body: Vec<&str> = body.iter().map(|l| l.text.as_str()).collect();
        Some((text(&body.join("\n")), line.range.cover(end.range)))
    };
    if side.is_none() && !on_link {
        let (inline, alias) = if let Some(body) = r.strip_prefix('"') {
            let close = body.find('"').unwrap_or(body.len());
            let alias = keyword(body.get(close + 1..).unwrap_or("").trim_start(), "as");
            (Some(text(&body[..close])), alias)
        } else {
            (None, keyword(r, "as"))
        };
        // `as N #color`
        let alias = alias.map(|a| match a.find('#') {
            Some(i) => {
                styles.extend(leading_color(line, &a[i..], d).0);
                &a[..i]
            }
            None => a,
        });
        let (text, range) = match inline {
            Some(t) => (t, line.range),
            None => block(cursor, d)?,
        };
        let id = alias
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_owned);
        return Some(NoteStmt::Free {
            id,
            text,
            styles,
            range,
        });
    }
    let (text, range) = match r.strip_prefix(':') {
        Some(t) => (text(t.trim()), line.range),
        None => block(cursor, d)?,
    };
    if on_link {
        return Some(NoteStmt::OnLink { text });
    }
    Some(NoteStmt::Attached {
        side: side.unwrap_or(NoteSide::After),
        target,
        text,
        styles,
        range,
    })
}

pub(crate) const LINK_NOTE: &str = "a note on a link needs a link before it; ignoring it";

/// The message for a statement that cannot be read: `expected`, unless it stops at an arrow.
pub(crate) fn unread(text: &str, expected: &str) -> String {
    match text.trim_end().rsplit_once(char::is_whitespace) {
        Some((_, last)) if is_arrow(last) => format!("expected a name after `{last}`"),
        _ => expected.to_owned(),
    }
}

/// Whether `s` is a link's arrow, such as `-->`, `..`, or `<|--`.
pub(crate) fn is_arrow(s: &str) -> bool {
    s.len() > 1 && s.contains(['-', '.']) && s.chars().all(|c| "-.<>|*o#+^()".contains(c))
}

/// Adds a `note on link` to the last edge's label; `false` with no edge.
pub(crate) fn link_note(chart: &mut Flowchart, text: String) -> bool {
    let Some(edge) = chart.edges.last_mut() else {
        return false;
    };
    edge.label = Some(Label::plain(match edge.label.take() {
        Some(l) => format!("{}\n{text}", l.text),
        None => text,
    }));
    true
}

/// What a statement every kind shares did.
pub(crate) enum Common {
    /// Not a shared statement.
    No,
    /// Read, with nothing for the model.
    Done,
    Title(String),
    Direction(Direction),
}

/// Whether `!name` is no statement of the diagram: PlantUML's own engine settings, a message to
/// its log, the parts of a file that others can include, and a theme, which `skin` reads.
pub(crate) fn silent(name: &str) -> bool {
    [
        "pragma", "option", "log", "startsub", "endsub", "theme", "assume",
    ]
    .iter()
    .any(|n| name.eq_ignore_ascii_case(n))
}

/// Whether the setting `line` asks for what is drawn without it, or for another look or size of the
/// same: a sequence diagram's footer boxes hidden in another kind, dots in names that open no
/// packages, elements of several kinds, `skin rose`, `scale 1.5`.
fn no_effect(line: &Line) -> bool {
    ["scale", "skin"].contains(&line.word().as_str())
        || matches!(
            line.squeezed().as_str(),
            "hide footbox"
                | "set separator none"
                | "set namespaceseparator none"
                | "allowmixing"
                | "allow_mixing"
        )
}

/// Whether `line` is a setting [`common`] reads in a body of text or of another language, where
/// a line may start with any of its words: a `!` directive, `<style>`, `skinparam` with a name,
/// or `scale` with a size (`1.5`, `2/3`, `max 800*600`, `200 width`).
pub(crate) fn is_setting(line: &Line) -> bool {
    let t = line.text.as_str();
    if let Some(directive) = t.strip_prefix('!') {
        let name = word(directive).to_ascii_lowercase();
        return silent(&name) || is_include(&name);
    }
    if is_style(t) {
        return true;
    }
    let rest = &t[word(t).len()..];
    if !rest.starts_with(char::is_whitespace) || rest.trim().is_empty() {
        return false;
    }
    match line.word().as_str() {
        "skinparam" => true,
        "scale" => {
            let size = rest.to_ascii_lowercase();
            let size = size.trim();
            let size = size.strip_prefix("max").unwrap_or(size);
            let number = |s: &str| {
                let s = s.trim();
                s.starts_with(|c: char| c.is_ascii_digit() || c == '.') && s.parse::<f32>().is_ok()
            };
            match size.split_once(['/', '*', 'x']) {
                Some((a, b)) => number(a) && number(b),
                None => number(size.trim_end_matches("width").trim_end_matches("height")),
            }
        }
        _ => false,
    }
}

/// Whether `!name` reads another file.
fn is_include(name: &str) -> bool {
    [
        "include",
        "includeurl",
        "includesub",
        "import",
        "include_many",
        "include_once",
    ]
    .contains(&name)
}

/// Why the include directive `name` that the preprocessor left in the text was not read (PPRE-6).
pub(crate) fn not_included(name: &str) -> String {
    match name {
        "import" => "`!import` reads other files and is not supported".to_owned(),
        _ => format!("`!{name}` reads a file, and this diagram is in no directory to read it from"),
    }
}

/// Whether `line` starts a `<style>` block.
fn is_style(line: &str) -> bool {
    line.get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("<style>"))
}

/// Reads a statement every kind accepts (PSEQ-6, PUML-4): `title`, the settings that are not
/// drawn (`header`, `footer`, `caption`, `legend`, `skinparam`, `scale`, ...), preprocessor
/// directives, and `left to right direction` / `top to bottom direction`.
pub(crate) fn common(line: &Line, cursor: &mut Cursor, d: &mut Vec<Diagnostic>) -> Common {
    let t = line.text.as_str();
    let w = line.word();
    if let Some(directive) = t.strip_prefix('!') {
        let name = word(directive).to_ascii_lowercase();
        let r = line.range_of(t);
        if is_include(&name) {
            d.push(Diagnostic::new(r, not_included(&name)));
        } else if !silent(&name) {
            // `!$a = 1` is named by its whole first token, not an empty directive.
            let shown = t.split_whitespace().next().unwrap_or(t);
            d.push(Diagnostic::warning(
                r,
                format!("`{shown}` is not supported; ignoring the line"),
            ));
        }
        return Common::Done;
    }
    match line.squeezed().as_str() {
        "left to right direction" => return Common::Direction(Direction::LeftRight),
        "top to bottom direction" => return Common::Direction(Direction::TopBottom),
        _ => {}
    }
    // `Set <|-- HashSet` and `Style --> Page` link elements named like a setting;
    // `Set : +add()` is a member line. `-up->` swaps the ends, so the word may be either.
    let is_link = super::link::link(t).is_some_and(|l| [l.from, l.to].contains(&word(t)));
    // `title`, `header`, `footer` and `caption` accept `word: text`.
    let is_member = !matches!(w.as_str(), "title" | "header" | "footer" | "caption")
        && t[word(t).len()..].trim_start().starts_with(':');
    let setting = matches!(
        w.as_str(),
        "title"
            | "header"
            | "footer"
            | "legend"
            | "caption"
            | "skinparam"
            | "scale"
            | "mainframe"
            | "skin"
            | "allowmixing"
            | "allow_mixing"
            | "set"
            | "hide"
            | "show"
            | "remove"
            | "restore"
            | "newpage"
            | "page"
            | "pragma"
            | "style"
    );
    if setting && (is_link || is_member) {
        return Common::No;
    }
    // `header`, `footer`, `caption`, and `legend` are drawn around the diagram (PCOM-1).
    if matches!(
        w.as_str(),
        "header" | "footer" | "caption" | "legend" | "left" | "right" | "center"
    ) && !is_link
        && let Some(item) = super::decor::statement(line, cursor, d)
    {
        super::decor::record(item);
        return Common::Done;
    }
    match w.as_str() {
        "title" => {
            let rest = line.after_word();
            if rest.is_empty() {
                let (body, end) = cursor.until(&["end title", "endtitle"]);
                if end.is_none() {
                    d.push(Diagnostic::new(
                        line.range,
                        "unclosed `title`: expected `end title`",
                    ));
                }
                let lines: Vec<&str> = body.iter().map(|l| l.text.as_str()).collect();
                return Common::Title(text(&lines.join("\n")));
            }
            Common::Title(text(rest.strip_prefix(':').unwrap_or(rest).trim()))
        }
        "header" | "footer" | "legend" | "caption" | "skinparam" | "scale" | "mainframe"
        | "skin" | "allowmixing" | "allow_mixing" | "set" | "hide" | "show" | "remove"
        | "restore" | "newpage" | "page" | "pragma" | "style" => {
            let block_closer = match w.as_str() {
                "legend" => Some(["end legend", "endlegend"]),
                "header" => Some(["end header", "endheader"]),
                "footer" => Some(["end footer", "endfooter"]),
                _ => None,
            };
            if let Some(closers) = block_closer
                && line.after_word().split_whitespace().all(|s| {
                    ["left", "right", "center", "top", "bottom"]
                        .contains(&s.to_ascii_lowercase().as_str())
                })
            {
                let (_, end) = cursor.until(&closers);
                if end.is_none() {
                    d.push(Diagnostic::new(
                        line.range,
                        format!("unclosed `{w}`: expected `{}`", closers[0]),
                    ));
                }
            } else if line.text.trim_end().ends_with('{') {
                // A `skinparam x {` or `<style>` block runs to its `}`.
                let mut depth = 1;
                while depth > 0 {
                    let Some(next) = cursor.next() else {
                        d.push(Diagnostic::new(
                            line.range,
                            format!("unclosed `{w}` block: expected `}}`"),
                        ));
                        break;
                    };
                    depth += next.text.matches('{').count();
                    depth -= next.text.matches('}').count().min(depth);
                }
            }
            // `skinparam` settings are reported one by one (PSKIN-1).
            if w != "skinparam" && !no_effect(line) {
                d.push(Diagnostic::warning(
                    line.range_of(word(t)),
                    format!("`{w}` is not drawn yet; ignoring it"),
                ));
            }
            Common::Done
        }
        _ if is_style(t) => {
            if !t.to_ascii_lowercase().contains("</style>") {
                let mut closed = false;
                while let Some(l) = cursor.next() {
                    if l.squeezed().to_ascii_lowercase().contains("</style>") {
                        closed = true;
                        break;
                    }
                }
                if !closed {
                    d.push(Diagnostic::new(
                        line.range,
                        "unclosed `<style>`: expected `</style>`",
                    ));
                }
            }
            Common::Done
        }
        _ => Common::No,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_in_a_body_of_text() {
        let is = |text: &str| {
            is_setting(&Line {
                text: text.to_owned(),
                range: TextRange::default(),
            })
        };
        for s in [
            "!theme plain",
            "!assume transparent dark",
            "!pragma layout smetana",
            "!option useDescriptiveNames true",
            "!include x.puml",
            "<style>",
            "<STYLE> node { } </style>",
            "skinparam backgroundColor red",
            "SkinParam {",
            "scale 1.5",
            "scale 2/3",
            "scale 200*100",
            "Scale max 1024 width",
            "scale 300 height",
        ] {
            assert!(is(s), "{s}");
        }
        for s in [
            "!important",
            "!",
            "<styles>",
            "skinparam",
            "skinparam|x",
            "scale",
            "scale up",
            "scale(1)",
            "scale 10x",
            "scale model",
            "hide it",
            "title x",
        ] {
            assert!(!is(s), "{s}");
        }
    }

    #[test]
    fn urls_of_elements() {
        for (line, name) in [
            ("url of A is [[https://a.b/c]]", "A"),
            ("URL for a.B is [[https://a.b/c{tip} text]]", "a.B"),
            ("urlof \"A b\" [[https://a.b/c]]", "\"A b\""),
            ("url is [[https://a.b/c]]", "is"),
        ] {
            let url = &line[line.find("[[").unwrap()..];
            assert_eq!(url_of(line), Some((name, url)), "{line}");
        }
        for line in [
            "url of A is https://a.b/c",
            "url of [[https://a.b/c]]",
            "url --> A [[https://a.b/c]]",
            "url : see [[https://a.b/c]]",
            "url [[https://a.b/c]]",
            "urls of A is [[https://a.b/c]]",
        ] {
            assert_eq!(url_of(line), None, "{line}");
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(parens("(a (b)) then"), Some(("a (b)", "then")));
        assert_eq!(parens("(a"), None);
        assert_eq!(keyword("If (x)", "if"), Some("(x)"));
        assert_eq!(keyword("iffy", "if"), None);
        assert_eq!(unquote("\"x y\""), "x y");
        assert_eq!(text("a\\nb"), "a\nb");
        assert_eq!(keyword_split("W is Idle", "is"), Some(("W", "Idle")));
        assert_eq!(
            keyword_split("\"a is\" IS b", "is"),
            Some(("\"a is\"", "b"))
        );
        assert_eq!(keyword_split("island", "is"), None);
        assert_eq!(
            caption("A@:s+5 -> B : hi"),
            ("A@:s+5 -> B", Some("hi".into()))
        );
        assert_eq!(caption("@1:15 to @2:00"), ("@1:15 to @2:00", None));
        let line = Line {
            text: "note left".into(),
            range: TextRange::at(10.into(), 9.into()),
        };
        assert_eq!(
            line.range_of(&line.text[5..]),
            TextRange::at(15.into(), 4.into())
        );
        assert_eq!(line.after_word(), "left");
    }

    fn cursor(src: &[&str]) -> Cursor {
        Cursor::new(src.iter().map(|s| ln(s)).collect())
    }

    fn ln(s: &str) -> Line {
        Line {
            text: s.into(),
            range: TextRange::at(0.into(), (s.len() as u32).into()),
        }
    }

    fn is_no(s: &str) -> bool {
        let mut d = Vec::new();
        matches!(common(&ln(s), &mut cursor(&[]), &mut d), Common::No)
    }

    #[test]
    fn common_leaves_links_and_members_named_like_settings() {
        for s in [
            "Set <|-- HashSet",
            "Style --> Page",
            "Footer --> [Api]",
            "Title --> X",
            "Style -up-> Page",
            "Set -left-> Page",
            "Set : +add()",
            "Page: +x",
        ] {
            assert!(is_no(s), "{s}");
        }
        for s in [
            "title A -> B",
            "title : x",
            "skinparam x 1",
            "footer hi",
            "header: x",
            "Header : x",
            "caption: x",
            "footer: x",
            "hide X : y",
            "scale 2 : x",
            "legend left : x",
            "skinparam x: y",
            "show members",
            "remove @unlinked",
            "hide empty members",
        ] {
            assert!(!is_no(s), "{s}");
        }
    }

    #[test]
    fn common_style_blocks() {
        let mut d = Vec::new();
        let mut c = cursor(&["A -> B"]);
        assert!(matches!(
            common(&ln("<style>x{}</style>"), &mut c, &mut d),
            Common::Done
        ));
        assert!(c.next().is_some());
        // The settings are reported by `skin`, one by one.
        assert!(d.is_empty());
        let mut d = Vec::new();
        common(&ln("<style>"), &mut cursor(&["a"]), &mut d);
        assert!(d.iter().any(|x| x.message.contains("unclosed `<style>`")));
        let mut d = Vec::new();
        common(&ln("skinparam x {"), &mut cursor(&["a"]), &mut d);
        assert!(d.iter().any(|x| x.message.contains("unclosed")));
        // Any case, as detection reads it.
        let mut d = Vec::new();
        let mut c = cursor(&["x", "</Style>", "A -> B"]);
        assert!(matches!(
            common(&ln("<STYLE>"), &mut c, &mut d),
            Common::Done
        ));
        assert_eq!(c.next().map(|l| l.text), Some("A -> B".to_owned()));
    }

    #[test]
    fn common_preprocessor_lines() {
        let message = |s: &str| {
            let mut d = Vec::new();
            common(&ln(s), &mut cursor(&[]), &mut d);
            d[0].message.clone()
        };
        assert_eq!(
            message("!include x.puml"),
            "`!include` reads a file, and this diagram is in no directory to read it from"
        );
        assert_eq!(
            message("!define X 1"),
            "`!define` is not supported; ignoring the line"
        );
        assert_eq!(
            message("!$a = 1"),
            "`!$a` is not supported; ignoring the line"
        );
    }

    #[test]
    fn note_on_link_forms() {
        for s in [
            "note on link: x",
            "note  on   link : x",
            "note left on link : x",
        ] {
            let mut d = Vec::new();
            let mut c = cursor(&["B -> C"]);
            let n = note(&ln(s), &mut c, &mut d);
            assert_eq!(n, Some(NoteStmt::OnLink { text: "x".into() }), "{s}");
            assert!(c.next().is_some(), "{s}");
            assert!(d.is_empty());
        }
    }

    #[test]
    fn empty_alias_is_not_a_name() {
        assert!(name("X as").is_none());
        assert!(name("X as \"\"").is_none());
        assert_eq!(name("X as Y").map(|n| n.0), Some("Y".into()));
    }

    /// ERRORH-1: retaining Unicode statement spans needs no fallible UTF-8 reconstruction.
    #[test]
    fn body_preserves_unicode_and_byte_offsets() {
        let src = "@startjson\n' 日本 comment\n{\"name\":\"日本\"}\n@endjson\n";
        let root = crate::plantuml::parse(src).syntax();
        let text = body(&root, |line| line.text.starts_with('{'));
        assert_eq!(text.len(), src.len());
        let json = "{\"name\":\"日本\"}";
        let at = src.find(json).unwrap();
        assert_eq!(&text[at..at + json.len()], json);
        for (i, byte) in text.bytes().enumerate() {
            if !(at..at + json.len()).contains(&i) {
                assert_eq!(
                    byte,
                    if src.as_bytes()[i] == b'\n' {
                        b'\n'
                    } else {
                        b' '
                    }
                );
            }
        }
        assert!(
            body(&root, |_| false)
                .bytes()
                .all(|b| b == b' ' || b == b'\n')
        );
    }
}
