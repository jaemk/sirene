//! Open Packaging Conventions: part names, relationships, and XML parts (VISIO-2, VISIO-3).

use std::collections::HashMap;

use super::limits;
use super::zip::safe_name;
use crate::{Error, Result};

/// One relationship of a part: its id, its type URI, and the target part's name inside the
/// package (absolute, no leading slash).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rel {
    pub id: String,
    pub ty: String,
    pub target: String,
}

impl Rel {
    /// Whether the type URI ends in `/suffix` (e.g. `document`, `pages`, `theme`).
    pub(crate) fn is(&self, suffix: &str) -> bool {
        self.ty
            .rsplit('/')
            .next()
            .is_some_and(|last| last.eq_ignore_ascii_case(suffix))
    }
}

/// The name of the relationships part of `part`: `a/b.xml` has `a/_rels/b.xml.rels`, and the
/// package itself (an empty name) `_rels/.rels`.
pub(crate) fn rels_name(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None if part.is_empty() => "_rels/.rels".to_owned(),
        None => format!("_rels/{part}.rels"),
    }
}

/// The part `target` names, relative to the directory of the part `base`; an absolute target
/// (`/x/y`) is from the package root. `None` when the name leaves the package or is unsafe.
pub(crate) fn resolve(base: &str, target: &str) -> Option<String> {
    let target = target.split(['#', '?']).next().unwrap_or(target);
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        let dir = base.rsplit_once('/').map_or("", |(d, _)| d);
        dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    let name = parts.join("/");
    safe_name(&name).then_some(name)
}

/// The relationships in the XML of `base`'s relationships part. External targets are ignored
/// (VISIO-2), as are targets that leave the package.
pub(crate) fn parse_rels(base: &str, xml: &str) -> Result<Vec<Rel>> {
    let doc = parse_xml(xml, &rels_name(base))?;
    let mut rels = Vec::new();
    for node in doc.descendants().filter(|n| n.has_tag_name("Relationship")) {
        if node
            .attribute("TargetMode")
            .is_some_and(|m| m.eq_ignore_ascii_case("external"))
        {
            continue;
        }
        let (Some(id), Some(ty), Some(target)) = (
            node.attribute("Id"),
            node.attribute("Type"),
            node.attribute("Target"),
        ) else {
            continue;
        };
        if let Some(target) = resolve(base, target) {
            rels.push(Rel {
                id: id.to_owned(),
                ty: ty.to_owned(),
                target,
            });
        }
    }
    Ok(rels)
}

/// The index of the first `byte` in `b` at or after `from`.
fn find_byte(b: &[u8], from: usize, byte: u8) -> Option<usize> {
    Some(b.get(from..)?.iter().position(|&c| c == byte)? + from)
}

/// The index just past the first `pat` in `b` at or after `from`.
fn skip_past(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    let at = b.get(from..)?.windows(pat.len()).position(|w| w == pat)?;
    Some(from + at + pat.len())
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// The index of the first byte of `b` at or after `j` that is not white space.
fn skip_space(b: &[u8], mut j: usize) -> usize {
    while b.get(j).copied().is_some_and(is_space) {
        j += 1;
    }
    j
}

/// Takes the declarations from `mark` on out of scope.
fn undeclare<'t>(declared: &mut Vec<&'t [u8]>, scope: &mut HashMap<&'t [u8], usize>, mark: usize) {
    for p in declared.drain(mark..) {
        if let Some(n) = scope.get_mut(p) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                scope.remove(p);
            }
        }
    }
}

