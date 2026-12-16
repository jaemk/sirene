//! Wire diagrams as text (PWIRE-2): the pixel layout on a grid of 8 by 16 pixel cells.

use super::{Options, cell_width, width};
use crate::wire::Wire;

const CELL_W: f32 = 8.0;
const CELL_H: f32 = 16.0;

/// The second cell of a wide character, which is not output.
const TAIL: char = '\0';

struct Grid {
    rows: Vec<Vec<char>>,
}

impl Grid {
    fn put(&mut self, x: f32, y: f32, c: char) {
        // Clip what falls left of or above the grid (and NaN) instead of saturating to 0.
        if !(x >= 0.0 && y >= 0.0) {
            return;
        }
        let (col, row) = ((x / CELL_W) as usize, (y / CELL_H) as usize);
        let Some(r) = self.rows.get_mut(row) else {
            return;
        };
        let Some(&old) = r.get(col) else {
            return;
        };
        // Writing over half of a wide character leaves a space in its other half.
        if old == TAIL {
            if let Some(head) = col.checked_sub(1).and_then(|p| r.get_mut(p)) {
                *head = ' ';
            }
        } else if let Some(next) = r.get_mut(col + 1).filter(|n| **n == TAIL) {
            *next = ' ';
        }
        if let Some(cell) = r.get_mut(col) {
            *cell = c;
        }
    }

    /// Writes `text` from `(x, y)`; a wide character takes two cells, and one that would reach
    /// `limit` is left out with the rest.
    fn text(&mut self, x: f32, y: f32, text: &str, limit: Option<f32>) {
        let mut at = x;
        for c in text.chars() {
            let w = cell_width(c);
            if w == 0 {
                continue;
            }
            if limit.is_some_and(|l| at + (w - 1) as f32 * CELL_W >= l) {
                break;
            }
            self.put(at, y, c);
            if w == 2 {
                // A wide character whose head is clipped leaves a space, not a lone tail.
                let tail = if at < 0.0 { ' ' } else { TAIL };
                self.put(at + CELL_W, y, tail);
            }
            at += w as f32 * CELL_W;
        }
    }
}

