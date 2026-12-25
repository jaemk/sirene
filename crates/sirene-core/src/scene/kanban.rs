//! Kanban board to scene (MKAN-3): columns side by side, each with its cards stacked under its
//! title.

use super::Theme;
use super::packet::wrap_words;
use super::paint::{Painter, Px};
use super::shapes::{self, BoxF};
use super::{Color, Element, Link, Owner, Primitive, Pt, Scene, Stroke, TextMetrics, TextStyle};
use crate::flowchart::{Delim, Span, formula};
use crate::kanban::{Kanban, Priority};

const MARGIN: f32 = 16.0;
/// Width of a column, the space between columns, and the padding inside one.
const COL_W: f32 = 220.0;
const COL_GAP: f32 = 12.0;
const COL_PAD: f32 = 10.0;
/// Padding inside a card, the space between cards, and the width of its priority stripe.
const CARD_PAD: f32 = 10.0;
const CARD_GAP: f32 = 8.0;
const STRIPE: f32 = 5.0;

/// A priority's stripe color.
pub(super) fn priority_color(p: Priority) -> Color {
    Color::rgb(match p {
        Priority::VeryHigh => 0xe03131,
        Priority::High => 0xf08c00,
        Priority::Low => 0x1c7ed6,
        Priority::VeryLow => 0x74c0fc,
    })
}

/// `s` cut short with `...` to fit `max` at `size` (just `...` when nothing more fits).
fn fit(metrics: &impl TextMetrics, s: &str, size: f32, max: f32) -> String {
    if metrics.width(s, size) <= max {
        return s.to_owned();
    }
    let ends: Vec<usize> = s.char_indices().map(|(i, _)| i).skip(1).collect();
    // The longest prefix that fits with `...`, by binary search over its end.
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if metrics.width(&format!("{}...", &s[..ends[mid - 1]]), size) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    match lo {
        0 => "...".to_owned(),
        n => format!("{}...", &s[..ends[n - 1]]),
    }
}

/// A card's ticket or assignee: text cut to fit in small type, or, with a formula (LEMB-1), one
/// line of runs at the normal size, which is not cut.
enum Meta {
    Text(String),
    Math(Vec<Span>),
}

/// A card as laid out: its label's lines, its ticket and assignee (cut to share the card's
/// width), the height of their line, and its height.
struct CardBox {
    lines: Vec<Vec<Span>>,
    ticket: Option<Meta>,
    assigned: Option<Meta>,
    meta_h: f32,
    priority: Option<Priority>,
    h: f32,
}