/// A byte scan of an XML part that bounds element depth, attributes per element, and namespace
/// declarations before roxmltree parses it: roxmltree's namespace resolution and duplicate
/// attribute checks are superlinear (VISIO-13). Comments, CDATA, processing instructions, and
/// quoted attribute values are skipped. Markup the scan does not follow (a DOCTYPE, a malformed
/// tag) ends it with `Ok`, and roxmltree reports the error; on well-formed XML the depth counted
/// is roxmltree's, so the depth check never refuses a part the tree walk would accept.
fn prescan(text: &str, part: &str) -> Result<()> {
    let b = text.as_bytes();
    // Per open element, the length of `declared` before its own declarations.
    let mut open: Vec<usize> = Vec::new();
    let mut declared: Vec<&[u8]> = Vec::new();
    // Namespace prefixes in scope ("" is the default namespace), with how many open elements
    // declare each.
    let mut scope: HashMap<&[u8], usize> = HashMap::new();
    let mut bindings = 0usize;
    let mut i = 0;
    while let Some(lt) = find_byte(b, i, b'<') {
        let rest = b.get(lt + 1..).unwrap_or_default();
        let skip: Option<(usize, &[u8])> = if rest.starts_with(b"!--") {
            Some((4, b"-->"))
        } else if rest.starts_with(b"![CDATA[") {
            Some((9, b"]]>"))
        } else if rest.starts_with(b"?") {
            Some((2, b"?>"))
        } else {
            None
        };
        if let Some((open_len, end)) = skip {
            match skip_past(b, lt + open_len, end) {
                Some(next) => i = next,
                None => return Ok(()),
            }
            continue;
        }
        if rest.starts_with(b"!") {
            // A DOCTYPE, which roxmltree refuses.
            return Ok(());
        }
        if rest.starts_with(b"/") {
            let (Some(gt), Some(mark)) = (find_byte(b, lt, b'>'), open.pop()) else {
                return Ok(());
            };
            undeclare(&mut declared, &mut scope, mark);
            i = gt + 1;
            continue;
        }
        // A start tag: its name, then attributes up to `>` or `/>`.
        let mut j = lt + 1;
        while b
            .get(j)
            .is_some_and(|&c| !is_space(c) && c != b'/' && c != b'>')
        {
            j += 1;
        }
        if j == lt + 1 {
            return Ok(());
        }
        if open.len() + 1 > limits::MAX_XML_DEPTH {
            return Err(Error::new(format!(
                "{part}: elements nest deeper than {}",
                limits::MAX_XML_DEPTH
            )));
        }
        let mark = declared.len();
        let mut attributes = 0usize;
        let self_closing = loop {
            j = skip_space(b, j);
            match b.get(j) {
                None => return Ok(()),
                Some(b'>') => {
                    j += 1;
                    break false;
                }
                Some(b'/') if b.get(j + 1) == Some(&b'>') => {
                    j += 2;
                    break true;
                }
                Some(b'/') => return Ok(()),
                Some(_) => {}
            }
            let name_start = j;
            while b
                .get(j)
                .is_some_and(|&c| !is_space(c) && !matches!(c, b'=' | b'/' | b'>'))
            {
                j += 1;
            }
            let name = b.get(name_start..j).unwrap_or_default();
            j = skip_space(b, j);
            if name.is_empty() || b.get(j) != Some(&b'=') {
                return Ok(());
            }
            j = skip_space(b, j + 1);
            let Some(&quote) = b.get(j).filter(|&&q| q == b'"' || q == b'\'') else {
                return Ok(());
            };
            let Some(close) = find_byte(b, j + 1, quote) else {
                return Ok(());
            };
            j = close + 1;
            attributes += 1;
            if attributes > limits::MAX_XML_ATTRIBUTES {
                return Err(Error::new(format!(
                    "{part}: an element has more than {} attributes",
                    limits::MAX_XML_ATTRIBUTES
                )));
            }
            let prefix = if name == b"xmlns" {
                Some(b"".as_slice())
            } else {
                name.strip_prefix(b"xmlns:")
            };
            if let Some(p) = prefix {
                declared.push(p);
                *scope.entry(p).or_insert(0) += 1;
            }
        };
        if declared.len() > mark {
            // roxmltree copies every namespace in scope into an element that declares one.
            if scope.len() > limits::MAX_XML_NAMESPACES {
                return Err(Error::new(format!(
                    "{part}: an element has more than {} namespaces in scope",
                    limits::MAX_XML_NAMESPACES
                )));
            }
            bindings += scope.len();
            if bindings > limits::MAX_XML_NAMESPACE_BINDINGS {
                return Err(Error::new(format!(
                    "{part}: the elements that declare namespaces have more than {} in scope in all",
                    limits::MAX_XML_NAMESPACE_BINDINGS
                )));
            }
        }
        if self_closing {
            undeclare(&mut declared, &mut scope, mark);
        } else {
            open.push(mark);
        }
        i = j;
    }
    Ok(())
}

/// Parses an XML part with DTDs refused and the node, depth, attribute, and namespace limits
/// applied (VISIO-13).
pub(crate) fn parse_xml<'a>(text: &'a str, part: &str) -> Result<roxmltree::Document<'a>> {
    if text.len() > limits::MAX_XML {
        return Err(Error::new(format!("{part}: over 16 MiB")));
    }
    prescan(text, part)?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: limits::MAX_XML_NODES,
        ..roxmltree::ParsingOptions::default()
    };
    let doc = roxmltree::Document::parse_with_options(text, options).map_err(|e| {
        let what = match e {
            roxmltree::Error::DtdDetected => "a DOCTYPE is not allowed".to_owned(),
            roxmltree::Error::NodesLimitReached => "too many nodes".to_owned(),
            other => other.to_string(),
        };
        Error::new(format!("{part}: {what}"))
    })?;
    let mut depth = vec![0usize; doc.descendants().count() + 1];
    for node in doc.descendants() {
        let d = node
            .parent()
            .and_then(|p| depth.get(p.id().get_usize()).copied())
            .map_or(0, |d| d + 1);
        if d > limits::MAX_XML_DEPTH {
            return Err(Error::new(format!(
                "{part}: elements nest deeper than {}",
                limits::MAX_XML_DEPTH
            )));
        }
        if let Some(slot) = depth.get_mut(node.id().get_usize()) {
            *slot = d;
        }
    }
    Ok(doc)
}

