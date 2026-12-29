//! SVG export of scenes (DISPLA-9).

use std::collections::HashMap;
use std::fmt::Write;

use super::link::{TARGETS, safe_url};
use super::{Color, Link, Owner, Primitive, Scene, Segment, TextStyle};

const FONT: &str = "trebuchet ms, verdana, arial, sans-serif";

/// Writes `scene` as a standalone SVG document.
pub fn write(scene: &Scene) -> String {
    document(scene, &scene.links, FONT, &|text, _| escape(text))
}

/// [`write()`] with text in the font `family`, falling back to the default fonts. An empty
/// family is [`write()`]. With a loaded font, `family` is
/// [`Font::family`](super::font::Font::family).
pub fn write_in_family(scene: &Scene, family: &str) -> String {
    document(scene, &scene.links, &families(family), &|text, _| {
        escape(text)
    })
}

/// The `font-family` attribute of text in `family`, falling back to the default fonts.
pub(super) fn families(family: &str) -> String {
    // Quoted, so that a name with spaces or commas stays one family. CSS has no escape that
    // every renderer reads, so quotes and backslashes are dropped, and XML allows no control
    // characters.
    let family: String = family
        .chars()
        .filter(|c| !matches!(c, '\'' | '\\') && !c.is_control())
        .collect();
    let family = family.trim();
    if family.is_empty() {
        return FONT.to_owned();
    }
    escape(&format!("'{family}', {FONT}"))
}

/// The document with `links` and text in `font`, a `font-family` attribute; `markup` writes the
/// content of each text element.
pub(super) fn document(
    scene: &Scene,
    links: &[Link],
    font: &str,
    markup: &dyn Fn(&str, TextStyle) -> String,
) -> String {
    let (w, h) = (num(scene.width), num(scene.height));
    // Text keeps its runs of spaces, as layout measured them.
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
         viewBox=\"0 0 {w} {h}\" font-family=\"{font}\" xml:space=\"preserve\""
    );
    let accessible = [
        ("title", &scene.accessible.title),
        ("desc", &scene.accessible.description),
    ];
    // Its text stays readable: `img` would hide it (DISPLA-15).
    if accessible.iter().any(|(_, text)| text.is_some()) {
        out.push_str(" role=\"graphics-document document\"");
    }
    out.push_str(">\n");
    for (tag, text) in accessible {
        if let Some(text) = text {
            let _ = writeln!(out, "<{tag}>{}</{tag}>", escape(text));
        }
    }
    let (body, ids) = body(scene, links, markup);
    if ids.is_empty() {
        out.push_str(&body);
    } else {
        // Ids are prefixed with a hash of the body, so drawings inlined in one HTML page do not
        // take each other's clip paths; equal drawings get equal ids.
        let prefix = format!("sirene-{:08x}-", fnv1a(body.as_bytes()));
        let mut from = 0;
        for at in ids {
            out.push_str(body.get(from..at).unwrap_or_default());
            out.push_str(&prefix);
            from = at;
        }
        out.push_str(body.get(from..).unwrap_or_default());
    }
    out.push_str("</svg>\n");
    out
}

