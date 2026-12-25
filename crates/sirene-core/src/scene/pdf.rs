//! PDF export of scenes: one page the size of the drawing, with paths, text in embedded fonts, and
//! links (DISPLA-16).

use std::collections::HashMap;

use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Rect, Transform};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font as PdfFont, GlyphId, KrillaGlyph, Tag};
use krilla::{Data, Document, SerializeSettings};
use resvg::tiny_skia;
use resvg::usvg::{self, fontdb};

use super::font::Font;
use super::link::safe_url;
use super::png::{self, FontMetrics, Quality};
use super::shapes::flatten;
use super::{Link, Owner, Primitive, Pt, Scene, TextMetrics};
use crate::{Error, Result};

/// The points (1/72 inch) of a scene unit: a CSS pixel, 1/96 inch, as a browser prints it.
pub const POINTS: f32 = 0.75;
/// The largest page side PDF readers open, in points: 200 inches.
pub const MAX_SIDE: f32 = 14_400.0;

/// Draws `scene` as a one-page PDF, with text in the embedded font, which the file has the used
/// part of. Text can be selected and searched. A character the font lacks is drawn as in a PNG
/// ([`png::write()`]).
pub fn write(scene: &Scene) -> Result<Vec<u8>> {
    draw(scene, None, settings())
}

/// [`write()`] with text in `font`. The scene should have been laid out with `font` as its
/// [`TextMetrics`].
pub fn write_with_font(scene: &Scene, font: &Font) -> Result<Vec<u8>> {
    draw(scene, Some(font), settings())
}

fn settings() -> SerializeSettings {
    SerializeSettings {
        // Tags without a structure tree say nothing.
        enable_tagging: false,
        ..SerializeSettings::default()
    }
}

fn draw(scene: &Scene, font: Option<&Font>, settings: SerializeSettings) -> Result<Vec<u8>> {
    let _phase = crate::profile::Phase::start("pdf");
    let tree = png::tree(scene, font, Quality::Fine)?;
    let (w, h) = (scene.width, scene.height);
    let scale = POINTS.min(MAX_SIDE / w.max(h));
    let page = PageSettings::from_wh(w * scale, h * scale)
        .ok_or_else(|| Error::new(format!("cannot make a {w}x{h} page")))?;
    let mut document = Document::new_with(settings);
    let mut metadata = Metadata::new().creator("sirene".to_owned());
    if let Some(title) = &scene.accessible.title {
        metadata = metadata.title(title.clone());
    }
    if let Some(description) = &scene.accessible.description {
        metadata = metadata.description(description.clone());
    }
    document.set_metadata(metadata);

    let mut page = document.start_page_with(page);
    let mut surface = page.surface();
    surface.push_transform(&Transform::from_scale(scale, scale));
    let mut painter = Painter {
        db: tree.fontdb(),
        fonts: HashMap::new(),
    };
    painter.group(tree.root(), &mut surface);
    surface.pop();
    surface.finish();
    let metrics: &dyn TextMetrics = match font {
        Some(font) => font,
        None => &FontMetrics,
    };
    for (link, (lo, hi)) in areas(scene, metrics) {
        let area = [lo.x, lo.y, hi.x, hi.y].map(|v| v * scale);
        let area = Rect::from_ltrb(area[0], area[1], area[2], area[3]);
        if let (Some(url), Some(area)) = (safe_url(&link.url), area) {
            let action = Action::Link(LinkAction::new(ascii_url(url)));
            let area = LinkAnnotation::new(area, Target::Action(action));
            page.add_annotation(Annotation::new_link(area, link.tooltip.clone()));
        }
    }
    page.finish();
    let bytes = document
        .finish()
        .map_err(|e| Error::new(format!("cannot write the PDF: {e}")))?;
    log::debug!("wrote a {w}x{h} drawing as a {} byte PDF", bytes.len());
    Ok(bytes)
}

