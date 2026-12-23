//! Salt wireframes to a scene (PSALT-1, PSALT-2): a grid sizes its columns and rows to the
//! widest and tallest widget in each, and each widget draws as a plain control.

use super::shapes::{self, BoxF};
use super::{
    Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle, Theme,
};
use crate::salt::{Grid, GridKind, Lines, Widget, Wireframe};

const MARGIN: f32 = 10.0;
const ROW_H: f32 = 24.0;
const COL_GAP: f32 = 10.0;
const ROW_GAP: f32 = 4.0;
/// Space inside a grid that draws a border.
const PAD: f32 = 6.0;
const BOX: f32 = 12.0;
const BOX_GAP: f32 = 6.0;
const FIELD_MIN: f32 = 80.0;
const RULE_H: f32 = 10.0;
const TITLE_H: f32 = 10.0;
/// Width of a scroll bar, and the room a tab or menu entry takes around its text.
const BAR: f32 = 12.0;
/// Space between the content and a scroll bar.
const BAR_GAP: f32 = 4.0;
const TAB_PAD: f32 = 5.0;
/// Indent of each tree level, and the room for the marker before a tree item's text.
const INDENT: f32 = 14.0;
const MARKER: f32 = 12.0;

struct Dim {
    /// Room taken by a vertical scroll bar on the right.
    bar_w: f32,
    cols: Vec<f32>,
    rows: Vec<f32>,
    pad: f32,
    /// Room left and right of the cells inside the padding, for the ends of a menu bar or of tabs.
    inset: f32,
    top: f32,
    w: f32,
    h: f32,
}

struct Draw<'a, M: TextMetrics> {
    metrics: &'a M,
    theme: &'a Theme,
    out: Vec<Element>,
}

fn el(primitive: Primitive) -> Element {
    Element {
        owner: Owner::Diagram,
        primitive,
    }
}

fn is_rule(w: &Widget) -> bool {
    matches!(w, Widget::Rule(_))
}