/// Draws `board` (MKAN-3).
pub fn kanban(board: &Kanban, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let px = Px::new(metrics, theme);
    let (fs, lh) = (theme.font_size, theme.line_height);
    let small = fs - 2.0;
    let small_lh = lh - 4.0;
    let math = |t: &str| {
        formula::has(t, Delim::Dollar).then(|| {
            let runs = formula::runs(t, Delim::Dollar);
            let w = px.text_size(std::slice::from_ref(&runs)).0;
            (runs, w)
        })
    };
    // A formula ticket or assignee is not cut: columns widen to hold the widest meta line with
    // a formula, where text beside a formula gets up to half the usual width.
    let half_text = (COL_W - 2.0 * COL_PAD - 2.0 * CARD_PAD - 8.0) / 2.0;
    let need = (board.columns.iter())
        .flat_map(|c| &c.cards)
        .map(|card| {
            let w = |m: &Option<String>| {
                m.as_deref().map(|t| match math(t) {
                    Some((_, w)) => (true, w),
                    None => (false, metrics.width(t, small).min(half_text)),
                })
            };
            match (w(&card.ticket), w(&card.assigned)) {
                (Some((tm, tw)), Some((am, aw))) if tm || am => tw + 8.0 + aw,
                (Some((true, w)), None) | (None, Some((true, w))) => w,
                _ => 0.0,
            }
        })
        .fold(0.0f32, f32::max);
    let col_w = COL_W.max(need + 2.0 * COL_PAD + 2.0 * CARD_PAD);
    let text_w = col_w - 2.0 * COL_PAD - 2.0 * CARD_PAD;
    let dots = metrics.width("...", small);
    let title = board
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let title_size = fs * 1.2;
    let top = MARGIN + if title.is_some() { lh + 16.0 } else { 0.0 };

    let headers: Vec<Vec<Vec<Span>>> = board
        .columns
        .iter()
        .map(|c| {
            let bold: Vec<Vec<Span>> = c
                .label
                .runs()
                .into_iter()
                .map(|l| l.into_iter().map(|s| Span { bold: !s.math, ..s }).collect())
                .collect();
            wrap_words(&px, &bold, col_w - 2.0 * COL_PAD)
        })
        .collect();
    let header_h = headers.iter().map(|l| px.text_size(l).1).fold(lh, f32::max) + 2.0 * COL_PAD;
    let cards: Vec<Vec<CardBox>> = board
        .columns
        .iter()
        .map(|c| {
            c.cards
                .iter()
                .map(|card| {
                    let lines = wrap_words(&px, &card.label.runs(), text_w);
                    let meta = card.ticket.is_some() || card.assigned.is_some();
                    let (ticket_m, assigned_m) = (
                        card.ticket.as_deref().and_then(math),
                        card.assigned.as_deref().and_then(math),
                    );
                    // A text ticket takes up to half the width when there is a text assignee,
                    // and leaves room for a formula one; the assignee takes the rest after a
                    // gap. Text with no room for `...` is left out.
                    let half = match (&card.assigned, &assigned_m) {
                        (_, Some((_, w))) => text_w - 8.0 - w,
                        (Some(_), None) => (text_w - 8.0) / 2.0,
                        (None, _) => text_w,
                    };
                    let one = |m: &Meta| match m {
                        Meta::Text(t) => metrics.width(t, small),
                        Meta::Math(l) => px.text_size(std::slice::from_ref(l)).0,
                    };
                    let meta_of = |t: &str, m: Option<(Vec<Span>, f32)>, max: f32| match m {
                        Some((runs, _)) => Some(Meta::Math(runs)),
                        None => (max >= dots || metrics.width(t, small) <= max)
                            .then(|| Meta::Text(fit(metrics, t, small, max))),
                    };
                    let ticket = (card.ticket.as_deref()).and_then(|t| meta_of(t, ticket_m, half));
                    let used = ticket.as_ref().map_or(0.0, |m| one(m) + 8.0);
                    let assigned = (card.assigned.as_deref())
                        .and_then(|a| meta_of(a, assigned_m, text_w - used));
                    // A formula makes its line taller than the small type's.
                    let meta_h = [&ticket, &assigned]
                        .into_iter()
                        .flatten()
                        .filter_map(|m| match m {
                            Meta::Math(l) => Some(px.text_size(std::slice::from_ref(l)).1),
                            Meta::Text(_) => None,
                        })
                        .fold(small_lh, f32::max);
                    let h = 2.0 * CARD_PAD
                        + px.text_size(&lines).1
                        + if meta { 4.0 + meta_h } else { 0.0 };
                    CardBox {
                        lines,
                        ticket,
                        assigned,
                        meta_h,
                        priority: card.priority,
                        h,
                    }
                })
                .collect()
        })
        .collect();
    let body_h = cards
        .iter()
        .map(|cs| cs.iter().map(|c| c.h + CARD_GAP).sum::<f32>())
        .fold(0.0f32, f32::max);
    let col_h = header_h + body_h + COL_PAD;
    let n = board.columns.len() as f32;
    let content_w = (n * col_w + (n - 1.0).max(0.0) * COL_GAP).max(0.0);
    let width = (content_w + 2.0 * MARGIN)
        .max(title.map_or(0.0, |t| metrics.width(t, title_size)) + 2.0 * MARGIN);
    let left = (width - content_w) / 2.0;
    let height = if board.columns.is_empty() {
        top + MARGIN
    } else {
        top + col_h + MARGIN
    };

    let mut p = Painter::new(theme, metrics);
    // The formulas typeset to size the board are the ones drawn.
    p.formulas = px.formulas.clone();
    let text = |p: &mut Painter, owner: Owner, s: &str, center: Pt, size: f32| {
        p.elements.push(Element {
            owner,
            primitive: Primitive::Text {
                text: s.to_owned(),
                center,
                size,
                color: theme.text,
                style: TextStyle::default(),
            },
        });
    };
    if let Some(t) = title {
        text(
            &mut p,
            Owner::Diagram,
            t,
            Pt::new(width / 2.0, MARGIN + lh / 2.0),
            title_size,
        );
    }
    let card_stroke = Some(Stroke {
        width: 1.0,
        color: theme.node_stroke,
        dash: None,
    });
    // Every column and card, in order, is owned by `Owner::Node` of its place (WYSIWY-28).
    let mut n = 0;
    for (i, (lines, column)) in headers.iter().zip(&cards).enumerate() {
        let owner = Owner::Node(n);
        n += 1;
        let x = left + i as f32 * (col_w + COL_GAP);
        let col = BoxF {
            x,
            y: top,
            w: col_w,
            h: col_h,
        };
        p.path(
            owner,
            shapes::rounded(col, 6.0),
            Some(theme.edge_label_fill),
            None,
        );
        p.lines(
            owner,
            lines,
            Pt::new(x + col_w / 2.0, top + header_h / 2.0),
            theme.text,
        );
        let mut y = top + header_h;
        for c in column {
            let owner = Owner::Node(n);
            n += 1;
            let b = BoxF {
                x: x + COL_PAD,
                y,
                w: col_w - 2.0 * COL_PAD,
                h: c.h,
            };
            p.path(
                owner,
                shapes::rounded(b, 4.0),
                Some(theme.background),
                card_stroke,
            );
            if let Some(pr) = c.priority {
                let stripe = BoxF {
                    x: b.x + 1.0,
                    y: b.y + 1.0,
                    w: STRIPE,
                    h: b.h - 2.0,
                };
                p.path(
                    owner,
                    shapes::rounded(stripe, 2.0),
                    Some(priority_color(pr)),
                    None,
                );
            }
            // Each line on its own, so the text is aligned left.
            let th = px.text_size(&c.lines).1;
            let mut line_top = b.y + CARD_PAD;
            for line in &c.lines {
                let one = std::slice::from_ref(line);
                let (w, h) = px.text_size(one);
                let y = line_top + h / 2.0;
                p.lines(owner, one, Pt::new(b.x + CARD_PAD + w / 2.0, y), theme.text);
                line_top += h;
            }
            let meta_y = b.y + CARD_PAD + th + 4.0 + c.meta_h / 2.0;
            for (m, right) in [(&c.ticket, false), (&c.assigned, true)] {
                let Some(m) = m else { continue };
                let w = match m {
                    Meta::Text(t) => metrics.width(t, small),
                    Meta::Math(l) => px.text_size(std::slice::from_ref(l)).0,
                };
                let x = if right {
                    b.right() - CARD_PAD - w / 2.0
                } else {
                    b.x + CARD_PAD + w / 2.0
                };
                match m {
                    Meta::Text(t) => text(&mut p, owner, t, Pt::new(x, meta_y), small),
                    Meta::Math(l) => {
                        p.lines(
                            owner,
                            std::slice::from_ref(l),
                            Pt::new(x, meta_y),
                            theme.text,
                        );
                    }
                }
            }
            y += c.h + CARD_GAP;
        }
    }
    let mut scene = Scene::new(width, height, theme.page_color(), p.elements);
    scene.links = links(board);
    scene
}