/// `url` with the characters a PDF's URLs do not have, which are ASCII, as `%XX`.
fn ascii_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for b in url.bytes() {
        if b.is_ascii_graphic() {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The most space between two elements of an item that are in one link's area.
const GAP: f32 = 8.0;

/// Where each link is: around the elements its item owns that the SVG has the link around, those
/// near each other together. The line of an edge and the outline of a cluster with no fill are left
/// out, as the rectangle around them has other items in it.
fn areas<'a>(scene: &'a Scene, metrics: &dyn TextMetrics) -> Vec<(&'a Link, (Pt, Pt))> {
    let mut links: HashMap<Owner, &Link> = scene.links.iter().map(|l| (l.owner, l)).collect();
    let mut out: Vec<(&Link, (Pt, Pt))> = Vec::new();
    if links.is_empty() {
        return out;
    }
    // The owner of the last element, its link, and whether an area of this run is in `out`.
    let mut run: Option<(Owner, &Link, bool)> = None;
    // The first area of each item, which its later text is usually in.
    let mut firsts: HashMap<Owner, usize> = HashMap::new();
    for e in &scene.elements {
        if run.is_none_or(|(owner, ..)| owner != e.owner) {
            run = links.get(&e.owner).map(|&l| (e.owner, l, false));
            if run.is_some_and(|(_, l, _)| l.first_run) {
                links.remove(&e.owner);
            }
        }
        let Some((_, link, started)) = &mut run else {
            continue;
        };
        let points = match &e.primitive {
            Primitive::Path { fill: None, .. } if !matches!(e.owner, Owner::Node(_)) => continue,
            Primitive::Path { segments, .. } => flatten(segments),
            Primitive::Text {
                text,
                center,
                size,
                style,
                ..
            } => {
                let (x, y) = (metrics.styled_width(text, *size, *style) / 2.0, size / 2.0);
                vec![
                    Pt::new(center.x - x, center.y - y),
                    Pt::new(center.x + x, center.y + y),
                ]
            }
        };
        let around = |(lo, hi): (Pt, Pt), p: &Pt| {
            (
                Pt::new(lo.x.min(p.x), lo.y.min(p.y)),
                Pt::new(hi.x.max(p.x), hi.y.max(p.y)),
            )
        };
        let Some(&first) = points.first() else {
            continue;
        };
        let (lo, hi) = points.iter().fold((first, first), around);
        // A lifeline is a line, though its item is a node.
        if hi.x - lo.x < 1.0 || hi.y - lo.y < 1.0 {
            continue;
        }
        let holds = |(a, z): (Pt, Pt), gap: f32| {
            lo.x >= a.x - gap && lo.y >= a.y - gap && hi.x <= z.x + gap && hi.y <= z.y + gap
        };
        let first = *firsts.entry(e.owner).or_insert(out.len());
        if out.get(first).is_some_and(|(_, area)| holds(*area, 0.0)) {
            continue;
        }
        match out.last_mut().filter(|_| *started) {
            Some((_, area))
                if lo.x <= area.1.x + GAP
                    && lo.y <= area.1.y + GAP
                    && hi.x >= area.0.x - GAP
                    && hi.y >= area.0.y - GAP =>
            {
                *area = around(around(*area, &lo), &hi);
            }
            _ => {
                out.push((*link, (lo, hi)));
                *started = true;
            }
        }
    }
    out
}

/// The tags of a variable font's axes, each with the bits of its value.
type Coords = Vec<([u8; 4], u32)>;

/// Draws a parsed drawing, which has only what [`svg::write()`](super::svg::write()) writes:
/// paths and text in plain colors, and clip rectangles.
struct Painter<'a> {
    db: &'a fontdb::Database,
    /// Each font read so far; `None` when the PDF writer cannot read it.
    fonts: HashMap<(fontdb::ID, Coords), Option<Face>>,
}

#[derive(Clone)]
struct Face {
    font: PdfFont,
    /// The advances of the font's glyphs, in ems.
    advances: std::sync::Arc<Vec<f32>>,
}

impl Face {
    fn advance(&self, glyph: u32) -> f32 {
        let at = usize::try_from(glyph).ok();
        at.and_then(|at| self.advances.get(at))
            .copied()
            .unwrap_or_default()
    }
}

