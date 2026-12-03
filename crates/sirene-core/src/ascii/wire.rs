//! Wire diagrams as text (PWIRE-2): the pixel layout on a grid of 8 by 16 pixel cells.

use super::Options;
use crate::wire::Wire;

const CELL_W: f32 = 8.0;
const CELL_H: f32 = 16.0;

struct Grid {
    rows: Vec<Vec<char>>,
}

impl Grid {
    fn put(&mut self, x: f32, y: f32, c: char) {
        let (col, row) = ((x / CELL_W) as usize, (y / CELL_H) as usize);
        if let Some(cell) = self.rows.get_mut(row).and_then(|r| r.get_mut(col)) {
            *cell = c;
        }
    }

    fn text(&mut self, x: f32, y: f32, text: &str, limit: Option<f32>) {
        for (i, c) in text.chars().enumerate() {
            let at = x + i as f32 * CELL_W;
            if limit.is_some_and(|l| at >= l) {
                break;
            }
            self.put(at, y, c);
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
            .map(|l| l.chars().count())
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
        let line: String = row.iter().collect();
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
        assert!(text.contains("| A     |"), "{text}");
        assert!(
            text.contains("|----->|") || text.contains("------>"),
            "{text}"
        );
    }
}
