//! `@startwire` (PWIRE-2): components placed by a cursor, with spots, links, and text.

use std::collections::HashMap;

use rowan::{TextRange, TextSize};

use crate::Diagnostic;
use crate::syntax::SyntaxNode;
use crate::wire::{Wire, WireBox, WireLink, WireSpot, WireText};

use super::{decor, lines};

/// The cursor starts here in every component, and components sit this far from each other.
const GAP: f32 = 10.0;
const DEFAULT_SIZE: f32 = 100.0;
/// The height of one line of `print` text.
const TEXT_HEIGHT: f32 = 12.0;
/// The most a size, a coordinate, or a move may be in pixels.
const MAX_COORD: f32 = 20_000.0;
/// The most the drawing may reach from the origin in pixels, so the text form stays small.
const MAX_EXTENT: f32 = 30_000.0;
const MAX_LEVEL: usize = 32;
const MAX_COMPONENTS: usize = 5_000;
/// The most spots, links, and `print` lines.
const MAX_ITEMS: usize = 5_000;
const MAX_TEXT: usize = 1_000;

/// A component with the components it holds.
struct Block {
    name: String,
    children: Vec<Block>,
    forced: Option<(f32, f32)>,
    fill: Option<[u8; 3]>,
    /// The top left, relative to the container.
    pos: (f32, f32),
    cursor: (f32, f32),
    /// The child placed last, whose height the cursor has not passed yet.
    added: Option<usize>,
    /// Text, at positions relative to this block.
    prints: Vec<((f32, f32), String)>,
}

impl Block {
    fn new(name: &str) -> Block {
        Block {
            name: name.to_string(),
            children: Vec::new(),
            forced: None,
            fill: None,
            pos: (0.0, 0.0),
            cursor: (GAP, GAP),
            added: None,
            prints: Vec::new(),
        }
    }

    /// The size: the one given, else what the children take, else the default.
    fn size(&self) -> (f32, f32) {
        if let Some(size) = self.forced {
            return size;
        }
        if self.children.is_empty() {
            return (DEFAULT_SIZE, DEFAULT_SIZE);
        }
        self.reach()
    }

    /// How far the children reach right and down, with a margin.
    fn reach(&self) -> (f32, f32) {
        self.children.iter().fold((0.0, 0.0), |(r, b), c| {
            let (w, h) = c.size();
            (r.max(c.pos.0 + w + GAP), b.max(c.pos.1 + h + GAP))
        })
    }

    /// Moves the cursor below the child placed last.
    fn flush(&mut self) {
        if let Some(i) = self.added.take() {
            self.cursor.1 = (self.cursor.1 + self.children[i].size().1).min(MAX_COORD);
        }
    }

    /// The block `path` (names joined by `.`) names, below this one.
    fn find(&self, path: &str) -> Option<&Block> {
        let mut block = self;
        for name in path.split('.') {
            block = block.children.iter().find(|c| c.name == name)?;
        }
        Some(block)
    }

    /// The absolute top left of the block `path` names, and the block.
    fn locate(&self, path: &str) -> Option<((f32, f32), &Block)> {
        let mut block = self;
        let mut at = (0.0, 0.0);
        for name in path.split('.') {
            block = block.children.iter().find(|c| c.name == name)?;
            at = (at.0 + block.pos.0, at.1 + block.pos.1);
        }
        Some((at, block))
    }

    fn flatten(&self, at: (f32, f32), wire: &mut Wire) {
        for c in &self.children {
            let (x, y) = (at.0 + c.pos.0, at.1 + c.pos.1);
            let (w, h) = c.size();
            wire.boxes.push(WireBox {
                x,
                y,
                w,
                h,
                name: c.name.replace('_', " "),
                fill: c.fill,
            });
            c.flatten((x, y), wire);
            for ((px, py), text) in &c.prints {
                wire.texts.push(WireText {
                    x: x + px,
                    y: y + py,
                    text: text.clone(),
                });
            }
        }
    }
}

/// A coordinate of a spot or a link port: pixels, or a share of the block's size and pixels.
#[derive(Clone, Copy)]
enum Coord {
    Px(f32),
    Share(f32, f32),
}

impl Coord {
    fn at(self, size: f32) -> f32 {
        match self {
            Coord::Px(n) => n,
            Coord::Share(p, m) => p / 100.0 * size + m,
        }
    }

    /// `N`, `N%`, or `N%+M` and `N%-M`.
    fn parse(s: &str) -> Option<Coord> {
        let s = s.trim();
        let ok = |n: f32| (n.abs() <= MAX_COORD).then_some(n);
        let Some((n, rest)) = s.split_once('%') else {
            return ok(s.parse().ok()?).map(Coord::Px);
        };
        let p: f32 = ok(n.trim().parse().ok()?)?;
        if rest.is_empty() {
            return Some(Coord::Share(p, 0.0));
        }
        let m: f32 = ok(rest.strip_prefix('+').unwrap_or(rest).parse().ok()?)?;
        Some(Coord::Share(p, m))
    }
}

