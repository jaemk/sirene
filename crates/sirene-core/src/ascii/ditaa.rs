//! Ditaa drawings as text (PDITAA-3): the grid as read, without the `cXXX` and `{x}` tags.

use super::Options;
use crate::ditaa::Drawing;

/// Renders `drawing` as text. The reader already blanked the tags it read in `source`.
pub fn render(drawing: &Drawing, _options: &Options) -> String {
    let mut out = String::new();
    for row in &drawing.source {
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(src: &str) -> String {
        let (d, _) = crate::ditaa::parse(src, "", 0);
        render(&d, &Options::UNICODE)
    }

    #[test]
    fn echoes_the_grid_without_tags() {
        assert_eq!(
            draw("  +-------+\n  | a cRED|\n  +-------+\n"),
            "+-------+\n| a     |\n+-------+\n"
        );
    }

    #[test]
    fn keeps_words_that_are_not_tags() {
        assert_eq!(
            draw("+------------+\n| cats cRED  |\n+------------+\n"),
            "+------------+\n| cats       |\n+------------+\n"
        );
        assert_eq!(
            draw("+----------+\n| {x} {s}  |\n+----------+\n"),
            "+----------+\n| {x}      |\n+----------+\n"
        );
        let nested = "+--------------+\n| cRED         |\n| +--------+   |\n| | cool   |   |\n| +--------+   |\n+--------------+\n";
        assert!(draw(nested).contains("| cool   |"), "{}", draw(nested));
    }
}