/// The links of the cards with a ticket, on a board with a base URL for them (DISPLA-14).
fn links(board: &Kanban) -> Vec<Link> {
    // A column, then its cards, as they are numbered in the drawing.
    let items =
        (board.columns.iter()).flat_map(|c| std::iter::once(None).chain(c.cards.iter().map(Some)));
    items
        .enumerate()
        .filter_map(|(n, card)| {
            let url = board.ticket_url(card?.ticket.as_deref()?)?;
            Some(Link {
                target: Some("_blank".to_owned()),
                ..Link::new(Owner::Node(n), url)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    fn draw(src: &str) -> Scene {
        let (board, d) = crate::kanban::parse(src).lower();
        assert!(d.is_empty(), "{d:?}");
        kanban(&board, &Approx, &Theme::LIGHT)
    }

    /// The texts owned by `owner`, with their left and right edges.
    fn texts(s: &Scene, owner: Owner) -> Vec<(String, f32, f32)> {
        (s.elements.iter())
            .filter(|e| e.owner == owner)
            .filter_map(|e| match &e.primitive {
                Primitive::Text {
                    text,
                    center,
                    size,
                    style,
                    ..
                } => {
                    let w = Approx.styled_width(text, *size, *style);
                    Some((text.clone(), center.x - w / 2.0, center.x + w / 2.0))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn long_words_stay_inside_the_card() {
        let word = "Supercalifragilisticexpialidocious_card_identifier_name";
        let s = draw(&format!("kanban\n  todo[{word}_header]\n    a[{word}]\n"));
        for owner in [Owner::Node(0), Owner::Node(1)] {
            let t = texts(&s, owner);
            assert!(t.len() > 1, "{t:?}");
            for (text, left, right) in t {
                assert!(left >= MARGIN + COL_PAD, "{text}");
                assert!(right <= MARGIN + COL_W - COL_PAD, "{text}");
            }
        }
    }

    #[test]
    fn formula_ticket_widens_the_column_beside_its_assignee() {
        let ticket = "$$x_1 + x_2 + x_3 + x_4 + x_5 + x_6 + x_7 + x_8 + x_9 + y_1 + y_2 + y_3$$";
        let s = draw(&format!(
            "kanban\n  todo[Todo]\n    a[Card]@{{ ticket: '{ticket}', assigned: 'sam' }}\n"
        ));
        let px = Px::new(&Approx, &Theme::LIGHT);
        let runs = formula::runs(ticket, Delim::Dollar);
        let w = px.text_size(&[runs]).0;
        assert!(w > COL_W, "{w}");
        let inset = MARGIN + COL_PAD + CARD_PAD;
        let t = texts(&s, Owner::Node(1));
        let (_, left, right) = t.iter().find(|(text, ..)| text == "sam").unwrap();
        assert!(*left >= inset + w + 8.0 - 0.01, "{left} {w}");
        assert!(*right <= s.width - inset + 0.01, "{right} {}", s.width);
        assert!(t.iter().all(|(text, ..)| text != "..."), "{t:?}");
    }
}
