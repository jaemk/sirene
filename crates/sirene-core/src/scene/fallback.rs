//! The font of each character a PNG's text font lacks (DISPLA-11): another embedded font, or for
//! Chinese, Japanese, Korean, Hebrew, emoji, and the rest that no embedded font covers, an
//! installed one. Installed fonts are read only for a drawing that has such a character, which
//! would otherwise be an empty box.
//!
//! usvg's own fallback redraws the whole text in the first font that has all of it, and leaves
//! boxes when two fonts make different glyph counts, so each run names its font instead.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use resvg::usvg::fontdb::{self, Database, FaceInfo};
use resvg::usvg::{FontFamily, FontResolver};
use unicode_width::UnicodeWidthChar;

use super::font::Font;
use super::svg::escape;
use super::{Primitive, Scene, TextStyle};

/// The family name of a run in a fallback font is this and the font's place in `Fonts::faces`.
const RUN: &str = "sirene-run-";

/// The fonts that draw a scene's text.
pub(super) struct Fonts {
    pub(super) db: Arc<Database>,
    faces: Vec<fontdb::ID>,
    /// The place in `faces` of each character that the text's own font lacks, by bold and italic.
    of: HashMap<(bool, bool, char), usize>,
    /// The characters no font draws.
    missing: BTreeSet<char>,
}

/// Characters by bold and italic.
type ByStyle = BTreeMap<(bool, bool), BTreeSet<char>>;

impl Fonts {
    /// The fonts for `scene`, whose text is in `font` or else in the embedded font.
    pub(super) fn new(scene: &Scene, font: Option<&Font>) -> Fonts {
        let own = font.map_or_else(super::png::fonts, Font::db);
        let family = [fontdb::Family::Name(
            font.map_or(super::png::FAMILY, Font::family),
        )];
        let mut texts = ByStyle::new();
        for e in &scene.elements {
            if let Primitive::Text { text, style, .. } = &e.primitive {
                // The embedded font has all of ASCII.
                if font.is_none() && text.is_ascii() {
                    continue;
                }
                texts
                    .entry((style.bold, style.italic))
                    .or_default()
                    .extend(text.chars().filter(|c| !invisible(*c)));
            }
        }
        let mut fonts = Fonts {
            db: own.clone(),
            faces: Vec::new(),
            of: HashMap::new(),
            missing: BTreeSet::new(),
        };
        let mut left = ByStyle::new();
        for ((bold, italic), mut chars) in texts {
            let style = TextStyle { bold, italic };
            let base = own.query(&query(&family, style));
            // The text's own face, then the embedded faces, those in this style first.
            let mut faces: Vec<&FaceInfo> = own.faces().collect();
            faces.sort_by_key(|f| {
                let is_bold = f.weight == fontdb::Weight::BOLD;
                let is_italic = f.style == fontdb::Style::Italic;
                (Some(f.id) != base, is_bold != bold, is_italic != italic)
            });
            for face in faces {
                if chars.is_empty() {
                    break;
                }
                let drawn = covered(&own, face, &chars);
                chars.retain(|c| !drawn.contains(c));
                if Some(face.id) != base {
                    fonts.assign(style, face.id, drawn);
                }
            }
            if !chars.is_empty() {
                left.insert((bold, italic), chars);
            }
        }
        if !left.is_empty() {
            fonts.install(left);
        }
        fonts
    }

    /// Finds installed fonts for the characters no embedded font has.
    fn install(&mut self, left: ByStyle) {
        let picked = pick(&left.values().flatten().copied().collect());
        let system = super::font::system();
        let mut db = (*self.db).clone();
        let mut ids: HashMap<fontdb::ID, fontdb::ID> = HashMap::new();
        for ((bold, italic), chars) in left {
            for c in chars {
                let face = picked.get(&c).copied().flatten();
                let Some(face) = face.and_then(|id| system.face(id)) else {
                    self.missing.insert(c);
                    continue;
                };
                let id = *ids
                    .entry(face.id)
                    .or_insert_with(|| db.push_face_info(face.clone()));
                self.assign(TextStyle { bold, italic }, id, BTreeSet::from([c]));
            }
        }
        self.db = Arc::new(db);
    }

