//! SVG export of scenes (DISPLA-9).

use std::fmt::Write;

use super::{Color, Primitive, Scene, Segment};

const FONT: &str = "trebuchet ms, verdana, arial, sans-serif";

/// Writes `scene` as a standalone SVG document.
pub fn write(scene: &Scene) -> String {
    document(scene, FONT)
}

/// [`write()`] with text in the font `family`, falling back to the default fonts. An empty
/// family is [`write()`].
pub fn write_with_font(scene: &Scene, family: &str) -> String {
    // Quoted, so that a name with spaces or commas stays one family. CSS has no escape that
    // every renderer reads, so quotes and backslashes are dropped, and XML allows no control
    // characters.
    let family: String = family
        .chars()
        .filter(|c| !matches!(c, '\'' | '\\') && !c.is_control())
        .collect();
    let family = family.trim();
    if family.is_empty() {
        return write(scene);
    }
    document(scene, &escape(&format!("'{family}', {FONT}")))
}

fn document(scene: &Scene, font: &str) -> String {
    let (w, h) = (num(scene.width), num(scene.height));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
         viewBox=\"0 0 {w} {h}\" font-family=\"{font}\">\n"
    );
    out.push_str(&format!(
        "<rect width=\"100%\" height=\"100%\"{}/>\n",
        paint("fill", scene.background)
    ));
    let mut clips = 0usize;
    for e in &scene.elements {
        match &e.primitive {
            Primitive::Path {
                segments,
                fill,
                stroke,
                clip,
            } => {
                if let Some(r) = clip {
                    let _ = writeln!(
                        out,
                        "<clipPath id=\"clip{clips}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" \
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
                    let _ = write!(out, " clip-path=\"url(#clip{clips})\"");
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
                    escape(text)
                );
            }
        }
    }
    out.push_str("</svg>\n");
    out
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

fn escape(s: &str) -> String {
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
        Scene {
            width: 10.0,
            height: 10.0,
            background: Color::rgb(0xffffff),
            elements,
        }
    }

    #[test]
    fn clip_adds_a_clip_path_with_unique_ids() {
        let r = Rect::new(1.0, 2.5, 3.0, 4.0);
        let svg = write(&scene(vec![path(Some(r)), path(None), path(Some(r))]));
        assert_eq!(svg.matches("<clipPath").count(), 2);
        assert!(svg.contains(
            "<clipPath id=\"clip0\"><rect x=\"1\" y=\"2.5\" width=\"3\" height=\"4\"/></clipPath>"
        ));
        assert!(svg.contains("<clipPath id=\"clip1\">"));
        assert!(svg.contains("clip-path=\"url(#clip0)\""));
        assert!(svg.contains("clip-path=\"url(#clip1)\""));
        assert_eq!(svg.matches("clip-path=").count(), 2);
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
        let svg = write_with_font(&s, "  Fira 'Code'\\\u{0} ");
        assert!(
            svg.contains(&format!("font-family=\"'Fira Code', {FONT}\"")),
            "{svg}"
        );
        assert!(write_with_font(&s, "Say \"<hi>\"").contains("'Say &quot;&lt;hi&gt;&quot;'"));
        // Nothing left of the name: the default fonts.
        assert_eq!(write_with_font(&s, " '\u{1} "), write(&s));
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