impl Painter<'_> {
    fn group(&mut self, group: &usvg::Group, surface: &mut Surface<'_>) {
        let clip = group.clip_path().and_then(|clip| {
            clip.root().children().iter().find_map(|n| match n {
                usvg::Node::Path(p) => path(p.data()),
                _ => None,
            })
        });
        if let Some(clip) = &clip {
            surface.push_clip_path(clip, &FillRule::NonZero);
        }
        for node in group.children() {
            match node {
                usvg::Node::Group(g) => self.group(g, surface),
                usvg::Node::Path(p) => draw_path(p, surface),
                usvg::Node::Text(t) => self.text(t, surface),
                usvg::Node::Image(_) => {}
            }
        }
        if clip.is_some() {
            surface.pop();
        }
    }

    fn text(&mut self, text: &usvg::Text, surface: &mut Surface<'_>) {
        let runs: Option<Vec<Run>> = (text.layouted().iter())
            .flat_map(|span| runs(span).into_iter().map(move |run| (span, run)))
            .map(|(span, glyphs)| self.run(span, glyphs))
            .collect();
        let Some(runs) = runs else {
            // Drawn, though not as text.
            self.group(text.flattened(), surface);
            return;
        };
        for run in runs {
            surface.set_stroke(None);
            surface.set_fill(run.fill);
            let Run { face, size, .. } = run;
            surface.draw_glyphs(run.start, &run.glyphs, face.font, &run.text, size, false);
        }
    }

    /// A run of glyphs in one font, or `None` when the PDF writer cannot read the font.
    fn run(
        &mut self,
        span: &usvg::layout::Span,
        glyphs: &[usvg::layout::PositionedGlyph],
    ) -> Option<Run> {
        let first = glyphs.first()?;
        let size = first.font_size();
        let face = self.face(first.font, &span.variations)?;
        let place = |g: &usvg::layout::PositionedGlyph| {
            let at = g.transform();
            (at.tx, at.ty)
        };
        let (x0, y0) = place(first);
        let mut text = String::new();
        let mut out = Vec::with_capacity(glyphs.len());
        for (i, g) in glyphs.iter().enumerate() {
            let (x, y) = place(g);
            let advance = match glyphs.get(i + 1) {
                Some(next) => (place(next).0 - x) / size,
                None => face.advance(g.id.0),
            };
            let from = text.len();
            text.push_str(&g.text);
            let id = GlyphId::new(g.id.0);
            let range = from..text.len();
            out.push(KrillaGlyph::new(
                id,
                advance,
                0.0,
                (y0 - y) / size,
                0.0,
                range,
                None,
            ));
        }
        // Only one of the glyphs that a character is drawn with has it: the others go with it.
        for i in (1..out.len()).rev() {
            if out[i - 1].text_range.is_empty() {
                out[i - 1].text_range = out[i].text_range.clone();
            }
        }
        for i in 1..out.len() {
            if out[i].text_range.is_empty() {
                out[i].text_range = out[i - 1].text_range.clone();
            }
        }
        Some(Run {
            face,
            size,
            fill: span.fill.as_ref().and_then(fill),
            start: Point::from_xy(x0, y0),
            glyphs: out,
            text,
        })
    }

    fn face(&mut self, id: fontdb::ID, variations: &[usvg::FontVariation]) -> Option<Face> {
        let coords: Coords = (variations.iter())
            .map(|v| (v.tag, v.value.to_bits()))
            .collect();
        let db = self.db;
        self.fonts
            .entry((id, coords))
            .or_insert_with_key(|(id, coords)| read_font(db, *id, coords))
            .clone()
    }
}

/// Glyphs of one span in one font and size, with the text they draw.
struct Run {
    face: Face,
    size: f32,
    fill: Option<Fill>,
    start: Point,
    glyphs: Vec<KrillaGlyph>,
    text: String,
}

/// The glyphs of `span` by font and size, without those that only choose a font
/// ([`Fonts::markup`](super::fallback::Fonts::markup)).
fn runs(span: &usvg::layout::Span) -> Vec<&[usvg::layout::PositionedGlyph]> {
    if !span.visible {
        return Vec::new();
    }
    (span.positioned_glyphs)
        .chunk_by(|a, b| {
            a.font == b.font && a.font_size() == b.font_size() && is_joiner(a) == is_joiner(b)
        })
        .filter(|run| !is_joiner(&run[0]))
        .collect()
}

fn is_joiner(glyph: &usvg::layout::PositionedGlyph) -> bool {
    glyph.text == "\u{2060}"
}