    fn assign(&mut self, style: TextStyle, face: fontdb::ID, chars: BTreeSet<char>) {
        if chars.is_empty() {
            return;
        }
        let known = self.faces.iter().position(|f| *f == face);
        let at = known.unwrap_or_else(|| {
            self.faces.push(face);
            self.faces.len() - 1
        });
        for c in chars {
            self.of.insert((style.bold, style.italic, c), at);
        }
    }

    /// `text` as SVG, with each run in a fallback font in a `tspan` naming it.
    pub(super) fn markup(&self, text: &str, style: TextStyle) -> String {
        if self.of.is_empty() {
            return escape(text);
        }
        let mut out = String::new();
        // usvg shapes the whole text in the first run's font and lays the other runs over it. A
        // font without a composed character may shape it as two glyphs, and the second would stay
        // under the run: an empty first run in the font that has the character avoids it.
        let lead = (text.chars().filter(|c| composed(*c)))
            .find_map(|c| self.of.get(&(style.bold, style.italic, c)));
        if let Some(at) = lead {
            push_run(&mut out, "\u{2060}", Some(*at));
        }
        let mut run = String::new();
        let mut font = None;
        for c in text.chars() {
            // Joiners, variation selectors, and combining marks shape with what they follow.
            let next = if c.width() == Some(0) {
                font
            } else {
                self.of.get(&(style.bold, style.italic, c)).copied()
            };
            if next != font {
                push_run(&mut out, &run, font);
                run.clear();
                font = next;
            }
            run.push(c);
        }
        push_run(&mut out, &run, font);
        out
    }

    /// Reads the fonts [`Fonts::markup`] names, and leaves no fallback to usvg.
    pub(super) fn resolver(&self) -> FontResolver<'_> {
        let default = FontResolver::default_font_selector();
        FontResolver {
            select_font: Box::new(move |font, db| {
                let run = font.families().iter().find_map(|f| match f {
                    FontFamily::Named(name) => name.strip_prefix(RUN)?.parse::<usize>().ok(),
                    _ => None,
                });
                match run.and_then(|at| self.faces.get(at)) {
                    Some(id) => Some(*id),
                    None => default(font, db),
                }
            }),
            select_fallback: Box::new(|_, _, _| None),
        }
    }
}

fn push_run(out: &mut String, run: &str, font: Option<usize>) {
    match font {
        _ if run.is_empty() => {}
        Some(at) => {
            let run = escape(run);
            let _ = write!(out, "<tspan font-family=\"{RUN}{at}\">{run}</tspan>");
        }
        None => out.push_str(&escape(run)),
    }
}

/// The search for a face of `families` in `style`.
pub(super) fn query<'a>(families: &'a [fontdb::Family<'a>], style: TextStyle) -> fontdb::Query<'a> {
    fontdb::Query {
        families,
        weight: if style.bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        },
        style: if style.italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        },
        ..fontdb::Query::default()
    }
}

/// Whether a font without `c` may draw it as a letter and a mark: accented letters, and negated
/// relations such as U+2260, which are a relation and U+0338.
fn composed(c: char) -> bool {
    matches!(
        c,
        '\u{c0}'..='\u{24f}' | '\u{386}'..='\u{4f9}' | '\u{1e00}'..='\u{1fff}'
            | '\u{219a}' | '\u{219b}' | '\u{21ae}' | '\u{21cd}'..='\u{21cf}'
            | '\u{2204}' | '\u{2209}' | '\u{220c}' | '\u{2224}' | '\u{2226}'
            | '\u{2241}' | '\u{2244}' | '\u{2247}' | '\u{2249}' | '\u{2260}' | '\u{2262}'
            | '\u{226d}'..='\u{2271}' | '\u{2274}' | '\u{2275}' | '\u{2278}' | '\u{2279}'
            | '\u{2280}' | '\u{2281}' | '\u{2284}' | '\u{2285}' | '\u{2288}' | '\u{2289}'
            | '\u{22ac}'..='\u{22af}' | '\u{22e0}'..='\u{22e3}' | '\u{22ea}'..='\u{22ed}'
    )
}

