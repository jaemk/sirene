//! Packet diagram to scene (MPKT-3): a row of bit cells per `bitsPerRow` bits, each field a box
//! across its bits.

use super::Theme;
use super::paint::{Painter, Px};
use super::shapes::{self, BoxF};
use super::{Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle};
use crate::flowchart::{Label, Span};
use crate::packet::Packet;

const MARGIN: f32 = 16.0;
/// Width of one bit, and height of a row, as in Mermaid.
const BIT_W: f32 = 32.0;
const ROW_H: f32 = 32.0;
/// Space between rows, and the room above each for bit numbers.
const ROW_GAP: f32 = 5.0;
const NUMBERS_H: f32 = 14.0;

fn rect(b: BoxF) -> Vec<Segment> {
    let (r, bottom) = (b.right(), b.bottom());
    shapes::polygon(&[(b.x, b.y), (r, b.y), (r, bottom), (b.x, bottom)])
}

/// `label` wrapped to `max` by [`wrap_words`].
fn label_lines(px: &Px<'_, impl TextMetrics>, label: &str, max: f32) -> Vec<Vec<Span>> {
    wrap_words(px, &Label::plain(label).spans(), max)
}

/// The lines of a field's block, and whether they are in the small size of the bit numbers.
struct Block {
    lines: Vec<Vec<Span>>,
    small: bool,
}

/// `lines` broken at spaces to fit `max` as [`Px::wrap`] breaks them, then each word still
/// wider than `max` broken between characters. A formula is never broken. Each character is
/// measured once, so a long word costs linear time. Shared by the kinds that draw text in
/// fixed-width boxes.
pub(super) fn wrap_words<M: TextMetrics>(
    px: &Px<'_, M>,
    lines: &[Vec<Span>],
    max: f32,
) -> Vec<Vec<Span>> {
    let mut out = Vec::new();
    for line in px.wrap(lines, max) {
        if px.text_size(std::slice::from_ref(&line)).0 <= max {
            out.push(line);
            continue;
        }
        let size = px.theme.font_size;
        let mut cur: Vec<Span> = Vec::new();
        let mut cur_w = 0.0;
        for span in &line {
            if span.math {
                let w = px.text_size(&[vec![span.clone()]]).0;
                if !cur.is_empty() && cur_w + w > max {
                    push_part(px, std::mem::take(&mut cur), max, &mut out);
                    cur_w = 0.0;
                }
                cur.push(span.clone());
                cur_w += w;
                continue;
            }
            let style = TextStyle {
                bold: span.bold,
                italic: span.italic,
            };
            for ch in span.text.chars() {
                let advance = px
                    .metrics
                    .styled_width(ch.encode_utf8(&mut [0; 4]), size, style);
                if !cur.is_empty() && cur_w + advance > max {
                    push_part(px, std::mem::take(&mut cur), max, &mut out);
                    cur_w = 0.0;
                }
                match cur.last_mut() {
                    Some(last)
                        if !last.math && (last.bold, last.italic) == (span.bold, span.italic) =>
                    {
                        last.text.push(ch);
                    }
                    _ => cur.push(char_span(span, ch)),
                }
                cur_w += advance;
            }
        }
        if !cur.is_empty() {
            push_part(px, cur, max, &mut out);
        }
    }
    out
}

/// A span of `ch` styled as `like`.
fn char_span(like: &Span, ch: char) -> Span {
    Span {
        text: ch.to_string(),
        bold: like.bold,
        italic: like.italic,
        math: false,
        raw: like.raw,
        color: like.color,
    }
}

/// Pushes the line `part`. Shaping can make a run wider than the sum of its glyphs: then each
/// character and formula of `part` takes a line of its own.
fn push_part<M: TextMetrics>(px: &Px<'_, M>, part: Vec<Span>, max: f32, out: &mut Vec<Vec<Span>>) {
    if px.text_size(std::slice::from_ref(&part)).0 <= max {
        out.push(part);
        return;
    }
    for span in part {
        if span.math {
            out.push(vec![span]);
        } else {
            out.extend(span.text.chars().map(|ch| vec![char_span(&span, ch)]));
        }
    }
}