/// Decodes a part's bytes as UTF-8 (a leading BOM is dropped).
pub(crate) fn text<'a>(bytes: &'a [u8], part: &str) -> Result<&'a str> {
    let s =
        std::str::from_utf8(bytes).map_err(|_| Error::new(format!("{part}: not UTF-8 text")))?;
    Ok(s.strip_prefix('\u{feff}').unwrap_or(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rels_names() {
        assert_eq!(rels_name(""), "_rels/.rels");
        assert_eq!(
            rels_name("visio/document.xml"),
            "visio/_rels/document.xml.rels"
        );
        assert_eq!(rels_name("a.xml"), "_rels/a.xml.rels");
    }

    #[test]
    fn resolving() {
        assert_eq!(
            resolve("visio/document.xml", "pages/pages.xml").as_deref(),
            Some("visio/pages/pages.xml")
        );
        assert_eq!(
            resolve("visio/pages/pages.xml", "../masters/m.xml").as_deref(),
            Some("visio/masters/m.xml")
        );
        assert_eq!(
            resolve("visio/document.xml", "/docProps/app.xml").as_deref(),
            Some("docProps/app.xml")
        );
        assert_eq!(
            resolve("", "visio/document.xml").as_deref(),
            Some("visio/document.xml")
        );
        assert_eq!(resolve("a.xml", "../../etc/passwd"), None);
        assert_eq!(resolve("visio/document.xml", "../../x"), None);
        assert_eq!(resolve("a/b.xml", "c.xml#frag").as_deref(), Some("a/c.xml"));
        assert_eq!(resolve("a/b.xml", "C:\\x"), None);
    }

    #[test]
    fn rels_skip_external() {
        let xml = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
            <Relationship Id="rId1" Type="http://x/pages" Target="pages/pages.xml"/>
            <Relationship Id="rId2" Type="http://x/hyperlink" Target="http://evil.example/" TargetMode="External"/>
            <Relationship Id="rId3" Type="http://x/theme" Target="../../outside.xml"/>
        </Relationships>"#;
        let rels = parse_rels("visio/document.xml", xml).unwrap();
        assert_eq!(rels.len(), 1);
        assert_eq!(rels[0].target, "visio/pages/pages.xml");
        assert!(rels[0].is("pages"));
        assert!(!rels[0].is("theme"));
    }

    #[test]
    fn doctype_is_refused() {
        let e = parse_xml("<!DOCTYPE a [<!ENTITY x \"y\">]><a>&x;</a>", "p.xml").unwrap_err();
        assert!(e.report().contains("DOCTYPE"), "{}", e.report());
    }

    #[test]
    fn depth_is_bounded() {
        let deep = format!("{}{}", "<a>".repeat(300), "</a>".repeat(300));
        let e = parse_xml(&deep, "p.xml").unwrap_err();
        assert!(e.report().contains("nest deeper"), "{}", e.report());
        let ok = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
        assert!(parse_xml(&ok, "p.xml").is_ok());
    }

    fn nested(open: &str, depth: usize, inner: &str) -> String {
        format!("{}{inner}{}", open.repeat(depth), "</a>".repeat(depth))
    }

    #[test]
    fn deep_namespace_declarations_fail_before_roxmltree_parses() {
        // The reviewer's part: each level declares a new prefix, which roxmltree resolves in
        // cubic time. The byte scan refuses it alone, at the 65th prefix.
        let deep: String = (0..2000)
            .map(|i| format!(r#"<a xmlns:p{i}="u">"#))
            .chain(std::iter::repeat_n("</a>".to_owned(), 2000))
            .collect();
        let e = prescan(&deep, "p.xml").unwrap_err();
        assert!(e.report().contains("namespaces in scope"), "{}", e.report());
        // Redeclaring one prefix at every level is refused by depth alone.
        let deep = nested(r#"<a xmlns:p="u">"#, 2000, "");
        let e = prescan(&deep, "p.xml").unwrap_err();
        assert!(e.report().contains("nest deeper"), "{}", e.report());
    }

    #[test]
    fn the_depth_scan_counts_what_the_tree_walk_counts() {
        let max = limits::MAX_XML_DEPTH;
        for inner in ["", "<a/>", "<a />"] {
            let depth = if inner.is_empty() { max } else { max - 1 };
            let ok = nested("<a>", depth, inner);
            assert!(prescan(&ok, "p.xml").is_ok(), "{inner}");
            assert!(parse_xml(&ok, "p.xml").is_ok(), "{inner}");
            let deep = nested("<a>", depth + 1, inner);
            let e = prescan(&deep, "p.xml").unwrap_err();
            assert!(e.report().contains("nest deeper"), "{}", e.report());
        }
        // Markup that holds `<` or `/>` but is not an element does not nest; the element
        // after it, one level in, is at the limit.
        let tricky = r#"<a x="a>b" y='/>' z = "'"><!-- <a><a> --><![CDATA[<a></a><a>]]><?pi <a> ?>> text<a/></a>"#;
        let ok = nested("<a>", max - 2, tricky);
        assert!(prescan(&ok, "p.xml").is_ok());
        assert!(parse_xml(&ok, "p.xml").is_ok());
        let e = prescan(&nested("<a>", max - 1, tricky), "p.xml").unwrap_err();
        assert!(e.report().contains("nest deeper"), "{}", e.report());
        // A prolog, attributes split over lines, and an end tag with space.
        let body = nested("<a\n b = 'v'\tc=\"w\" >", max - 1, "<b/>").replacen("</a>", "</a >", 1);
        let ok = format!("<?xml version=\"1.0\"?>\n<!-- c -->{body}");
        assert!(prescan(&ok, "p.xml").is_ok());
        assert!(parse_xml(&ok, "p.xml").is_ok());
    }

    #[test]
    fn markup_the_scan_does_not_follow_is_left_to_roxmltree() {
        for bad in [
            "<a b=c></a>",
            "<a b></a>",
            "<a",
            "<a b=\"c></a>",
            "</a>",
            "< a/>",
            "<a/ >",
        ] {
            assert!(prescan(bad, "p.xml").is_ok(), "{bad}");
            assert!(parse_xml(bad, "p.xml").is_err(), "{bad}");
        }
    }

    #[test]
    fn attributes_per_element_are_bounded() {
        let attrs = |n: usize| -> String { (0..n).map(|i| format!(" a{i}=\"\"")).collect() };
        let ok = format!("<a{}/>", attrs(limits::MAX_XML_ATTRIBUTES));
        assert!(parse_xml(&ok, "p.xml").is_ok());
        let many = format!("<a{}/>", attrs(limits::MAX_XML_ATTRIBUTES + 1));
        let e = parse_xml(&many, "p.xml").unwrap_err();
        assert!(e.report().contains("attributes"), "{}", e.report());
    }

    #[test]
    fn namespaces_in_scope_are_bounded() {
        let decls = |n: usize| -> String { (0..n).map(|i| format!(" xmlns:p{i}=\"u\"")).collect() };
        let max = limits::MAX_XML_NAMESPACES;
        let ok = format!("<a{}><b xmlns=\"v\"/></a>", decls(max - 1));
        assert!(parse_xml(&ok, "p.xml").is_ok());
        let many = format!("<a{}><b xmlns=\"v\"/></a>", decls(max));
        let e = parse_xml(&many, "p.xml").unwrap_err();
        assert!(e.report().contains("namespaces in scope"), "{}", e.report());
        // Declaring the same prefix again at every level keeps one in scope.
        let redeclared = nested(r#"<a xmlns="u" xmlns:r="v">"#, limits::MAX_XML_DEPTH, "");
        assert!(parse_xml(&redeclared, "p.xml").is_ok());
    }

    #[test]
    fn namespace_bindings_per_part_are_bounded() {
        // A root with 60 namespaces and children that each declare one more: 61 bindings each.
        let root = format!(
            "<a{}>",
            (0..60)
                .map(|i| format!(" xmlns:p{i}=\"u\""))
                .collect::<String>()
        );
        let part =
            |children: usize| format!("{root}{}</a>", r#"<b xmlns:q="u"/>"#.repeat(children));
        let fits = (limits::MAX_XML_NAMESPACE_BINDINGS - 60) / 61;
        assert!(prescan(&part(fits), "p.xml").is_ok());
        let e = prescan(&part(fits + 1), "p.xml").unwrap_err();
        assert!(e.report().contains("in scope in all"), "{}", e.report());
    }
}
