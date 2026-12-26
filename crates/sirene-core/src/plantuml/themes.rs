//! The colors of the themes PlantUML comes with (PSKIN-2). They are read from PlantUML's theme
//! files; see THIRD-PARTY-NOTICES.

/// A theme on each line: its name, then `element=fill/border/text` for the elements it colors, as
/// `RRGGBB`. Of `page` they are the background, the lines, and the text on it, and `box` is every
/// element with no colors of its own.
///
/// Where a theme's text does not read on its fill, or its page is transparent, the file has a
/// color that does.
const THEMES: &str = include_str!("themes.txt");

/// The CSS colors of an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Colors {
    pub element: &'static str,
    pub fill: String,
    pub border: String,
    pub text: String,
}

/// The names of the themes, sorted.
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    THEMES.lines().filter_map(|l| l.split(' ').next())
}

/// The elements that the theme `name` colors, `page` and `box` first.
pub(super) fn find(name: &str) -> Option<Vec<Colors>> {
    let line = THEMES.lines().find(|l| {
        let own = l.split(' ').next();
        own.is_some_and(|n| n.eq_ignore_ascii_case(name))
    })?;
    let colors = |word: &'static str| {
        let (element, colors) = word.split_once('=')?;
        let mut colors = colors.split('/').map(|c| format!("#{c}"));
        Some(Colors {
            element,
            fill: colors.next()?,
            border: colors.next()?,
            text: colors.next()?,
        })
    };
    Some(line.split(' ').filter_map(colors).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{contrast, parse_color};

    #[test]
    fn themes_read() {
        let names: Vec<&str> = names().collect();
        assert_eq!(names.len(), 43);
        assert!(names.is_sorted(), "{names:?}");
        assert_eq!(find("_none_"), Some(Vec::new()));
        assert_eq!(find("nope"), None);
        assert_eq!(find("Cerulean"), find("cerulean"));
        for name in names.into_iter().filter(|n| *n != "_none_") {
            let theme = find(name).unwrap();
            let elements: Vec<&str> = theme.iter().map(|c| c.element).collect();
            assert_eq!(elements[..4], ["page", "box", "note", "package"], "{name}");
            let page = parse_color(&theme[0].fill).unwrap();
            let text = parse_color(&theme[0].text).unwrap();
            for c in &theme {
                let of = |c: &str| parse_color(c).unwrap_or_else(|| panic!("{name}: {c}"));
                let (fill, border) = (of(&c.fill), of(&c.border));
                assert!(contrast(of(&c.text), fill) >= 2.9, "{name}: {c:?}");
                // Lines are drawn on the page.
                if c.element == "page" {
                    assert!(contrast(border, page) >= 1.5, "{name}: {c:?}");
                }
            }
            // The labels of lines in a package are the page's.
            let package = parse_color(&theme[3].fill).unwrap();
            assert!(contrast(text, package) >= 2.9, "{name}");
        }
    }
}
