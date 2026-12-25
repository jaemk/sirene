//! Links from diagram items, and the URLs that are drawn (DISPLA-14).

use super::Owner;
use crate::flowchart::Click;

/// A link from a diagram item: [`svg::write()`](super::svg::write()) puts it around each run of
/// elements the item owns. Only `http`, `https`, `mailto`, `tel`, and relative URLs are written; a link with
/// another is left out.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub owner: Owner,
    /// As the source has it, so it may be one the SVG leaves out, such as `javascript:...`. Check
    /// it before following it or writing it elsewhere.
    pub url: String,
    /// Where the link opens: `_self`, `_blank`, `_parent`, or `_top`. Others are left out.
    pub target: Option<String>,
    /// Text shown when the pointer rests on the item.
    pub tooltip: Option<String>,
    /// Whether only the first run of the item's elements is in the link. A graph's item has its
    /// notes drawn later, and they are not part of its link.
    pub first_run: bool,
}

impl Link {
    /// A link without a target or tooltip.
    pub fn new(owner: Owner, url: impl Into<String>) -> Link {
        Link {
            owner,
            url: url.into(),
            target: None,
            tooltip: None,
            first_run: false,
        }
    }

    /// The link that `click` and `tooltip` of the model's item give `owner`; none for a callback.
    pub(super) fn of(owner: Owner, click: Option<&Click>, tooltip: Option<&str>) -> Option<Link> {
        let Some(Click::Link { url, target }) = click else {
            return None;
        };
        Some(Link {
            target: target.clone(),
            tooltip: tooltip.map(crate::flowchart::text::tooltip),
            ..Link::new(owner, url)
        })
    }
}

/// The schemes a drawn link may have. None runs a script in the page the drawing is in.
const SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// The targets a drawn link may have.
pub(super) const TARGETS: [&str; 4] = ["_self", "_blank", "_parent", "_top"];

/// `url` without the space around it, when it may be drawn: it is relative or has one of
/// [`SCHEMES`]. Browsers drop tabs and line breaks inside a URL (`java\nscript:`), so one with a
/// control character is refused.
pub(crate) fn safe_url(url: &str) -> Option<&str> {
    let url = url.trim();
    if url.is_empty() || url.chars().any(char::is_control) {
        return None;
    }
    // A `:` after the start of a path, query, or fragment is not a scheme's.
    let scheme = url
        .split_once([':', '/', '?', '#'])
        .filter(|(before, _)| url[before.len()..].starts_with(':'))
        .map(|(before, _)| before);
    match scheme {
        Some(s) => SCHEMES
            .iter()
            .any(|known| s.eq_ignore_ascii_case(known))
            .then_some(url),
        None => Some(url),
    }
}

/// The warning for a link to `url`, when it is not drawn.
pub(crate) fn url_problem(url: &str) -> Option<String> {
    const SHOWN: usize = 60;
    if safe_url(url).is_some() {
        return None;
    }
    let mut shown: String = crate::flowchart::clean(url).chars().take(SHOWN).collect();
    if url.chars().nth(SHOWN).is_some() {
        shown.push_str("...");
    }
    Some(format!(
        "the link to `{shown}` is not drawn; expected an `http`, `https`, `mailto`, `tel`, or \
         relative URL"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_mail_phone_and_relative_urls_are_drawn() {
        for url in [
            "https://example.com/a?b=c:d#e",
            "HTTP://example.com",
            "mailto:a@example.com",
            "tel:+15551234",
            "//example.com/a",
            "/docs/a.html",
            "index.html#a:b",
            "a/b:c",
            "?q=a:b",
            "#here",
            "google.com",
        ] {
            assert_eq!(safe_url(url), Some(url));
            assert_eq!(url_problem(url), None);
        }
        assert_eq!(safe_url(" https://a \n"), Some("https://a"));
    }

    #[test]
    fn other_urls_are_not() {
        for url in [
            "",
            "  ",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            " javascript:alert(1)",
            "\u{1}javascript:alert(1)",
            "java\nscript:alert(1)",
            "java\tscript:alert(1)",
            "javascript\r:alert(1)",
            "\u{200b}javascript:alert(1)",
            "java%73cript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:x",
            "blob:https://a/b",
            "file:///etc/passwd",
            "notes://do-your-thing/id",
            "https\u{0}://a",
            ":a",
        ] {
            assert_eq!(safe_url(url), None, "{url:?}");
            assert!(url_problem(url).is_some(), "{url:?}");
        }
    }

    #[test]
    fn a_long_url_is_shortened_in_the_warning() {
        let message = url_problem(&format!("data:{}", "x".repeat(5000))).unwrap();
        assert!(message.len() < 200, "{message}");
        assert!(message.contains("xxx...`"), "{message}");
        assert!(!url_problem("a\nb").unwrap().contains('\n'));
    }
}