/// Whether `c` draws nothing by itself: spaces, controls, joiners, and variation selectors.
fn invisible(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{e0000}'..='\u{e01ef}'
        )
}

/// The characters of `chars` that `face` draws, by outline, color layers, or bitmap.
fn covered(db: &Database, face: &FaceInfo, chars: &BTreeSet<char>) -> BTreeSet<char> {
    struct Nothing;
    impl ttf_parser::OutlineBuilder for Nothing {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }
    db.with_face_data(face.id, |data, index| {
        let font = ttf_parser::Face::parse(data, index).ok()?;
        let draws = |c: &&char| {
            font.glyph_index(**c).is_some_and(|g| {
                font.outline_glyph(g, &mut Nothing).is_some()
                    || font.is_color_glyph(g)
                    || font.glyph_raster_image(g, 64).is_some()
                    || font.glyph_svg_image(g).is_some()
            })
        };
        Some(chars.iter().filter(draws).copied().collect())
    })
    .flatten()
    .unwrap_or_default()
}

/// How far a face is from plain upright sans-serif text; the least is picked.
fn distance(face: &FaceInfo, chars: &BTreeSet<char>) -> (u32, String) {
    let name = face.families.first().map_or("", |(n, _)| n.as_str());
    let has = |lo: char, hi: char| chars.range(lo..=hi).next().is_some();
    // Han characters are drawn differently in each language: a drawing's kana or Hangul tell
    // which one it is in.
    let region = if has('\u{3040}', '\u{30ff}') {
        " JP"
    } else if has('\u{1100}', '\u{11ff}') || has('\u{ac00}', '\u{d7af}') {
        " KR"
    } else {
        " SC"
    };
    let cost = [
        (face.style != fontdb::Style::Normal, 32),
        (face.weight != fontdb::Weight::NORMAL, 16),
        (face.monospaced || name.contains("Mono"), 8),
        (name.contains("Serif"), 4),
        (name.contains("CJK") && !name.ends_with(region), 1),
    ];
    let cost = cost.iter().filter(|(c, _)| *c).map(|(_, n)| n).sum();
    (cost, name.to_owned())
}

/// The installed face picked for each character looked up so far; `None` when no face has it.
fn picked() -> &'static Mutex<HashMap<char, Option<fontdb::ID>>> {
    static PICKED: OnceLock<Mutex<HashMap<char, Option<fontdb::ID>>>> = OnceLock::new();
    PICKED.get_or_init(Mutex::default)
}

/// An installed face for each of `chars`: few faces, each drawing the most of what is left.
fn pick(chars: &BTreeSet<char>) -> HashMap<char, Option<fontdb::ID>> {
    let mut known = picked().lock().unwrap_or_else(PoisonError::into_inner);
    let mut left: BTreeSet<char> = (chars.iter())
        .filter(|c| !known.contains_key(c))
        .copied()
        .collect();
    if !left.is_empty() {
        let system = super::font::system();
        let mut faces: Vec<(BTreeSet<char>, (u32, String), fontdb::ID)> = system
            .faces()
            // macOS's font of placeholders for every character.
            .filter(|f| !f.families.iter().any(|(n, _)| n.contains("LastResort")))
            .map(|f| (covered(system, f, &left), distance(f, chars), f.id))
            .filter(|(covered, ..)| !covered.is_empty())
            .collect();
        while !left.is_empty() {
            let best = (faces.iter())
                .max_by(|(a, x, _), (b, y, _)| a.len().cmp(&b.len()).then_with(|| y.cmp(x)));
            let Some((covered, (_, name), id)) = best.cloned() else {
                break;
            };
            log::debug!("drawing {} character(s) in {name}", covered.len());
            for (c, ..) in &mut faces {
                c.retain(|c| !covered.contains(c));
            }
            faces.retain(|(c, ..)| !c.is_empty());
            left.retain(|c| !covered.contains(c));
            known.extend(covered.into_iter().map(|c| (c, Some(id))));
        }
        known.extend(left.into_iter().map(|c| (c, None)));
    }
    chars
        .iter()
        .map(|c| (*c, known.get(c).copied().flatten()))
        .collect()
}