/// `line` broken between characters into pieces no wider than `max` at `size` in `style`; a
/// line that fits is kept whole. The plain-text form of [`wrap_words`]' word breaking.
pub(super) fn break_text(
    metrics: &impl TextMetrics,
    line: &str,
    size: f32,
    style: TextStyle,
    max: f32,
) -> Vec<String> {
    if metrics.styled_width(line, size, style) <= max {
        return vec![line.to_owned()];
    }
    let mut out = Vec::new();
    let push = |out: &mut Vec<String>, part: String| {
        if part.chars().nth(1).is_some() && metrics.styled_width(&part, size, style) > max {
            out.extend(part.chars().map(String::from));
        } else {
            out.push(part);
        }
    };
    let mut part = String::new();
    let mut width = 0.0;
    for ch in line.chars() {
        let advance = metrics.styled_width(ch.encode_utf8(&mut [0; 4]), size, style);
        if !part.is_empty() && width + advance > max {
            push(&mut out, std::mem::take(&mut part));
            width = 0.0;
        }
        part.push(ch);
        width += advance;
    }
    if !part.is_empty() {
        push(&mut out, part);
    }
    out
}

/// Draws `packet` (MPKT-3).
pub fn packet(packet: &Packet, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let px = Px::new(metrics, theme);
    let (fs, lh) = (theme.font_size, theme.line_height);
    let small = (fs - 4.0).max(8.0);
    let title = packet
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let title_size = fs * 1.2;
    let rows = packet.rows();
    // If a glyph is wider than a bit, enlarge the cells so even a single-character line fits.
    let mut glyphs = std::collections::HashSet::new();
    let bit_w = packet
        .fields
        .iter()
        .flat_map(|f| f.label.chars())
        .filter(|&ch| glyphs.insert(ch))
        .map(|ch| metrics.styled_width(ch.encode_utf8(&mut [0; 4]), fs, TextStyle::default()) + 4.0)
        .fold(BIT_W, f32::max);
    let row_w = packet.bits_per_row.max(1) as f32 * bit_w;
    let numbers_h = if packet.show_bits { NUMBERS_H } else { 0.0 };
    let small_theme = theme.with_font_size(small);
    let small_px = Px::new(metrics, &small_theme);
    let fits = |label: &str, size: f32, max: f32| {
        let width = |w: &str| metrics.styled_width(w, size, TextStyle::default());
        label.split_whitespace().all(|w| width(w) <= max)
    };
    let max_width = |bits: u32| bits as f32 * bit_w - 4.0;
    // A word that only fits its bits in the small size is not broken, and neither it nor another
    // field as narrow stands out: they are all small.
    let small_bits = (rows.iter().flatten())
        .map(|b| (b.end - b.start + 1, b))
        .filter(|(bits, b)| {
            let max = max_width(*bits);
            !fits(&b.label, fs, max) && fits(&b.label, small, max)
        })
        .map(|(bits, _)| bits)
        .max()
        .unwrap_or(0);
    let wrapped: Vec<Vec<Block>> = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|b| {
                    let bits = b.end - b.start + 1;
                    let max = max_width(bits);
                    let small = bits <= small_bits;
                    let px = if small { &small_px } else { &px };
                    Block {
                        lines: label_lines(px, &b.label, max),
                        small,
                    }
                })
                .collect()
        })
        .collect();
    let heights: Vec<f32> = wrapped
        .iter()
        .map(|row| {
            row.iter()
                .map(|b| {
                    let lh = if b.small { small_theme.line_height } else { lh };
                    b.lines.len() as f32 * lh + 4.0
                })
                .fold(ROW_H, f32::max)
        })
        .collect();
    let top = MARGIN + if title.is_some() { lh + 16.0 } else { 0.0 };
    let width = (row_w + 2.0 * MARGIN).max(
        title.map_or(0.0, |t| {
            metrics.styled_width(t, title_size, TextStyle::default())
        }) + 2.0 * MARGIN,
    );
    let left = (width - row_w) / 2.0;
    let height = top + heights.iter().map(|h| numbers_h + h + ROW_GAP).sum::<f32>() + MARGIN;

    let mut p = Painter::new(theme, metrics);
    let text = |p: &mut Painter, owner: Owner, s: &str, center: Pt, size: f32, color: Color| {
        p.elements.push(Element {
            owner,
            primitive: Primitive::Text {
                text: s.to_owned(),
                center,
                size,
                color,
                style: TextStyle::default(),
            },
        });
    };
    if let Some(t) = title {
        let at = Pt::new(width / 2.0, MARGIN + lh / 2.0);
        text(&mut p, Owner::Diagram, t, at, title_size, theme.text);
    }
    let stroke = Some(Stroke {
        width: 1.0,
        color: theme.node_stroke,
        dash: None,
    });
    let mut row_top = top;
    for ((row, lines), &row_height) in rows.iter().zip(&wrapped).zip(&heights) {
        let y = row_top + numbers_h;
        for (b, block) in row.iter().zip(lines) {
            // A field's blocks are owned by `Owner::Node` of its index (WYSIWY-28).
            let field = (packet.fields).partition_point(|f| f.end < b.start);
            let owner = Owner::Node(field);
            let (a, z) = (packet.column(b.start), packet.column(b.end));
            let (lo, hi) = (a.min(z), a.max(z));
            let bx = BoxF {
                x: left + lo as f32 * bit_w,
                y,
                w: (hi - lo + 1) as f32 * bit_w,
                h: row_height,
            };
            p.path(owner, rect(bx), Some(theme.node_fill), stroke);
            if block.small {
                let mut small = Painter::new(&small_theme, metrics);
                small.lines(owner, &block.lines, bx.center(), theme.text);
                p.elements.append(&mut small.elements);
            } else {
                p.lines(owner, &block.lines, bx.center(), theme.text);
            }
            if packet.show_bits {
                // The first bit's number over its cell, and the last's over its own.
                let ny = y - NUMBERS_H / 2.0;
                let over = |bit: u32| left + (packet.column(bit) as f32 + 0.5) * bit_w;
                text(
                    &mut p,
                    owner,
                    &b.start.to_string(),
                    Pt::new(over(b.start), ny),
                    small,
                    theme.text,
                );
                if b.end != b.start {
                    text(
                        &mut p,
                        owner,
                        &b.end.to_string(),
                        Pt::new(over(b.end), ny),
                        small,
                        theme.text,
                    );
                }
            }
        }
        row_top += numbers_h + row_height + ROW_GAP;
    }
    Scene {
        width,
        height,
        background: theme.background,
        elements: p.elements,
        links: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::Field;
    use crate::scene::Approx;

    #[test]
    fn long_labels_fit_and_rows_grow() {
        let packet = Packet {
            bits_per_row: 2,
            fields: vec![
                Field {
                    start: 0,
                    end: 0,
                    label: "averylongunbrokenword".into(),
                },
                Field {
                    start: 1,
                    end: 1,
                    label: "R".into(),
                },
                Field {
                    start: 2,
                    end: 2,
                    label: "N".into(),
                },
            ],
            ..Packet::default()
        };
        let scene = super::packet(&packet, &Approx, &Theme::LIGHT);
        let texts: Vec<_> = scene
            .elements
            .iter()
            .filter_map(|e| match &e.primitive {
                Primitive::Text {
                    text, center, size, ..
                } => Some((text.as_str(), *center, *size)),
                _ => None,
            })
            .collect();
        let right = texts.iter().find(|(t, _, _)| *t == "R").unwrap().1;
        let next = texts.iter().find(|(t, _, _)| *t == "N").unwrap().1;
        assert!(next.y > right.y + ROW_H);
        let words: Vec<_> = texts
            .iter()
            .filter(|(t, _, _)| "averylongunbrokenword".contains(t) && t.len() > 1)
            .collect();
        assert!(words.len() > 1);
        for (text, center, size) in words {
            let width = Approx.width(text, *size);
            assert!(center.x - width / 2.0 >= MARGIN);
            assert!(center.x + width / 2.0 <= MARGIN + BIT_W);
            assert!(center.y >= MARGIN && center.y <= scene.height - MARGIN);
        }
    }

    #[test]
    fn a_word_that_only_fits_small_is_drawn_small() {
        let field = |start, end, label: &str| Field {
            start,
            end,
            label: label.into(),
        };
        let packet = Packet {
            fields: vec![field(0, 0, "URG"), field(1, 1, "A"), field(2, 9, "Port")],
            ..Packet::default()
        };
        // A letter is 0.6 of the size: at 14 `URG` takes 25.2 of the 28 in a cell, at 17 30.6.
        let at = |size: f32| {
            let scene = super::packet(&packet, &Approx, &Theme::LIGHT.with_font_size(size));
            ["URG", "A", "Port"].map(|label| {
                (scene.elements.iter()).find_map(|e| match &e.primitive {
                    Primitive::Text { text, size, .. } if text == label => Some(*size),
                    _ => None,
                })
            })
        };
        assert_eq!(at(14.0), [Some(14.0); 3]);
        assert_eq!(at(17.0), [Some(13.0), Some(13.0), Some(17.0)]);
    }

    #[test]
    fn wide_glyph_enlarges_bit_cell() {
        struct Wide;
        impl TextMetrics for Wide {
            fn width(&self, text: &str, _: f32) -> f32 {
                text.chars().count() as f32 * 50.0
            }
        }
        let packet = Packet {
            bits_per_row: 1,
            fields: vec![Field {
                start: 0,
                end: 0,
                label: "X".into(),
            }],
            ..Packet::default()
        };
        let scene = super::packet(&packet, &Wide, &Theme::LIGHT);
        assert!(scene.width >= 50.0 + 4.0 + 2.0 * MARGIN);
    }
    #[test]
    fn nonadditive_text_metrics_do_not_overflow_a_cell() {
        struct Shaped;
        impl TextMetrics for Shaped {
            fn width(&self, text: &str, _: f32) -> f32 {
                match text.chars().count() {
                    0 => 0.0,
                    1 => 10.0,
                    n => 40.0 * (n - 1) as f32,
                }
            }
        }
        let px = Px::new(&Shaped, &Theme::LIGHT);
        let lines = label_lines(&px, "abcdefgh", 28.0);
        assert!(lines.len() > 1);
        for line in lines {
            assert!(px.text_size(&[line]).0 <= 28.0);
        }
    }
    #[test]
    fn regular_styled_width_is_used_to_size_cells() {
        struct Styled;
        impl TextMetrics for Styled {
            fn width(&self, text: &str, _: f32) -> f32 {
                text.chars().count() as f32
            }
            fn styled_width(&self, text: &str, _: f32, _: TextStyle) -> f32 {
                text.chars().count() as f32 * 50.0
            }
        }
        let packet = Packet {
            bits_per_row: 1,
            fields: vec![Field {
                start: 0,
                end: 0,
                label: "X".into(),
            }],
            ..Packet::default()
        };
        let scene = super::packet(&packet, &Styled, &Theme::LIGHT);
        assert!(scene.width >= 50.0 + 4.0 + 2.0 * MARGIN);
        let px = Px::new(&Styled, &Theme::LIGHT);
        assert_eq!(label_lines(&px, "abc", 54.0).len(), 3);
    }
}