/// A 32-bit FNV-1a hash: stable across platforms and releases.
fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |h: u32, &b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// The SVG elements of `scene`, and the offsets in them where each id starts (clip paths are
/// `clipN`).
fn body(
    scene: &Scene,
    links: &[Link],
    markup: &dyn Fn(&str, TextStyle) -> String,
) -> (String, Vec<usize>) {
    let mut out = match scene.background.a {
        0 => String::new(),
        _ => format!(
            "<rect width=\"100%\" height=\"100%\"{}/>\n",
            paint("fill", scene.background)
        ),
    };
    let mut ids = Vec::new();
    let mut clips = 0usize;
    let mut links: HashMap<Owner, (String, bool)> = links
        .iter()
        .filter_map(|l| Some((l.owner, (link_start(l)?, l.first_run))))
        .collect();
    let mut linked = None;
    for e in &scene.elements {
        if linked.is_some_and(|owner| owner != e.owner) {
            out.push_str("</a>\n");
            linked = None;
        }
        if linked.is_none()
            && let Some((start, once)) = links.get(&e.owner)
        {
            out.push_str(start);
            linked = Some(e.owner);
            if *once {
                links.remove(&e.owner);
            }
        }
        match &e.primitive {
            Primitive::Path {
                segments,
                fill,
                stroke,
                clip,
            } => {
                if let Some(r) = clip {
                    out.push_str("<clipPath id=\"");
                    ids.push(out.len());
                    let _ = writeln!(
                        out,
                        "clip{clips}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" \
                         height=\"{}\"/></clipPath>",
                        num(r.x),
                        num(r.y),
                        num(r.w),
                        num(r.h)
                    );
                }
                out.push_str("<path d=\"");
                out.push_str(&path_data(segments));
                out.push('"');
                if clip.is_some() {
                    out.push_str(" clip-path=\"url(#");
                    ids.push(out.len());
                    let _ = write!(out, "clip{clips})\"");
                    clips += 1;
                }
                match fill {
                    Some(c) => out.push_str(&paint("fill", *c)),
                    None => out.push_str(" fill=\"none\""),
                }
                if let Some(s) = stroke {
                    out.push_str(&paint("stroke", s.color));
                    let _ = write!(out, " stroke-width=\"{}\"", num(s.width));
                    if let Some((d, g)) = s.dash {
                        let _ = write!(out, " stroke-dasharray=\"{} {}\"", num(d), num(g));
                    }
                }
                out.push_str("/>\n");
            }
            Primitive::Text {
                text,
                center,
                size,
                color,
                style,
            } => {
                let weight = if style.bold {
                    " font-weight=\"bold\""
                } else {
                    ""
                };
                let slant = if style.italic {
                    " font-style=\"italic\""
                } else {
                    ""
                };
                let _ = writeln!(
                    out,
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\"{weight}{slant} text-anchor=\"middle\" \
                     dominant-baseline=\"central\"{}>{}</text>",
                    num(center.x),
                    num(center.y),
                    num(*size),
                    paint("fill", *color),
                    markup(text, *style)
                );
            }
        }
    }
    if linked.is_some() {
        out.push_str("</a>\n");
    }
    (out, ids)
}

/// The start tag of a link, with its tooltip, or `None` when its URL is not one to draw
/// (DISPLA-14).
fn link_start(link: &Link) -> Option<String> {
    let mut out = format!("<a href=\"{}\"", escape(safe_url(&link.url)?));
    if let Some(target) = link.target.as_deref().filter(|t| TARGETS.contains(t)) {
        let _ = write!(out, " target=\"{target}\"");
        if target == "_blank" {
            out.push_str(" rel=\"noopener\"");
        }
    }
    out.push('>');
    if let Some(tip) = link.tooltip.as_deref().filter(|t| !t.trim().is_empty()) {
        let _ = write!(out, "<title>{}</title>", escape(tip));
    }
    out.push('\n');
    Some(out)
}

/// A color attribute, with an opacity attribute when it is translucent.
fn paint(attr: &str, c: Color) -> String {
    let mut s = format!(" {attr}=\"#{:02x}{:02x}{:02x}\"", c.r, c.g, c.b);
    if c.a != 255 {
        let _ = write!(s, " {attr}-opacity=\"{}\"", num(f32::from(c.a) / 255.0));
    }
    s
}

fn path_data(segments: &[Segment]) -> String {
    let mut d = Vec::new();
    for s in segments {
        d.push(match *s {
            Segment::Move(p) => format!("M{} {}", num(p.x), num(p.y)),
            Segment::Line(p) => format!("L{} {}", num(p.x), num(p.y)),
            Segment::Arc {
                radii,
                large,
                sweep,
                to,
            } => format!(
                "A{} {} 0 {} {} {} {}",
                num(radii.x),
                num(radii.y),
                u8::from(large),
                u8::from(sweep),
                num(to.x),
                num(to.y)
            ),
            Segment::Cubic { c1, c2, to } => format!(
                "C{} {} {} {} {} {}",
                num(c1.x),
                num(c1.y),
                num(c2.x),
                num(c2.y),
                num(to.x),
                num(to.y)
            ),
            Segment::Close => "Z".to_owned(),
        });
    }
    d.join(" ")
}