impl<M: TextMetrics> Draw<'_, M> {
    fn size(&self) -> f32 {
        self.theme.font_size
    }

    fn text_w(&self, text: &str) -> f32 {
        self.metrics.width(text, self.size())
    }

    fn widget_size(&self, w: &Widget) -> (f32, f32) {
        match w {
            Widget::Empty | Widget::Rule(_) => (0.0, ROW_H),
            Widget::Text(t) => (self.text_w(t), ROW_H),
            Widget::Button(t) => (self.text_w(t) + 16.0, ROW_H),
            Widget::Check { label, .. } | Widget::Radio { label, .. } => {
                let gap = if label.is_empty() { 0.0 } else { BOX_GAP };
                (BOX + gap + self.text_w(label), ROW_H)
            }
            Widget::Field(t) => ((self.text_w(t) + 12.0).max(FIELD_MIN), ROW_H),
            Widget::Drop(t) => ((self.text_w(t) + 32.0).max(FIELD_MIN), ROW_H),
            Widget::Node { depth, text } => {
                (*depth as f32 * INDENT + MARKER + self.text_w(text), ROW_H)
            }
            Widget::Grid(g) => {
                let d = self.measure(g);
                (d.w, d.h)
            }
        }
    }

    fn measure(&self, g: &Grid) -> Dim {
        let n = g.rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut cols = vec![0.0f32; n];
        let mut rows = Vec::with_capacity(g.rows.len());
        for row in &g.rows {
            let mut h = 0.0f32;
            for (c, w) in row.iter().enumerate() {
                let (cw, ch) = self.widget_size(w);
                cols[c] = cols[c].max(cw);
                h = h.max(if is_rule(w) { RULE_H } else { ch });
            }
            rows.push(h);
        }
        let bordered = g.lines != Lines::None || g.group.is_some();
        let pad = if bordered { PAD } else { 0.0 };
        let inset = match g.kind {
            GridKind::Menu | GridKind::Tabs => TAB_PAD,
            _ => 0.0,
        };
        let top = if g.group.is_some() { TITLE_H } else { 0.0 };
        let gaps_x = n.saturating_sub(1) as f32 * COL_GAP;
        let gaps_y = rows.len().saturating_sub(1) as f32 * ROW_GAP;
        let title_w = g
            .group
            .as_deref()
            .filter(|t| !t.is_empty())
            .map_or(0.0, |t| self.text_w(t) + 16.0);
        let (bar_w, bar_h) = match g.kind {
            GridKind::Scroll {
                vertical,
                horizontal,
            } => (
                if vertical { BAR + BAR_GAP } else { 0.0 },
                if horizontal { BAR + BAR_GAP } else { 0.0 },
            ),
            _ => (0.0, 0.0),
        };
        let w = (cols.iter().sum::<f32>() + gaps_x + (pad + inset) * 2.0 + bar_w)
            .max(title_w + pad * 2.0);
        let h = rows.iter().sum::<f32>() + gaps_y + pad * 2.0 + top + bar_h;
        Dim {
            bar_w,
            cols,
            rows,
            pad,
            inset,
            top,
            w,
            h,
        }
    }

    fn stroke(&self) -> Stroke {
        Stroke {
            width: 1.0,
            color: self.theme.edge,
            dash: None,
        }
    }

    fn line(&mut self, a: Pt, b: Pt, dash: Option<(f32, f32)>) {
        let mut stroke = self.stroke();
        stroke.dash = dash;
        self.out.push(el(Primitive::Path {
            clip: None,
            segments: vec![Segment::Move(a), Segment::Line(b)],
            fill: None,
            stroke: Some(stroke),
        }));
    }

    fn rect(&mut self, b: BoxF, radius: f32, fill: Option<Color>) {
        let segments = if radius > 0.0 {
            shapes::rounded(b, radius)
        } else {
            shapes::polygon(&[
                (b.x, b.y),
                (b.right(), b.y),
                (b.right(), b.bottom()),
                (b.x, b.bottom()),
            ])
        };
        let stroke = Some(self.stroke());
        self.out.push(el(Primitive::Path {
            clip: None,
            segments,
            fill,
            stroke,
        }));
    }

    fn text(&mut self, text: &str, x: f32, y: f32) {
        if text.is_empty() {
            return;
        }
        let w = self.text_w(text);
        self.out.push(el(Primitive::Text {
            text: text.to_owned(),
            center: Pt::new(x + w / 2.0, y),
            size: self.size(),
            color: self.theme.text,
            style: TextStyle::default(),
        }));
    }

    /// Draws `w` in the cell at `(x, y)` of `width` by `height`.
    fn widget(&mut self, w: &Widget, x: f32, y: f32, width: f32, height: f32) {
        let mid = y + height / 2.0;
        match w {
            Widget::Empty | Widget::Rule(_) => {}
            Widget::Text(t) => self.text(t, x, mid),
            Widget::Button(t) => {
                let tw = self.text_w(t);
                let b = BoxF {
                    x,
                    y: y + 2.0,
                    w: tw + 16.0,
                    h: height - 4.0,
                };
                self.rect(b, 4.0, Some(self.theme.node_fill));
                self.text(t, x + 8.0, mid);
            }
            Widget::Check { checked, label } => {
                let b = BoxF {
                    x,
                    y: mid - BOX / 2.0,
                    w: BOX,
                    h: BOX,
                };
                self.rect(b, 0.0, None);
                if *checked {
                    let p = |dx: f32, dy: f32| Pt::new(x + dx, mid - BOX / 2.0 + dy);
                    let mut stroke = self.stroke();
                    stroke.width = 1.6;
                    self.out.push(el(Primitive::Path {
                        clip: None,
                        segments: vec![
                            Segment::Move(p(2.5, 6.5)),
                            Segment::Line(p(5.0, 9.5)),
                            Segment::Line(p(9.5, 2.5)),
                        ],
                        fill: None,
                        stroke: Some(stroke),
                    }));
                }
                self.text(label, x + BOX + BOX_GAP, mid);
            }
            Widget::Radio { checked, label } => {
                let c = Pt::new(x + BOX / 2.0, mid);
                let stroke = Some(self.stroke());
                self.out.push(el(Primitive::Path {
                    clip: None,
                    segments: shapes::ellipse(c, BOX / 2.0, BOX / 2.0),
                    fill: None,
                    stroke,
                }));
                if *checked {
                    self.out.push(el(Primitive::Path {
                        clip: None,
                        segments: shapes::ellipse(c, BOX / 4.0, BOX / 4.0),
                        fill: Some(self.theme.edge),
                        stroke: None,
                    }));
                }
                self.text(label, x + BOX + BOX_GAP, mid);
            }
            Widget::Field(t) => {
                let b = BoxF {
                    x,
                    y: y + 2.0,
                    w: width,
                    h: height - 4.0,
                };
                self.rect(b, 0.0, Some(self.theme.background));
                self.text(t, x + 6.0, mid);
            }
            Widget::Drop(t) => {
                let b = BoxF {
                    x,
                    y: y + 2.0,
                    w: width,
                    h: height - 4.0,
                };
                self.rect(b, 0.0, Some(self.theme.background));
                self.text(t, x + 6.0, mid);
                let (ax, ay) = (b.right() - 12.0, mid);
                self.out.push(el(Primitive::Path {
                    clip: None,
                    segments: shapes::polygon(&[
                        (ax - 4.0, ay - 2.0),
                        (ax + 4.0, ay - 2.0),
                        (ax, ay + 3.0),
                    ]),
                    fill: Some(self.theme.edge),
                    stroke: None,
                }));
            }
            Widget::Node { depth, text } => {
                let left = x + *depth as f32 * INDENT;
                // A short stub from the parent's column to the item.
                self.line(
                    Pt::new(left + 2.0, mid),
                    Pt::new(left + MARKER - 3.0, mid),
                    None,
                );
                self.text(text, left + MARKER, mid);
            }
            Widget::Grid(g) => self.grid(g, x, y),
        }
    }

    /// The outline of a tab or menu entry around `b`.
    fn tab(&mut self, b: BoxF, fill: Option<Color>) {
        self.rect(b, 3.0, fill);
    }

    /// A scroll bar in `b`: the track, a thumb, and an arrow at each end. `vertical` runs it down.
    fn scroll_bar(&mut self, b: BoxF, vertical: bool) {
        self.rect(b, 0.0, Some(self.theme.node_fill));
        let (len, cross) = if vertical { (b.h, b.w) } else { (b.w, b.h) };
        let at = |u: f32, v: f32| {
            if vertical {
                (b.x + v, b.y + u)
            } else {
                (b.x + u, b.y + v)
            }
        };
        let mid = cross / 2.0;
        for (tip, dir) in [(3.0, 1.0), (len - 3.0, -1.0)] {
            self.out.push(el(Primitive::Path {
                clip: None,
                segments: shapes::polygon(&[
                    at(tip, mid),
                    at(tip + dir * 3.0, mid - 3.0),
                    at(tip + dir * 3.0, mid + 3.0),
                ]),
                fill: Some(self.theme.edge),
                stroke: None,
            }));
        }
        let (from, to) = (len * 0.2 + 4.0, len * 0.5 + 4.0);
        let (p, q) = (at(from, 2.0), at(to, cross - 2.0));
        self.rect(
            BoxF {
                x: p.0.min(q.0),
                y: p.1.min(q.1),
                w: (q.0 - p.0).abs(),
                h: (q.1 - p.1).abs(),
            },
            0.0,
            Some(self.theme.background),
        );
    }

    /// Draws `g` with its top left at `(x, y)`.
    fn grid(&mut self, g: &Grid, x: f32, y: f32) {
        let d = self.measure(g);
        let (left, top) = (x + d.pad + d.inset, y + d.pad + d.top);
        let inner_w = d.w - (d.pad + d.inset) * 2.0 - d.bar_w;
        let mut ys = Vec::with_capacity(d.rows.len());
        let mut cy = top;
        for (r, row) in g.rows.iter().enumerate() {
            ys.push(cy);
            let mut cx = left;
            let mut rule = None;
            if r == 0 && g.kind == GridKind::Menu {
                let bar = BoxF {
                    x,
                    y: cy,
                    w: d.w,
                    h: d.rows[0],
                };
                self.rect(bar, 0.0, Some(self.theme.node_fill));
            }
            if r == 0 && g.kind == GridKind::Tabs {
                let base = cy + d.rows[0] + ROW_GAP / 2.0;
                self.line(Pt::new(x, base), Pt::new(x + d.w, base), None);
            }
            for (c, w) in row.iter().enumerate() {
                if let Widget::Rule(ch) = w {
                    rule = Some(*ch);
                }
                if r == 0 && g.kind == GridKind::Tabs {
                    let b = BoxF {
                        x: cx - TAB_PAD,
                        y: cy,
                        w: d.cols[c] + TAB_PAD * 2.0,
                        h: d.rows[0] + ROW_GAP / 2.0,
                    };
                    self.tab(b, (c > 0).then_some(self.theme.node_fill));
                }
                self.widget(w, cx, cy, d.cols[c], d.rows[r]);
                cx += d.cols[c] + COL_GAP;
            }
            if let Some(ch) = rule {
                let line_y = cy + d.rows[r] / 2.0;
                let dash = match ch {
                    '.' => Some((2.0, 3.0)),
                    '~' => Some((6.0, 3.0)),
                    _ => None,
                };
                self.line(Pt::new(left, line_y), Pt::new(left + inner_w, line_y), dash);
                if ch == '=' {
                    self.line(
                        Pt::new(left, line_y + 2.0),
                        Pt::new(left + inner_w, line_y + 2.0),
                        None,
                    );
                }
            }
            cy += d.rows[r] + ROW_GAP;
        }
        let outer = BoxF {
            x,
            y: y + d.top / 2.0,
            w: d.w,
            h: d.h - d.top / 2.0,
        };
        match g.lines {
            Lines::All | Lines::Outside => self.rect(outer, 0.0, None),
            Lines::Vertical | Lines::Horizontal | Lines::None => {}
        }
        if let GridKind::Scroll {
            vertical,
            horizontal,
        } = g.kind
        {
            self.rect(outer, 0.0, None);
            if vertical {
                let b = BoxF {
                    x: x + d.w - BAR,
                    y,
                    w: BAR,
                    h: d.h - if horizontal { BAR } else { 0.0 },
                };
                self.scroll_bar(b, true);
            }
            if horizontal {
                let b = BoxF {
                    x,
                    y: y + d.h - BAR,
                    w: d.w - if vertical { BAR } else { 0.0 },
                    h: BAR,
                };
                self.scroll_bar(b, false);
            }
        }
        if let Some(title) = &g.group {
            self.rect(outer, 3.0, None);
            if !title.is_empty() {
                let tw = self.text_w(title);
                // The title breaks the top border.
                self.out.push(el(Primitive::Path {
                    clip: None,
                    segments: shapes::polygon(&[
                        (x + 8.0, outer.y - 1.0),
                        (x + 16.0 + tw, outer.y - 1.0),
                        (x + 16.0 + tw, outer.y + 1.0),
                        (x + 8.0, outer.y + 1.0),
                    ]),
                    fill: Some(self.theme.background),
                    stroke: None,
                }));
                self.text(title, x + 12.0, outer.y);
            }
        }
        let mut cx = left;
        let cols = d.cols.len();
        for (c, w) in d.cols.iter().enumerate() {
            cx += w;
            if c + 1 < cols && matches!(g.lines, Lines::All | Lines::Vertical) {
                let lx = cx + COL_GAP / 2.0;
                self.line(Pt::new(lx, top - d.pad), Pt::new(lx, y + d.h), None);
            }
            cx += COL_GAP;
        }
        if matches!(g.lines, Lines::All | Lines::Horizontal) {
            for row_y in ys.iter().skip(1) {
                let ly = row_y - ROW_GAP / 2.0;
                self.line(Pt::new(x, ly), Pt::new(x + d.w, ly), None);
            }
        }
    }
}

