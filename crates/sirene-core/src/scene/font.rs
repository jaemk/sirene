//! A chosen font for a drawing's text, in place of the default (DISPLA-13).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use resvg::usvg::fontdb;

use super::{Approx, TextMetrics, TextStyle};
use crate::{Error, Result};

/// A font family installed on the system, or read from a font file. It measures text for the
/// layout and draws PNGs; an SVG names it, so a viewer needs it installed.
pub struct Font {
    family: String,
    /// The embedded fonts, for characters the family lacks, and the family's faces.
    db: Arc<fontdb::Database>,
    /// Advances in ems, filled as characters are measured.
    advances: Mutex<HashMap<(bool, bool, char), Option<f32>>>,
}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Font")
            .field("family", &self.family)
            .finish_non_exhaustive()
    }
}

/// The system's fonts, read once.
fn system() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        log::debug!("found {} system font faces", db.len());
        db
    })
}

/// The names of the installed font families, sorted.
pub fn families() -> Vec<String> {
    let mut names: Vec<String> = system()
        .faces()
        .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    names.dedup();
    names
}

impl Font {
    /// The font `spec` names: a `.ttf`, `.otf`, or `.ttc` file, or else the installed family of
    /// that name, in any case.
    pub fn load(spec: &str) -> Result<Font> {
        let path = Path::new(spec);
        let is_file = path.extension().is_some_and(|e| {
            ["ttf", "otf", "ttc"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        });
        if is_file {
            let data = std::fs::read(path)
                .map_err(|e| Error::with_source(format!("cannot read font {spec}"), e))?;
            Font::from_data(data)
                .ok_or_else(|| Error::new(format!("{spec} is not a font sirene can read")))
        } else {
            Font::installed(spec)
                .ok_or_else(|| Error::new(format!("no installed font family is named \"{spec}\"")))
        }
    }

    /// The font in `data`, a TrueType or OpenType file or collection; its first family.
    pub fn from_data(data: Vec<u8>) -> Option<Font> {
        let mut own = fontdb::Database::new();
        own.load_font_data(data);
        let family = own.faces().next()?.families.first()?.0.clone();
        let mut db = embedded();
        for face in own.faces() {
            db.push_face_info(face.clone());
        }
        Some(Font::new(family, db))
    }

    fn installed(name: &str) -> Option<Font> {
        let system = system();
        let wanted = name.to_lowercase();
        let family = system
            .faces()
            .flat_map(|f| &f.families)
            .find(|(n, _)| n.to_lowercase() == wanted)?
            .0
            .clone();
        let mut db = embedded();
        for face in system.faces() {
            if face.families.iter().any(|(n, _)| *n == family) {
                db.push_face_info(face.clone());
            }
        }
        Some(Font::new(family, db))
    }

    fn new(family: String, mut db: fontdb::Database) -> Font {
        db.set_sans_serif_family(super::png::FAMILY);
        Font {
            family,
            db: Arc::new(db),
            advances: Mutex::default(),
        }
    }

    /// The family's name.
    pub fn family(&self) -> &str {
        &self.family
    }

    pub(super) fn db(&self) -> Arc<fontdb::Database> {
        self.db.clone()
    }

    /// The advance of `c` in ems, from the face nearest `style`; `None` when it lacks `c`.
    fn advance(&self, c: char, style: TextStyle) -> Option<f32> {
        let mut advances = self.advances.lock().unwrap_or_else(PoisonError::into_inner);
        *advances
            .entry((style.bold, style.italic, c))
            .or_insert_with(|| {
                let id = self.db.query(&fontdb::Query {
                    families: &[fontdb::Family::Name(&self.family)],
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
                })?;
                self.db.with_face_data(id, |data, index| {
                    let face = ttf_parser::Face::parse(data, index).ok()?;
                    let advance = face.glyph_hor_advance(face.glyph_index(c)?)?;
                    Some(f32::from(advance) / f32::from(face.units_per_em()))
                })?
            })
    }
}

/// A database of the embedded fonts.
fn embedded() -> fontdb::Database {
    (*super::png::fonts()).clone()
}

impl TextMetrics for Font {
    fn monotonic_prefixes(&self, _: &str, _: &str, size: f32, _: TextStyle) -> bool {
        // Independent, nonnegative glyph advances.
        size >= 0.0
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        self.styled_width(text, size, TextStyle::default())
    }

    fn styled_width(&self, text: &str, size: f32, style: TextStyle) -> f32 {
        let mut buf = [0u8; 4];
        text.chars()
            .map(|c| match self.advance(c, style) {
                Some(em) => em * size,
                // Drawn in a fallback font.
                None => Approx.width(c.encode_utf8(&mut buf), size),
            })
            .sum()
    }
}