fn read_font(db: &fontdb::Database, id: fontdb::ID, coords: &[([u8; 4], u32)]) -> Option<Face> {
    let info = db.face(id)?;
    let data = match &info.source {
        fontdb::Source::Binary(data) => Data::from(data.clone()),
        _ => Data::from(db.with_face_data(id, |data, _| data.to_vec())?),
    };
    let advances = db.with_face_data(id, |data, index| {
        let face = ttf_parser::Face::parse(data, index).ok()?;
        let em = f32::from(face.units_per_em());
        let advance = |g| face.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0);
        Some(
            (0..face.number_of_glyphs())
                .map(|g| f32::from(advance(g)) / em)
                .collect(),
        )
    })??;
    let coords: Vec<(Tag, f32)> = (coords.iter())
        .map(|(tag, value)| (Tag::new(tag), f32::from_bits(*value)))
        .collect();
    let Some(font) = PdfFont::new_variable(data, info.index, &coords) else {
        log::warn!(
            "cannot embed the font {}; drawing outlines",
            info.post_script_name
        );
        return None;
    };
    Some(Face {
        font,
        advances: std::sync::Arc::new(advances),
    })
}

fn draw_path(p: &usvg::Path, surface: &mut Surface<'_>) {
    if !p.is_visible() {
        return;
    }
    let (Some(data), fill, stroke) = (
        path(p.data()),
        p.fill().and_then(fill),
        p.stroke().and_then(stroke),
    ) else {
        return;
    };
    if fill.is_none() && stroke.is_none() {
        return;
    }
    surface.set_fill(fill);
    surface.set_stroke(stroke);
    surface.draw_path(&data);
}

fn path(data: &tiny_skia::Path) -> Option<Path> {
    let mut out = PathBuilder::new();
    for s in data.segments() {
        match s {
            tiny_skia::PathSegment::MoveTo(p) => out.move_to(p.x, p.y),
            tiny_skia::PathSegment::LineTo(p) => out.line_to(p.x, p.y),
            tiny_skia::PathSegment::QuadTo(a, p) => out.quad_to(a.x, a.y, p.x, p.y),
            tiny_skia::PathSegment::CubicTo(a, b, p) => {
                out.cubic_to(a.x, a.y, b.x, b.y, p.x, p.y);
            }
            tiny_skia::PathSegment::Close => out.close(),
        }
    }
    out.finish()
}

fn color(paint: &usvg::Paint) -> Option<rgb::Color> {
    match paint {
        usvg::Paint::Color(c) => Some(rgb::Color::new(c.red, c.green, c.blue)),
        _ => None,
    }
}

fn fill(f: &usvg::Fill) -> Option<Fill> {
    Some(Fill {
        paint: color(f.paint())?.into(),
        opacity: NormalizedF32::new(f.opacity().get())?,
        rule: match f.rule() {
            usvg::FillRule::NonZero => FillRule::NonZero,
            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
        },
    })
}