type Port = (Coord, Coord);

enum Pending {
    Spot {
        name: String,
        at: Port,
        color: [u8; 3],
        range: TextRange,
    },
    Link {
        from: String,
        port: Option<Port>,
        style: String,
        to: String,
        color: Option<[u8; 3]>,
        label: String,
        range: TextRange,
    },
}

fn hex(s: &str) -> Option<[u8; 3]> {
    let c = super::lines::color(s)?;
    let v = u32::from_str_radix(c.trim_start_matches('#'), 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A `[\w][.\w]*` name at the start of `s`, and the rest.
fn name(s: &str) -> Option<(&str, &str)> {
    let end = s
        .find(|c: char| !(is_word(c) || c == '.'))
        .unwrap_or(s.len());
    let n = &s[..end];
    (n.starts_with(is_word) && !n.ends_with('.')).then(|| (n, &s[end..]))
}

/// `(X, Y)` at the start of `s`, and the rest.
fn port(s: &str) -> Option<(Port, &str)> {
    let inner = s.strip_prefix('(')?;
    let (inside, rest) = inner.split_once(')')?;
    let (x, y) = inside.split_once(',')?;
    Some(((Coord::parse(x)?, Coord::parse(y)?), rest))
}

/// `#word` at the start of `s`, and the rest.
fn color_tag(s: &str) -> (Option<[u8; 3]>, &str) {
    let t = s.trim_start();
    let Some(r) = t.strip_prefix('#') else {
        return (None, s);
    };
    let end = r.find(|c: char| !is_word(c)).unwrap_or(r.len());
    (hex(&r[..end]), &r[end..])
}

fn range(from: usize, to: usize) -> TextRange {
    TextRange::new(
        TextSize::new(from as u32),
        TextSize::new(to.max(from) as u32),
    )
}

pub(super) fn lower(root: &SyntaxNode) -> (Wire, Vec<Diagnostic>) {
    let mut d = Vec::new();
    let claimed = decor::claim(root, decor::Raw::Wire, &mut d);
    let body = lines::body(root, |line| !claimed.contains(&line.range.start()));
    let mut top = Block::new("");
    let mut pending = Vec::new();
    let (mut components, mut items) = (0, 0);
    let mut at = 0;
    for line in body.split('\n') {
        let start = at;
        at += line.len() + 1;
        let text = line.trim_end();
        let t = text.trim_start();
        if t.is_empty() {
            continue;
        }
        let indent = &text[..text.len() - t.len()];
        let level = indent.replace("    ", "\t").chars().count();
        let span = range(start + indent.len(), start + text.len());
        let mut error = |m: &str| d.push(Diagnostic::new(span, m));
        if level > MAX_LEVEL {
            error(&format!(
                "components nest more than {MAX_LEVEL} levels deep"
            ));
            continue;
        }
        if components + items > MAX_COMPONENTS + MAX_ITEMS {
            error("too many statements");
            break;
        }
        let word = t
            .split(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or("");
        let after = &t[word.len()..];
        let command = matches!(word, "spot" | "goto" | "move" | "print")
            && after.starts_with(|c: char| c.is_whitespace() || c == '(');
        if let Some(stripped) = t.strip_prefix('*') {
            let Some(parsed) = component(stripped) else {
                error("expected `* NAME`, with an optional `[WxH]` and `#color`");
                continue;
            };
            let Some(container) = container(&mut top, level) else {
                error("indentation too deep: no enclosing component at this level");
                continue;
            };
            if container.children.iter().any(|c| c.name == parsed.name) {
                error(&format!("component `{}` exists already", parsed.name));
                continue;
            }
            components += 1;
            container.flush();
            container.cursor.1 = (container.cursor.1 + GAP).min(MAX_COORD);
            let mut block = Block::new(&parsed.name);
            block.pos = container.cursor;
            block.forced = parsed.size;
            block.fill = parsed.fill;
            container.cursor.1 = (container.cursor.1 + GAP).min(MAX_COORD);
            container.children.push(block);
            container.added = Some(container.children.len() - 1);
        } else if t.bytes().all(|b| b == b'-') {
            let Some(container) = container(&mut top, level) else {
                error("indentation too deep: no enclosing component at this level");
                continue;
            };
            container.cursor = ((container.reach().0 + GAP).min(MAX_COORD), GAP);
            container.added = None;
        } else if command && word == "spot" {
            let rest = after.trim_start();
            let parsed = name(rest).and_then(|(n, r)| {
                let (at, r) = match port(r) {
                    Some((p, r)) => (p, r),
                    None => ((Coord::Px(0.0), Coord::Px(0.0)), r),
                };
                let (color, r) = color_tag(r);
                r.trim().is_empty().then_some((n, at, color))
            });
            items += 1;
            match parsed {
                Some((n, at, color)) => pending.push(Pending::Spot {
                    name: n.to_string(),
                    at,
                    color: color.unwrap_or([255, 0, 0]),
                    range: span,
                }),
                None => error("expected `spot NAME(X, Y) #color`"),
            }
        } else if command && matches!(word, "goto" | "move") {
            let nums = after
                .trim()
                .strip_prefix('(')
                .and_then(|r| r.trim_end().strip_suffix(')'))
                .and_then(|r| r.split_once(','))
                .and_then(|(x, y)| {
                    Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
                });
            let Some((x, y)) = nums.filter(|&(x, y)| {
                x.abs() <= MAX_COORD
                    && y.abs() <= MAX_COORD
                    && (word == "move" || (x >= 0.0 && y >= 0.0))
            }) else {
                error(&format!("expected `{word}(X, Y)` with whole numbers"));
                continue;
            };
            let Some(container) = container(&mut top, level) else {
                error("indentation too deep: no enclosing component at this level");
                continue;
            };
            if word == "goto" {
                container.cursor = (x, y);
                container.added = None;
            } else {
                container.cursor = (
                    (container.cursor.0 + x).clamp(-MAX_COORD, MAX_COORD),
                    (container.cursor.1 + y).clamp(-MAX_COORD, MAX_COORD),
                );
            }
        } else if command {
            let inner = after
                .trim()
                .strip_prefix('(')
                .map(str::trim_start)
                .and_then(|r| r.strip_prefix('"'))
                .and_then(|r| r.trim_end().strip_suffix(')'))
                .map(str::trim_end)
                .and_then(|r| r.strip_suffix('"'));
            let Some(inner) = inner.filter(|s| s.chars().count() <= MAX_TEXT) else {
                error(&format!(
                    "expected `print(\"text\")` of at most {MAX_TEXT} characters"
                ));
                continue;
            };
            items += 1;
            let Some(container) = container(&mut top, level) else {
                error("indentation too deep: no enclosing component at this level");
                continue;
            };
            if container.added.is_some() {
                container.flush();
                container.cursor.1 = (container.cursor.1 + GAP).min(MAX_COORD);
            }
            let lines = inner.split("\\n").count() as f32;
            let pos = container.cursor;
            container.cursor.1 = (container.cursor.1 + TEXT_HEIGHT * lines).min(MAX_COORD);
            container.prints.push((pos, inner.replace("\\n", "\n")));
        } else if let Some(link) = link(t, span) {
            items += 1;
            pending.push(link);
        } else {
            error(
                "expected a wire statement: `* NAME`, `spot`, `goto`, `move`, `print`, `-`, or a link `A -> B`",
            );
        }
    }
    let (w, h) = top.size();
    let mut wire = Wire {
        width: w,
        height: h,
        ..Wire::default()
    };
    top.flatten((0.0, 0.0), &mut wire);
    for ((x, y), text) in &top.prints {
        wire.texts.push(WireText {
            x: *x,
            y: *y,
            text: text.clone(),
        });
    }
    // Links from one block leave it side by side, each after the one before.
    let mut used: HashMap<(String, bool), f32> = HashMap::new();
    for p in pending {
        match p {
            Pending::Spot {
                name,
                at,
                color,
                range,
            } => match top.locate(&name) {
                Some(((x, y), b)) => {
                    let (w, h) = b.size();
                    wire.spots.push(WireSpot {
                        x: x + at.0.at(w),
                        y: y + at.1.at(h),
                        color,
                    });
                }
                None => d.push(Diagnostic::new(range, format!("no component `{name}`"))),
            },
            Pending::Link {
                from,
                port,
                style,
                to,
                color,
                label,
                range,
            } => {
                let (Some(((x, y), a)), Some(((tx, ty), _))) = (top.locate(&from), top.locate(&to))
                else {
                    let missing = if top.find(&from).is_none() {
                        &from
                    } else {
                        &to
                    };
                    d.push(Diagnostic::new(range, format!("no component `{missing}`")));
                    continue;
                };
                let (w, h) = a.size();
                let vertical = style.contains("==") || style.contains("--");
                let from_edge = match (port, vertical) {
                    (Some((_, py)), true) => y + py.at(h),
                    (Some((px, _)), false) => x + px.at(w),
                    (None, true) => y + h,
                    (None, false) => x + w,
                };
                let to_edge = if vertical { ty } else { tx };
                if to_edge < from_edge {
                    d.push(Diagnostic::warning(
                        range,
                        format!(
                            "the link from `{from}` to `{to}` would run {}; it is not drawn",
                            if vertical { "upward" } else { "leftward" }
                        ),
                    ));
                    continue;
                }
                let bus = !style.contains('-');
                let space = if bus { 25.0 } else { 15.0 };
                let next = used.entry((from.clone(), vertical)).or_insert(0.0);
                let (sx, sy) = match port {
                    Some((px, py)) => (x + px.at(w), y + py.at(h)),
                    None if vertical => {
                        let p = (x + 5.0 + *next, y + h);
                        *next += space;
                        p
                    }
                    None => {
                        let p = (x + w, y + 5.0 + *next);
                        *next += space;
                        p
                    }
                };
                wire.links.push(WireLink {
                    vertical,
                    bus,
                    arrows: (style.contains('<'), style.contains('>')),
                    x: sx,
                    y: sy,
                    end: if vertical { ty } else { tx },
                    color,
                    label,
                });
            }
        }
    }
    // Offsets add up through nested components, so everything placed is held to the extent.
    let cap = |v: f32| v.clamp(-MAX_EXTENT, MAX_EXTENT);
    (wire.width, wire.height) = (wire.width.min(MAX_EXTENT), wire.height.min(MAX_EXTENT));
    for b in &mut wire.boxes {
        (b.x, b.y) = (cap(b.x), cap(b.y));
        b.w = b.w.min(MAX_EXTENT - b.x).max(0.0);
        b.h = b.h.min(MAX_EXTENT - b.y).max(0.0);
    }
    for t in &mut wire.texts {
        (t.x, t.y) = (cap(t.x), cap(t.y));
    }
    for s in &mut wire.spots {
        (s.x, s.y) = (cap(s.x), cap(s.y));
    }
    for l in &mut wire.links {
        (l.x, l.y, l.end) = (cap(l.x), cap(l.y), cap(l.end));
    }
    (wire, d)
}

/// The component `level` levels down the last children of `top`.
fn container(top: &mut Block, level: usize) -> Option<&mut Block> {
    let mut block = top;
    for _ in 0..level {
        block = block.children.last_mut()?;
    }
    Some(block)
}

struct Component {
    name: String,
    size: Option<(f32, f32)>,
    fill: Option<[u8; 3]>,
}

/// `NAME [WxH] #color`, after the `*`.
fn component(s: &str) -> Option<Component> {
    let s = s.trim_start();
    let end = s.find(|c: char| !is_word(c)).unwrap_or(s.len());
    let name = &s[..end];
    if name.is_empty() {
        return None;
    }
    let mut rest = &s[end..];
    let mut size = None;
    let trimmed = rest.trim_start();
    if rest.starts_with(char::is_whitespace)
        && let Some(r) = trimmed.strip_prefix('[')
    {
        let (inside, after) = r.split_once(']')?;
        let (w, h) = inside.split_once(['x', '*'])?;
        let (w, h): (f32, f32) = (w.parse().ok()?, h.parse().ok()?);
        if !(0.0..=MAX_COORD).contains(&w) || !(0.0..=MAX_COORD).contains(&h) {
            return None;
        }
        size = Some((w, h));
        rest = after;
    }
    let (fill, rest) = color_tag(rest);
    rest.trim().is_empty().then(|| Component {
        name: name.to_string(),
        size,
        fill,
    })
}

/// `A(x, y) -> B #color : label`.
fn link(t: &str, range: TextRange) -> Option<Pending> {
    let (from, r) = name(t)?;
    let (port, r) = match port(r) {
        Some((p, r)) => (Some(p), r),
        None => (None, r),
    };
    let r = r.trim_start();
    let mut end = 0;
    let bytes = r.as_bytes();
    if bytes.first() == Some(&b'<') {
        end += 1;
    }
    let dashes = bytes[end..]
        .iter()
        .take_while(|&&b| b == b'-' || b == b'=')
        .count();
    if !(1..=2).contains(&dashes) {
        return None;
    }
    end += dashes;
    if bytes.get(end) == Some(&b'>') {
        end += 1;
    }
    let style = &r[..end];
    let (to, r) = name(r[end..].trim_start())?;
    let (color, r) = color_tag(r);
    let r = r.trim();
    let label = match r.strip_prefix(':') {
        Some(l) => l.trim().to_string(),
        None if r.is_empty() => String::new(),
        None => return None,
    };
    Some(Pending::Link {
        from: from.to_string(),
        port,
        style: style.to_string(),
        to: to.to_string(),
        color,
        label,
        range,
    })
}
