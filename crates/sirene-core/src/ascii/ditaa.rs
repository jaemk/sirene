//! Ditaa drawings as text (PDITAA-3): the grid as read, without the `cXXX` and `{x}` tags.

use super::Options;
use crate::ditaa::Drawing;

/// Renders `drawing` as text.
pub fn render(drawing: &Drawing, _options: &Options) -> String {
    let mut grid: Vec<Vec<char>> = drawing.source.iter().map(|r| r.chars().collect()).collect();
    // The tags are not drawn: blank them where the reader took them out of the text.
    for b in &drawing.boxes {
        if b.fill.is_none() && b.tag.is_none() {
            continue;
        }
        for row in grid.iter_mut().take(b.y + b.h).skip(b.y + 1) {
            let mut x = b.x + 1;
            let end = (b.x + b.w).min(row.len());
            while x < end {
                let rest: String = row[x..end].iter().collect();
                let word: String = rest.chars().take_while(|c| *c != ' ').collect();
                let n = word.chars().count();
                let tag = word.starts_with('{') && word.ends_with('}');
                let color = n == 4 && word.starts_with('c') && !word[1..].is_empty();
                if (tag && b.tag.is_some()) || (color && b.fill.is_some()) {
                    for c in &mut row[x..x + n] {
                        *c = ' ';
                    }
                }
                x += n.max(1);
            }
        }
    }
    let mut out = String::new();
    for row in grid {
        let line: String = row.into_iter().collect();
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echoes_the_grid_without_tags() {
        let (d, _) = crate::ditaa::parse("  +-------+\n  | a cRED|\n  +-------+\n", "", 0);
        let out = render(&d, &Options::UNICODE);
        assert_eq!(out, "+-------+\n| a     |\n+-------+\n");
    }
}