fn stroke(s: &usvg::Stroke) -> Option<Stroke> {
    Some(Stroke {
        paint: color(s.paint())?.into(),
        width: s.width().get(),
        miter_limit: s.miterlimit().get(),
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        opacity: NormalizedF32::new(s.opacity().get())?,
        dash: s.dasharray().map(|array| StrokeDash {
            array: array.to_vec(),
            offset: s.dashoffset(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{self, Lang};
    use crate::scene::{Color, Theme};

    /// `scene` as a PDF whose streams are plain text.
    fn plain(scene: &Scene) -> String {
        let settings = SerializeSettings {
            pretty: true,
            compress_content_streams: false,
            ascii_compatible: true,
            ..settings()
        };
        let pdf = draw(scene, None, settings).unwrap();
        String::from_utf8_lossy(&pdf).into_owned()
    }

    fn scene(src: &str) -> Scene {
        let lowered = diagram::lower_as(src, Some(Lang::Mermaid));
        lowered.scene(&FontMetrics, &Theme::LIGHT).unwrap()
    }

    /// The numbers of the array after each `key` in `pdf`.
    fn arrays(pdf: &str, key: &str) -> Vec<Vec<f32>> {
        (pdf.split(key).skip(1))
            .map(|after| {
                let (_, list) = after.split_once('[').unwrap();
                let (list, _) = list.split_once(']').unwrap();
                (list.split_whitespace().map(|n| n.parse().unwrap())).collect()
            })
            .collect()
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn one_page_the_size_of_the_drawing() {
        let scene = scene("flowchart LR\nA --> B\n");
        let pdf = plain(&scene);
        assert!(pdf.starts_with("%PDF-1."), "{pdf}");
        assert!(pdf.contains("/Count 1\n"), "{pdf}");
        let page = &arrays(&pdf, "/MediaBox")[0];
        assert!(near(page[2] - page[0], scene.width * POINTS), "{page:?}");
        assert!(near(page[3] - page[1], scene.height * POINTS), "{page:?}");
    }

    #[test]
    fn a_page_is_at_most_200_inches() {
        let scene = Scene::new(MAX_SIDE * 4.0, MAX_SIDE, Color::rgb(0xff_ff_ff), Vec::new());
        let pdf = plain(&scene);
        let page = &arrays(&pdf, "/MediaBox")[0];
        assert!(near(page[2], MAX_SIDE), "{page:?}");
        assert!(near(page[3], MAX_SIDE / 4.0), "{page:?}");
    }

    /// Text is glyphs of the embedded font with the characters they stand for, not outlines.
    #[test]
    fn text_is_text() {
        let pdf = plain(&scene("flowchart\nA[Xyz]\n"));
        assert!(pdf.contains("/FontFile"), "{pdf}");
        for c in ["<0058>", "<0079>", "<007A>"] {
            assert!(pdf.contains(c), "{c} in {pdf}");
        }
        assert_eq!(pdf.matches("BT\n").count(), 1, "{pdf}");
    }

    #[test]
    fn links() {
        let scene = scene(
            "flowchart LR\nA[Docs] --> B --> C\n\
             click A \"https://example.com/a b?q=\u{e9}\" \"The docs\"\n\
             click B \"javascript:alert(1)\"\n",
        );
        let pdf = plain(&scene);
        assert!(
            pdf.contains("/URI (https://example.com/a%20b?q=%C3%A9)"),
            "{pdf}"
        );
        assert!(pdf.contains("(The docs)"), "{pdf}");
        assert!(!pdf.contains("javascript"), "{pdf}");
        // PDF pages count up from the bottom.
        let rects = arrays(&pdf, "/Rect");
        let (lo, hi) = scene.bounds(scene.links[0].owner).unwrap();
        let bottom = scene.height;
        let want = [lo.x, bottom - hi.y, hi.x, bottom - lo.y].map(|v| v * POINTS);
        assert_eq!(rects.len(), 1);
        assert!(
            rects[0].iter().zip(want).all(|(a, b)| near(*a, b)),
            "{rects:?} {want:?}"
        );
    }

    #[test]
    fn urls_are_ascii() {
        assert_eq!(ascii_url("https://a.b/%20#c"), "https://a.b/%20#c");
        assert_eq!(ascii_url("/a b\u{e9}"), "/a%20b%C3%A9");
    }

    #[test]
    fn title_and_description() {
        let pdf = plain(&scene("pie\naccTitle: Pets\naccDescr: By kind\n\"a\": 1\n"));
        assert!(pdf.contains("/Title (Pets)"), "{pdf}");
        assert!(pdf.contains("/Subject (By kind)"), "{pdf}");
        assert!(!plain(&scene("pie\n\"a\": 1\n")).contains("/Title"));
    }

    /// A transparent background is left out, and a translucent color keeps its alpha.
    #[test]
    fn colors() {
        let src = "flowchart\nA\nstyle A fill:#ff000080,stroke:none,color:#00f\n";
        let lowered = diagram::lower_as(src, Some(Lang::Mermaid));
        let page = |theme: &Theme| plain(&lowered.scene(&FontMetrics, theme).unwrap());
        let white = page(&Theme::LIGHT);
        let clear = page(&Theme::LIGHT.with_page(Color::rgb(0).with_alpha(0)));
        assert_eq!(
            white.matches("\nf\n").count(),
            clear.matches("\nf\n").count() + 1,
            "{white}\n{clear}"
        );
        assert!(clear.contains("1 0 0 rg"), "{clear}");
        assert!(clear.contains("0 0 1 rg"), "{clear}");
        assert!(clear.contains("/ca 0.5"), "{clear}");
    }

    #[test]
    fn the_same_drawing_is_the_same_file() {
        let scene = scene("sequenceDiagram\nA->>B: hi \u{2713}\n");
        assert_eq!(write(&scene).unwrap(), write(&scene).unwrap());
    }

    #[test]
    fn nothing_to_draw_is_an_error() {
        assert!(write(&Scene::new(0.0, 0.0, Color::rgb(0), Vec::new())).is_err());
    }
}