/// Renders `wire` as text.
pub fn render(wire: &Wire, _options: &Options) -> String {
    let mut right = wire.width;
    let mut bottom = wire.height;
    for b in &wire.boxes {
        right = right.max(b.x + b.w);
        bottom = bottom.max(b.y + b.h);
    }
    for l in &wire.links {
        let (x, y) = if l.vertical {
            (l.x, l.end)
        } else {
            (l.end, l.y)
        };
        right = right.max(x);
        bottom = bottom.max(y);
    }
    for t in &wire.texts {
        let width = t
            .text
            .split('\n')
            .map(|l| width(l).max(0))
            .max()
            .unwrap_or(0);
        right = right.max(t.x + width as f32 * CELL_W);
        bottom = bottom.max(t.y + CELL_H * t.text.split('\n').count() as f32);
    }
    let cols = (right / CELL_W) as usize + 2;
    let rows = (bottom / CELL_H) as usize + 2;
    let mut grid = Grid {
        rows: vec![vec![' '; cols]; rows],
    };
    for b in &wire.boxes {
        let (x1, y1) = (b.x + b.w - CELL_W, b.y + b.h - CELL_H);
        let mut x = b.x;
        while x <= x1 {
            grid.put(x, b.y, '-');
            grid.put(x, y1, '-');
            x += CELL_W;
        }
        let mut y = b.y;
        while y <= y1 {
            grid.put(b.x, y, '|');
            grid.put(x1, y, '|');
            y += CELL_H;
        }
        for (x, y) in [(b.x, b.y), (x1, b.y), (b.x, y1), (x1, y1)] {
            grid.put(x, y, '+');
        }
        grid.text(b.x + CELL_W, b.y + CELL_H, &b.name, Some(x1));
    }
    for l in &wire.links {
        let (line, head_start, head_end) = match (l.vertical, l.bus) {
            (false, false) => ('-', '<', '>'),
            (false, true) => ('=', '<', '>'),
            (true, false) => ('|', '^', 'v'),
            (true, true) => ('#', '^', 'v'),
        };
        let (from, to, step) = if l.vertical {
            (l.y, l.end, CELL_H)
        } else {
            (l.x, l.end, CELL_W)
        };
        let mut u = from;
        while u < to {
            let (x, y) = if l.vertical { (l.x, u) } else { (u, l.y) };
            grid.put(x, y, line);
            u += step;
        }
        let at = |u: f32| if l.vertical { (l.x, u) } else { (u, l.y) };
        if l.arrows.0 {
            let (x, y) = at(from);
            grid.put(x, y, head_start);
        }
        if l.arrows.1 {
            let (x, y) = at(to - step.min(to - from).max(0.0));
            grid.put(x, y, head_end);
        }
        if !l.label.is_empty() {
            let (x, y) = if l.vertical {
                (l.x + CELL_W, (from + to) / 2.0)
            } else {
                (from + CELL_W, l.y - CELL_H)
            };
            grid.text(x, y.max(0.0), &l.label, None);
        }
    }
    for s in &wire.spots {
        grid.put(s.x, s.y, '*');
    }
    for t in &wire.texts {
        for (i, line) in t.text.split('\n').enumerate() {
            grid.text(t.x, t.y + CELL_H * i as f32, line, None);
        }
    }
    let mut out = String::new();
    for row in &grid.rows {
        let line: String = row.iter().filter(|&&c| c != TAIL).collect();
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.trim_end().to_string() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{WireBox, WireLink};

    #[test]
    fn draws_a_box_and_a_link() {
        let wire = Wire {
            boxes: vec![
                WireBox {
                    x: 8.0,
                    y: 16.0,
                    w: 64.0,
                    h: 48.0,
                    name: "A".into(),
                    fill: None,
                },
                WireBox {
                    x: 120.0,
                    y: 16.0,
                    w: 64.0,
                    h: 48.0,
                    name: "B".into(),
                    fill: None,
                },
            ],
            links: vec![WireLink {
                vertical: false,
                bus: false,
                arrows: (false, true),
                x: 72.0,
                y: 32.0,
                end: 120.0,
                color: None,
                label: String::new(),
            }],
            width: 200.0,
            height: 80.0,
            ..Wire::default()
        };
        let text = render(&wire, &Options::ASCII);
        assert!(text.contains("|A     |"), "{text}");
        assert!(text.contains("|----->|"), "{text}");
    }

    #[test]
    fn text_at_a_negative_x_is_clipped() {
        use crate::wire::WireText;
        let at = |x: f32| Wire {
            texts: vec![WireText {
                x,
                y: 0.0,
                text: "日本語ab".into(),
            }],
            width: 64.0,
            height: 16.0,
            ..Wire::default()
        };
        // Only what reaches column 0 is drawn; a wide character cut in half leaves a space.
        assert_eq!(render(&at(-48.0), &Options::ASCII), "ab\n");
        assert_eq!(render(&at(-40.0), &Options::ASCII), " ab\n");
        assert_eq!(render(&at(-8.0), &Options::ASCII), " 本語ab\n");
        assert_eq!(render(&at(f32::NAN), &Options::ASCII), "\n");
    }

    #[test]
    fn wide_names_take_two_columns() {
        use unicode_width::UnicodeWidthStr;
        let wire = Wire {
            boxes: vec![WireBox {
                x: 0.0,
                y: 0.0,
                w: 64.0,
                h: 48.0,
                name: "日本語の部品".into(),
                fill: None,
            }],
            width: 64.0,
            height: 48.0,
            ..Wire::default()
        };
        let text = render(&wire, &Options::ASCII);
        let widths: Vec<usize> = text.lines().map(UnicodeWidthStr::width).collect();
        // Every row of the box is as wide as its border, the name cut to the cells inside.
        assert_eq!(widths, [8, 8, 8], "{text}");
        assert!(text.contains("|日本語|"), "{text}");
    }
}