/// The characters of `scene`'s text that a PNG shows as empty boxes: neither `font`, an embedded
/// font, nor an installed one draws them. In order, each once.
pub fn missing_glyphs(scene: &Scene, font: Option<&Font>) -> Vec<char> {
    Fonts::new(scene, font).missing.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Color, Element, Owner, Pt, png};

    fn scene(text: &str) -> Scene {
        Scene {
            width: 200.0,
            height: 40.0,
            background: Color::rgb(0xffffff),
            elements: vec![Element {
                owner: Owner::Diagram,
                primitive: Primitive::Text {
                    text: text.to_owned(),
                    center: Pt::new(100.0, 20.0),
                    size: 14.0,
                    color: Color::rgb(0),
                    style: TextStyle::default(),
                },
            }],
            links: Vec::new(),
        }
    }

    fn markup(text: &str) -> String {
        Fonts::new(&scene(text), None).markup(text, TextStyle::default())
    }

    #[test]
    fn text_in_the_embedded_font_reads_no_other() {
        let text = "plain, é, Привет, Ελλάδα \u{200d}\u{fe0f}\n";
        let fonts = Fonts::new(&scene(text), None);
        assert!(Arc::ptr_eq(&fonts.db, &png::fonts()));
        assert_eq!(markup(text), text);
        assert_eq!(markup("a < b"), "a &lt; b");
    }

    #[cfg(feature = "math")]
    #[test]
    fn symbols_are_runs_in_an_embedded_font() {
        let text = "a → b <= c ≤ d ✓";
        let fonts = Fonts::new(&scene(text), None);
        assert!(Arc::ptr_eq(&fonts.db, &png::fonts()));
        assert_eq!(
            markup(text),
            "a <tspan font-family=\"sirene-run-0\">→</tspan> b &lt;= c \
             <tspan font-family=\"sirene-run-0\">≤</tspan> d \
             <tspan font-family=\"sirene-run-1\">✓</tspan>"
        );
    }

    /// The letters beside a symbol keep their font: only the symbol's own pixels are added. U+2260
    /// is one the embedded font would draw as `=` and a slash.
    #[cfg(feature = "math")]
    #[test]
    fn a_symbol_leaves_the_text_beside_it_alone() {
        let ink = |s: &str| {
            let png = png::write(&scene(s), png::Options::default()).unwrap();
            let pixmap = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
            pixmap.pixels().iter().filter(|p| p.red() < 128).count()
        };
        let text = ink("Wagon");
        for symbol in ["→", "\u{2260}"] {
            let (alone, both) = (ink(symbol), ink(&format!("Wagon {symbol}")));
            assert!(
                (text + alone).abs_diff(both) * 50 < text,
                "{symbol}: {text} {alone} {both}"
            );
        }
        assert!(
            markup("a \u{2260} b").starts_with("<tspan font-family=\"sirene-run-0\">\u{2060}<")
        );
    }

    /// A character in no font is named; one an installed font has is drawn with it.
    #[test]
    fn missing_characters_are_named_and_others_drawn() {
        assert_eq!(missing_glyphs(&scene("plain é"), None), []);
        let odd = '\u{10fffd}';
        let s = scene(&format!("a{odd}"));
        if pick(&BTreeSet::from([odd]))[&odd].is_none() {
            assert_eq!(missing_glyphs(&s, None), [odd]);
        }
        png::write(&s, png::Options::default()).unwrap();
        // A machine may have no font for Chinese.
        if missing_glyphs(&scene("开始"), None).is_empty() {
            // Not the box both would be.
            let one = |s: &str| png::write(&scene(s), png::Options::default()).unwrap();
            assert_ne!(one("开"), one("始"));
        }
    }
}