/// Draws `wireframe` (PSALT-1).
pub fn salt(wireframe: &Wireframe, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let mut d = Draw {
        metrics,
        theme,
        out: Vec::new(),
    };
    let dim = d.measure(&wireframe.root);
    d.grid(&wireframe.root, MARGIN, MARGIN);
    Scene {
        width: dim.w + MARGIN * 2.0,
        height: dim.h + MARGIN * 2.0,
        background: theme.background,
        elements: d.out,
        links: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    #[test]
    fn draws_every_widget() {
        let (w, d) = crate::salt::parse("{#\n a | [ OK ]\n [X] b | (X) c\n \"f\" | ^d^\n ..\n}\n");
        assert!(d.is_empty(), "{d:?}");
        let scene = salt(&w, &Approx, &Theme::LIGHT);
        assert!(scene.width > 20.0 && scene.height > 20.0);
        let texts: Vec<_> = scene
            .elements
            .iter()
            .filter_map(|e| match &e.primitive {
                Primitive::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["a", "OK", "b", "c", "f", "d"]);
    }

    #[test]
    fn draws_tabs_menus_trees_and_scroll_bars() {
        let texts = |src: &str| {
            let (w, d) = crate::salt::parse(src);
            assert!(d.is_empty(), "{d:?}");
            let scene = salt(&w, &Approx, &Theme::LIGHT);
            let texts: Vec<_> = scene
                .elements
                .iter()
                .filter_map(|e| match &e.primitive {
                    Primitive::Text { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect();
            (scene, texts)
        };
        let plain = texts("{\n a | b\n}\n").0;
        let (tabs, t) = texts("{/ a | b\n}\n");
        assert_eq!(t, ["a", "b"]);
        assert!(tabs.elements.len() > plain.elements.len());
        let (menu, t) = texts("{* a | b }\n");
        assert_eq!(t, ["a", "b"]);
        assert!(menu.elements.len() > plain.elements.len());
        // The entries are inside the bar, clear of its ends.
        assert!(menu.width > plain.width + TAB_PAD);
        let (tree, t) = texts("{T\n + a\n ++ b\n}\n");
        assert_eq!(t, ["a", "b"]);
        // The deeper item is drawn further right.
        let xs: Vec<f32> = tree
            .elements
            .iter()
            .filter_map(|e| match &e.primitive {
                Primitive::Text { center, .. } => Some(center.x),
                _ => None,
            })
            .collect();
        assert!(xs[1] > xs[0]);
        let flat = texts("{\n a\n}\n").0;
        let (scroll, _) = texts("{S\n a\n}\n");
        assert!(scroll.width > flat.width && scroll.height > flat.height);
        let (vertical, _) = texts("{SI\n a\n}\n");
        assert!(vertical.width > flat.width && vertical.height == flat.height);
    }

    #[test]
    fn a_long_group_title_widens_the_scene() {
        let (w, _) = crate::salt::parse("{^\"a very long group title here\"\n a\n}\n");
        let scene = salt(&w, &Approx, &Theme::LIGHT);
        let right = scene
            .elements
            .iter()
            .filter_map(|e| match &e.primitive {
                Primitive::Text {
                    center, text, size, ..
                } => Some(center.x + Approx.width(text, *size) / 2.0),
                _ => None,
            })
            .fold(0.0f32, f32::max);
        assert!(scene.width >= right, "{} {right}", scene.width);
        let (narrow, _) = crate::salt::parse("{^\"t\"\n a\n}\n");
        assert!(scene.width > salt(&narrow, &Approx, &Theme::LIGHT).width);
    }

    #[test]
    fn nested_grids_fit_in_the_scene() {
        let (w, _) = crate::salt::parse("{+\n {# a | b } | c\n}\n");
        let scene = salt(&w, &Approx, &Theme::LIGHT);
        assert!(scene.elements.len() > 4);
        assert!(scene.width < 400.0, "{}", scene.width);
    }
}