/// A number with at most two decimals and no trailing zeros.
fn num(v: f32) -> String {
    // NaN and infinity are not SVG numbers.
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

pub(super) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Characters XML 1.0 does not allow.
            '\t' | '\n' | '\r' => out.push(c),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Element, Owner, Pt, Rect, Scene};

    fn path(clip: Option<Rect>) -> Element {
        Element {
            owner: Owner::Diagram,
            primitive: Primitive::Path {
                segments: vec![
                    Segment::Move(Pt::new(0.0, 0.0)),
                    Segment::Line(Pt::new(9.0, 9.0)),
                ],
                fill: None,
                stroke: None,
                clip,
            },
        }
    }

    fn scene(elements: Vec<Element>) -> Scene {
        Scene::new(10.0, 10.0, Color::rgb(0xffffff), elements)
    }

    /// The id prefix of a drawing with clip paths.
    fn prefix(svg: &str) -> &str {
        let start = svg.find("<clipPath id=\"").expect("a clip path") + 14;
        let end = svg[start..].find("clip").expect("an id") + start;
        &svg[start..end]
    }

    #[test]
    fn clip_adds_a_clip_path_with_unique_ids() {
        let r = Rect::new(1.0, 2.5, 3.0, 4.0);
        let svg = write(&scene(vec![path(Some(r)), path(None), path(Some(r))]));
        let p = prefix(&svg);
        assert!(p.starts_with("sirene-") && p.len() == 16, "{p}");
        assert_eq!(svg.matches("<clipPath").count(), 2);
        assert!(svg.contains(&format!(
            "<clipPath id=\"{p}clip0\"><rect x=\"1\" y=\"2.5\" width=\"3\" height=\"4\"/></clipPath>"
        )));
        assert!(svg.contains(&format!("<clipPath id=\"{p}clip1\">")));
        assert!(svg.contains(&format!("clip-path=\"url(#{p}clip0)\"")));
        assert!(svg.contains(&format!("clip-path=\"url(#{p}clip1)\"")));
        assert_eq!(svg.matches("clip-path=").count(), 2);
    }

    /// Drawings inlined in one HTML page share one id namespace: different drawings get
    /// different ids, equal ones equal ids.
    #[test]
    fn clip_ids_differ_between_drawings() {
        let a = write(&scene(vec![path(Some(Rect::new(1.0, 2.0, 3.0, 4.0)))]));
        let b = write(&scene(vec![path(Some(Rect::new(1.0, 2.0, 3.0, 5.0)))]));
        assert_ne!(prefix(&a), prefix(&b));
        assert_eq!(
            a,
            write(&scene(vec![path(Some(Rect::new(1.0, 2.0, 3.0, 4.0)))]))
        );
        assert_eq!(fnv1a(b""), 0x811c_9dc5);
        assert_eq!(fnv1a(b"a"), 0xe40c_292c);
    }

    /// Runs of spaces are drawn as measured, not collapsed.
    #[test]
    fn text_keeps_its_spaces() {
        let svg = write(&scene(vec![]));
        assert!(
            svg.starts_with("<svg ")
                && svg
                    .lines()
                    .next()
                    .is_some_and(|l| l.ends_with(" xml:space=\"preserve\">")),
            "{svg}"
        );
    }

    #[test]
    fn no_clip_adds_nothing() {
        let svg = write(&scene(vec![path(None)]));
        assert!(!svg.contains("clip"));
        assert!(svg.contains("<path d=\"M0 0 L9 9\" fill=\"none\"/>\n</svg>"));
    }

    #[test]
    fn names_one_quoted_family() {
        let s = scene(vec![]);
        let svg = write_in_family(&s, "  Fira 'Code'\\\u{0} ");
        assert!(
            svg.contains(&format!("font-family=\"'Fira Code', {FONT}\"")),
            "{svg}"
        );
        assert!(write_in_family(&s, "Say \"<hi>\"").contains("'Say &quot;&lt;hi&gt;&quot;'"));
        // Nothing left of the name: the default fonts.
        assert_eq!(write_in_family(&s, " '\u{1} "), write(&s));
    }

    #[test]
    fn xml_safe() {
        assert_eq!(
            escape("a<\u{1}\u{b}\t\u{ffff}>"),
            "a&lt;\u{fffd}\u{fffd}\t\u{fffd}&gt;"
        );
        assert_eq!(num(f32::NAN), "0");
        assert_eq!(num(f32::INFINITY), "0");
        assert_eq!(num(1.50), "1.5");
    }
}
