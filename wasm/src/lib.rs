#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]
//! `sirene-core` for JavaScript on `wasm32-unknown-unknown` (WORKSP-11). The docs site draws
//! diagrams in the browser with it, through `docs/assets/sirene-wasm.js`, and CI renders every
//! file in `examples/` with it under Node (`scripts/wasm-test.mjs`).
//!
//! The module imports nothing. A call goes through its linear memory:
//!
//! 1. `input(len)` returns where to write `len` bytes of UTF-8 source.
//! 2. `render(format, lang, theme)` reads them and returns 0 when it drew the source, or 1 when it
//!    could not, with the codes below.
//!    Before it, `font(len)` and `set_font_size(px)` may choose the text of an SVG or PNG: a font
//!    family to name in the SVG (an empty family, or size 0, keeps the default). `background(len)`
//!    does the same for a CSS color to draw on instead of the theme's, such as `transparent`.
//! 3. `output_ptr`/`output_len` locate the drawing (SVG or ASCII text, or PNG bytes), or the error
//!    message after a 1. `diagnostics_ptr`/`diagnostics_len` locate a JSON array of the problems
//!    found reading the source: `{"severity", "line", "column", "message"}`, line and column
//!    1-based, column in UTF-16 code units (a leading byte order mark not counted).
//!
//! `highlight(lang)` reads the same input and writes the spans to color to the output named by
//! `highlight_ptr`/`highlight_len`: a JSON array of `[start, end, "class"]`, offsets in UTF-16 code
//! units (a JavaScript string's), and `class` one of `Class::name`'s names.
//!
//! `complete(lang, offset)` reads the same input and writes the completions at `offset` (UTF-16
//! units) to the output named by `complete_ptr`/`complete_len` (LSP-9): a JSON array of
//! `{"label", "kind", "detail", "start", "end"}`, where `start..end` is the text the label
//! replaces, in UTF-16 units, `kind` one of `CompletionKind::name`'s names, and `detail` a string
//! or `null`.
//!
//! A panic traps; the caller drops the instance and starts a new one.

use std::cell::{Cell, RefCell};

use sirene_core::ascii::Options;
use sirene_core::diagnostic::LineIndex;
use sirene_core::diagram::{self, Lang, Lowered};
use sirene_core::highlight;
use sirene_core::ide;
use sirene_core::scene::{Theme, parse_color};

/// `render`'s `format`: an SVG document.
pub const FORMAT_SVG: u32 = 0;
/// `render`'s `format`: the `sirene ascii` drawing, printable ASCII only.
pub const FORMAT_ASCII: u32 = 1;
/// `render`'s `format`: a PNG image (feature `png`).
pub const FORMAT_PNG: u32 = 2;
/// `render`'s `format`: the `sirene text` drawing, with box-drawing characters.
pub const FORMAT_TEXT: u32 = 3;

/// `render`'s `lang`: detect the language from the source, as `sirene` does for stdin.
pub const LANG_DETECT: u32 = 0;
pub const LANG_MERMAID: u32 = 1;
pub const LANG_DOT: u32 = 2;
pub const LANG_PLANTUML: u32 = 3;
/// One TeX formula (LEMB-3).
pub const LANG_LATEX: u32 = 4;
/// A Visio `.vsdx` package, as bytes (VISIO-12); drawn as its first page. Detected too when the
/// source starts with `PK\x03\x04` and the language is `LANG_DETECT`.
pub const LANG_VISIO: u32 = 5;

pub const THEME_LIGHT: u32 = 0;
pub const THEME_DARK: u32 = 1;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static DIAGNOSTICS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The font family `render` names in an SVG (`font`); empty for the default.
    static FONT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The text size `render` draws at, or 0 for the default (`set_font_size`).
    static FONT_SIZE: Cell<f32> = const { Cell::new(0.0) };
    /// The color `render` draws on (`background`); empty for the theme's.
    static BACKGROUND: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The spans the last `highlight` found, as JSON.
    static HIGHLIGHT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The items the last `complete` found, as JSON.
    static COMPLETE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The page `render` draws of a Visio drawing, from 0 (`set_page`).
    static PAGE: Cell<u32> = const { Cell::new(0) };
    /// The pages the last `render`ed source has (`page_count`).
    static PAGES: Cell<u32> = const { Cell::new(0) };
}

/// Chooses the page `render` draws of a Visio drawing, from 0, until changed. Other languages
/// have one page (VISIO-11).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn set_page(page: u32) {
    PAGE.set(page);
}

/// The pages of the source the last `render` read: the drawing's pages for a Visio package, else 1
/// (0 before any render).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn page_count() -> u32 {
    PAGES.get()
}

/// Makes room for `len` bytes of font family name, and returns where they start. The family
/// stays until changed; a length of 0 clears it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn font(len: usize) -> *mut u8 {
    FONT.with_borrow_mut(|font| {
        font.clear();
        font.resize(len, 0);
        font.as_mut_ptr()
    })
}

/// Makes room for `len` bytes of CSS color, and returns where they start: what later drawings are
/// on, until changed. A length of 0 keeps the theme's background.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn background(len: usize) -> *mut u8 {
    BACKGROUND.with_borrow_mut(|color| {
        color.clear();
        color.resize(len, 0);
        color.as_mut_ptr()
    })
}

/// Chooses the text size, in pixels, of later drawings; 0 (or a size outside 4 to 200) keeps the
/// default.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn set_font_size(px: f32) {
    FONT_SIZE.set(px);
}

/// Makes room for `len` bytes of source, zeroed, and returns where they start.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn input(len: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|input| {
        input.clear();
        input.resize(len, 0);
        input.as_mut_ptr()
    })
}

/// Draws the source last written after [`input`]. Returns 0 with the drawing as the output,
/// or 1 with an error message as the output.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn render(format: u32, lang: u32, theme: u32) -> u32 {
    let font = FONT.with_borrow(|f| String::from_utf8_lossy(f).into_owned());
    let background = BACKGROUND.with_borrow(|c| String::from_utf8_lossy(c).into_owned());
    let style = Style {
        family: font.as_str(),
        size: FONT_SIZE.get(),
        background: background.as_str(),
    };
    let (result, diagnostics, pages) =
        INPUT.with_borrow(|src| draw_styled(src, format, lang, theme, PAGE.get() as usize, &style));
    PAGES.set(pages as u32);
    DIAGNOSTICS.set(diagnostics.into_bytes());
    match result {
        Ok(bytes) => {
            OUTPUT.set(bytes);
            0
        }
        Err(message) => {
            OUTPUT.set(message.into_bytes());
            1
        }
    }
}

/// Reads the source last written after [`input`] as `lang` and returns 0 with the spans to color
/// as `highlight_ptr`/`highlight_len` locate them, or 1 when the source is not UTF-8 text or
/// the language is unknown.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn highlight(lang: u32) -> u32 {
    match INPUT.with_borrow(|src| spans_json(src, lang)) {
        Some(json) => {
            HIGHLIGHT.set(json.into_bytes());
            0
        }
        None => {
            HIGHLIGHT.set(b"[]".to_vec());
            1
        }
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn highlight_ptr() -> *const u8 {
    HIGHLIGHT.with_borrow(|h| h.as_ptr())
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn highlight_len() -> usize {
    HIGHLIGHT.with_borrow(Vec::len)
}

/// Reads the source last written after [`input`] as `lang` and returns 0 with the completions at
/// `offset` (UTF-16 units) as `complete_ptr`/`complete_len` locate them, or 1 when the source is
/// not UTF-8 text or the language is unknown.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn complete(lang: u32, offset: u32) -> u32 {
    match INPUT.with_borrow(|src| completions_json(src, lang, offset as usize)) {
        Some(json) => {
            COMPLETE.set(json.into_bytes());
            0
        }
        None => {
            COMPLETE.set(b"[]".to_vec());
            1
        }
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn complete_ptr() -> *const u8 {
    COMPLETE.with_borrow(|c| c.as_ptr())
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn complete_len() -> usize {
    COMPLETE.with_borrow(Vec::len)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn output_ptr() -> *const u8 {
    OUTPUT.with_borrow(|o| o.as_ptr())
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn output_len() -> usize {
    OUTPUT.with_borrow(Vec::len)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn diagnostics_ptr() -> *const u8 {
    DIAGNOSTICS.with_borrow(|d| d.as_ptr())
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn diagnostics_len() -> usize {
    DIAGNOSTICS.with_borrow(Vec::len)
}

/// The language a text `LANG_*` code names: `Some(None)` to detect it, `None` for no text language.
fn text_lang(lang: u32) -> Option<Option<Lang>> {
    Some(match lang {
        LANG_DETECT => None,
        LANG_MERMAID => Some(Lang::Mermaid),
        LANG_DOT => Some(Lang::Dot),
        LANG_PLANTUML => Some(Lang::PlantUml),
        LANG_LATEX => Some(Lang::Latex),
        _ => return None,
    })
}

/// The completions in `bytes` read as `lang` at `offset` (UTF-16 units), as [`complete`] writes
/// them.
pub fn completions_json(bytes: &[u8], lang: u32, offset: usize) -> Option<String> {
    let lang = text_lang(lang)?;
    let src = std::str::from_utf8(bytes).ok()?;
    // The byte offset of `offset` units, at the end when past it.
    let mut units = 0;
    let byte = src
        .char_indices()
        .find(|(_, c)| {
            let here = units >= offset;
            units += c.len_utf16();
            here
        })
        .map_or(src.len(), |(i, _)| i);
    // The items share one range: each range is converted once.
    let mut last: Option<(std::ops::Range<usize>, usize, usize)> = None;
    let mut units = |r: &std::ops::Range<usize>| match &last {
        Some((at, start, end)) if at == r => (*start, *end),
        _ => {
            let start = src[..r.start].encode_utf16().count();
            let end = start + src[r.clone()].encode_utf16().count();
            last = Some((r.clone(), start, end));
            (start, end)
        }
    };
    let items: Vec<String> = ide::complete(src, byte, lang)
        .into_iter()
        .map(|c| {
            let detail = c.detail.as_deref().map_or("null".to_owned(), json_string);
            let (start, end) = units(&c.replace);
            format!(
                r#"{{"label":{},"kind":"{}","detail":{detail},"start":{start},"end":{end}}}"#,
                json_string(&c.label),
                c.kind.name(),
            )
        })
        .collect();
    Some(format!("[{}]", items.join(",")))
}

/// The spans of `bytes` read as `lang` (a `LANG_*` code), as [`highlight`] writes them.
pub fn spans_json(bytes: &[u8], lang: u32) -> Option<String> {
    let lang = text_lang(lang)?;
    let src = std::str::from_utf8(bytes).ok()?;
    // Spans are in order, so one pass converts byte offsets to UTF-16 code units.
    let (mut byte, mut unit) = (0usize, 0usize);
    let mut at = |offset: usize| {
        unit += src[byte..offset].encode_utf16().count();
        byte = offset;
        unit
    };
    let items: Vec<String> = highlight::highlight(src, lang)
        .into_iter()
        .map(|(range, class)| {
            let (start, end) = (at(range.start), at(range.end));
            format!("[{start},{end},\"{}\"]", class.name())
        })
        .collect();
    Some(format!("[{}]", items.join(",")))
}

/// How an SVG or PNG is drawn: the font family to name (empty for the default), the text size in
/// pixels (0 for the default), and the CSS color of the background (empty for the theme's).
#[derive(Debug, Clone, Copy, Default)]
pub struct Style<'a> {
    pub family: &'a str,
    pub size: f32,
    pub background: &'a str,
}

/// Reads and draws `src`: the drawing or an error message, and the diagnostics as JSON.
pub fn draw(bytes: &[u8], format: u32, lang: u32, theme: u32) -> (Result<Vec<u8>, String>, String) {
    let (drawn, diagnostics, _) = draw_page(bytes, format, lang, theme, 0);
    (drawn, diagnostics)
}

/// [`draw`] showing page `page` (from 0) of a Visio drawing, and the number of pages the source
/// has (0 when it could not be read at all).
pub fn draw_page(
    bytes: &[u8],
    format: u32,
    lang: u32,
    theme: u32,
    page: usize,
) -> (Result<Vec<u8>, String>, String, usize) {
    draw_styled(bytes, format, lang, theme, page, &Style::default())
}

/// [`draw_page`] in `style`.
pub fn draw_styled(
    bytes: &[u8],
    format: u32,
    lang: u32,
    theme: u32,
    page: usize,
    style: &Style,
) -> (Result<Vec<u8>, String>, String, usize) {
    let none = |e: String| (Err(e), "[]".to_owned(), 0);
    let package = lang == LANG_VISIO || (lang == LANG_DETECT && bytes.starts_with(b"PK\x03\x04"));
    let text = std::str::from_utf8(bytes);
    if !package && text.is_err() {
        return none("the source is not UTF-8".to_owned());
    }
    let src = if package { "" } else { text.unwrap_or("") };
    let lang = match lang {
        LANG_DETECT | LANG_VISIO => None,
        LANG_MERMAID => Some(Lang::Mermaid),
        LANG_DOT => Some(Lang::Dot),
        LANG_PLANTUML => Some(Lang::PlantUml),
        LANG_LATEX => Some(Lang::Latex),
        _ => return none(format!("unknown language code {lang}")),
    };
    let theme = match theme {
        THEME_LIGHT => Theme::LIGHT,
        THEME_DARK => Theme::DARK,
        _ => return none(format!("unknown theme code {theme}")),
    };
    let theme = if (4.0..=200.0).contains(&style.size) {
        theme.with_font_size(style.size)
    } else {
        theme
    };
    let theme = match (style.background, parse_color(style.background)) {
        ("", _) => theme,
        (_, Some(color)) => theme.with_page(color),
        (name, None) => return none(format!("unknown background color {name}")),
    };
    let family = style.family.trim();
    let lowered = if package {
        diagram::lower_bytes(bytes, Some(Lang::Visio))
    } else {
        diagram::lower_as(src, lang)
    };
    #[cfg_attr(not(feature = "png"), allow(unused_mut))]
    let mut diagnostics = diagnostics_json(src, &lowered);
    let pages = lowered.page_count();
    let Some(lowered) = lowered.with_page(page) else {
        let s = if pages == 1 { "" } else { "s" };
        let message = format!("page {page} is out of range; the drawing has {pages} page{s}");
        return (Err(message), diagnostics, pages);
    };
    let drawn = match format {
        FORMAT_SVG if !family.is_empty() => lowered
            .svg_in_family(&theme, family)
            .map(String::into_bytes),
        FORMAT_SVG => lowered.svg(&theme).map(String::into_bytes),
        FORMAT_ASCII => lowered.ascii(&Options::ASCII).map(String::into_bytes),
        FORMAT_TEXT => lowered.ascii(&Options::UNICODE).map(String::into_bytes),
        #[cfg(feature = "png")]
        FORMAT_PNG => {
            use sirene_core::scene::png;

            // The module has the embedded font only: say what it leaves out.
            if let Ok(scene) = lowered.scene(&png::FontMetrics, &theme)
                && let missing = png::missing_glyphs(&scene, None)
                && !missing.is_empty()
            {
                let mut lowered = lowered.clone();
                let chars: String = missing.iter().take(16).collect();
                lowered.diagnostics.push(sirene_core::Diagnostic::warning(
                    sirene_core::TextRange::default(),
                    format!("the embedded font has no glyph for some characters, such as {chars}"),
                ));
                diagnostics = diagnostics_json(src, &lowered);
            }
            lowered.png(&theme, &png::Options::new(png::Quality::Draft))
        }
        _ => {
            return (
                Err(format!("unknown format code {format}")),
                diagnostics,
                pages,
            );
        }
    };
    (drawn.map_err(|e| e.report()), diagnostics, pages)
}

fn diagnostics_json(src: &str, lowered: &Lowered) -> String {
    let index = LineIndex::new(src);
    let items: Vec<String> = (lowered.diagnostics.iter())
        .map(|d| {
            let (line, column) = index.line_col_utf16(d);
            let severity = d.severity;
            format!(
                r#"{{"severity":"{severity}","line":{line},"column":{column},"message":{}}}"#,
                json_string(&d.message)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The test-only `.vsdx` package writer, shared with `sirene-core`'s tests.
#[cfg(test)]
#[path = "../../crates/sirene-core/src/visio/testpkg.rs"]
mod testpkg;

#[cfg(test)]
mod tests {
    use super::*;

    use crate::testpkg::{Builder, rect_geometry, shape, xform};

    fn text(r: Result<Vec<u8>, String>) -> String {
        String::from_utf8(r.unwrap()).unwrap()
    }

    #[test]
    fn draws_svg_and_ascii() {
        let src = b"flowchart LR\n  a --> b\n";
        let (svg, diagnostics) = draw(src, FORMAT_SVG, LANG_DETECT, THEME_DARK);
        assert!(text(svg).starts_with("<svg"));
        assert_eq!(diagnostics, "[]");
        let (ascii, _) = draw(src, FORMAT_ASCII, LANG_MERMAID, THEME_LIGHT);
        let ascii = text(ascii);
        assert!(ascii.contains('a') && ascii.contains('b'), "{ascii}");
        assert!(ascii.is_ascii(), "{ascii}");
        let (boxed, _) = draw(src, FORMAT_TEXT, LANG_MERMAID, THEME_LIGHT);
        assert!(text(boxed).contains('\u{250c}'));
    }

    #[test]
    fn reads_the_given_language() {
        let (svg, diagnostics) = draw(b"digraph { a -> b }", FORMAT_SVG, LANG_DOT, THEME_LIGHT);
        assert!(text(svg).starts_with("<svg"));
        assert_eq!(diagnostics, "[]");
        let puml = b"@startuml\nAlice -> Bob: hi\n@enduml\n";
        let (svg, _) = draw(puml, FORMAT_SVG, LANG_PLANTUML, THEME_LIGHT);
        assert!(text(svg).starts_with("<svg"));
        let (svg, diagnostics) = draw(b"$$ x^2 $$", FORMAT_SVG, LANG_LATEX, THEME_LIGHT);
        assert!(text(svg).starts_with("<svg"));
        assert_eq!(diagnostics, "[]");
    }

    #[test]
    fn draws_a_visio_package_from_bytes() {
        let sh = shape(
            1,
            "",
            &format!("{}{}", xform(1.0, 1.0, 2.0, 1.0), rect_geometry(2.0, 1.0)),
        );
        let pkg = Builder::new().page(6.0, 4.0, &sh).build();
        for lang in [LANG_DETECT, LANG_VISIO] {
            let (svg, diagnostics) = draw(&pkg, FORMAT_SVG, lang, THEME_LIGHT);
            let svg = text(svg);
            assert!(svg.starts_with("<svg") && svg.contains("<path"), "{svg}");
            assert_eq!(diagnostics, "[]");
        }
        let (ascii, _) = draw(&pkg, FORMAT_ASCII, LANG_DETECT, THEME_LIGHT);
        assert_eq!(ascii.unwrap_err(), "a Visio drawing has no text form");
        let (boxed, _) = draw(&pkg, FORMAT_TEXT, LANG_DETECT, THEME_LIGHT);
        assert_eq!(boxed.unwrap_err(), "a Visio drawing has no text form");
        let (svg, diagnostics) = draw(b"PK\x03\x04 junk", FORMAT_SVG, LANG_DETECT, THEME_LIGHT);
        assert!(svg.is_ok());
        assert!(
            diagnostics.contains(r#""severity":"error""#),
            "{diagnostics}"
        );
    }

    #[test]
    fn chooses_a_page_of_a_visio_package() {
        let sh = shape(
            1,
            "",
            &format!("{}{}", xform(1.0, 1.0, 2.0, 1.0), rect_geometry(2.0, 1.0)),
        );
        let pkg = Builder::new()
            .page(6.0, 4.0, &sh)
            .page(3.0, 2.0, &sh)
            .build();
        let (svg, _, pages) = draw_page(&pkg, FORMAT_SVG, LANG_VISIO, THEME_LIGHT, 1);
        assert!(text(svg).contains("width=\"288\""));
        assert_eq!(pages, 2);
        let (err, _, pages) = draw_page(&pkg, FORMAT_SVG, LANG_VISIO, THEME_LIGHT, 2);
        assert!(err.unwrap_err().contains("out of range"));
        assert_eq!(pages, 2);
        // Through the exports: the page and its count.
        INPUT.with_borrow_mut(|i| *i = pkg.clone());
        set_page(1);
        assert_eq!(render(FORMAT_SVG, LANG_VISIO, THEME_LIGHT), 0);
        assert_eq!(page_count(), 2);
        set_page(0);
        // Text sources have one page.
        INPUT.with_borrow_mut(|i| *i = b"flowchart LR\nA-->B\n".to_vec());
        assert_eq!(render(FORMAT_SVG, LANG_DETECT, THEME_LIGHT), 0);
        assert_eq!(page_count(), 1);
    }

    #[test]
    fn reports_diagnostics_with_line_and_column() {
        let (_, diagnostics) = draw(
            b"flowchart LR\n  a --> \n",
            FORMAT_SVG,
            LANG_DETECT,
            THEME_LIGHT,
        );
        assert!(
            diagnostics.starts_with(r#"[{"severity":"error","line":2,"#),
            "{diagnostics}"
        );
    }

    /// The column counts UTF-16 units, as `highlight` and `complete` do, and skips a leading BOM.
    #[test]
    fn diagnostic_columns_in_utf16_units() {
        // Line 2 is 14 characters and 16 UTF-16 units; the error is at the trailing space.
        let src = "flowchart LR\n  A[\"\u{1F600}\u{1F600}\"] --> \n";
        let (_, diagnostics) = draw(src.as_bytes(), FORMAT_SVG, LANG_DETECT, THEME_LIGHT);
        assert!(
            diagnostics.starts_with(r#"[{"severity":"error","line":2,"column":16,"#),
            "{diagnostics}"
        );
        let src = "\u{feff}flowchart LR; A -->\n";
        let (_, diagnostics) = draw(src.as_bytes(), FORMAT_SVG, LANG_DETECT, THEME_LIGHT);
        assert!(
            diagnostics.starts_with(r#"[{"severity":"error","line":1,"column":20,"#),
            "{diagnostics}"
        );
    }

    #[test]
    fn refuses_bad_input_and_codes() {
        let (r, d) = draw(b"\xff", FORMAT_SVG, LANG_DETECT, THEME_LIGHT);
        assert_eq!(r.unwrap_err(), "the source is not UTF-8");
        assert_eq!(d, "[]");
        let src = b"flowchart LR\n  a\n";
        assert_eq!(
            draw(src, FORMAT_SVG, 9, THEME_LIGHT).0.unwrap_err(),
            "unknown language code 9"
        );
        assert_eq!(
            draw(src, FORMAT_SVG, LANG_DETECT, 9).0.unwrap_err(),
            "unknown theme code 9"
        );
        assert_eq!(
            draw(src, 9, LANG_DETECT, THEME_LIGHT).0.unwrap_err(),
            "unknown format code 9"
        );
    }

    #[cfg(feature = "png")]
    #[test]
    fn draws_png() {
        let (png, _) = draw(b"flowchart LR\n  a\n", FORMAT_PNG, LANG_DETECT, THEME_DARK);
        assert!(png.unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    fn draws_with_a_font_and_size() {
        let src = b"flowchart LR\n  a --> b\n";
        let style = Style {
            family: "Fira Code",
            size: 20.0,
            ..Style::default()
        };
        let (svg, _, _) = draw_styled(src, FORMAT_SVG, LANG_MERMAID, THEME_LIGHT, 0, &style);
        let svg = text(svg);
        assert!(svg.contains("font-family=\"'Fira Code', "), "{svg}");
        assert!(svg.contains("font-size=\"20\""), "{svg}");
        // Through the exports.
        INPUT.with_borrow_mut(|i| *i = src.to_vec());
        font(5);
        FONT.with_borrow_mut(|f| f.copy_from_slice(b"Menlo"));
        set_font_size(18.0);
        assert_eq!(render(FORMAT_SVG, LANG_MERMAID, THEME_LIGHT), 0);
        let out = OUTPUT.with_borrow(|o| String::from_utf8(o.clone()).unwrap());
        assert!(out.contains("'Menlo'"), "{out}");
        font(0);
        set_font_size(0.0);
        assert_eq!(render(FORMAT_SVG, LANG_MERMAID, THEME_LIGHT), 0);
        let out = OUTPUT.with_borrow(|o| String::from_utf8(o.clone()).unwrap());
        assert!(
            !out.contains("'Menlo'") && !out.contains("font-size=\"18\""),
            "{out}"
        );
    }

    #[test]
    fn draws_on_a_background() {
        let draw = |background: &str| {
            let style = Style {
                background,
                ..Style::default()
            };
            let src = b"flowchart LR\n  a\n";
            draw_styled(src, FORMAT_SVG, LANG_MERMAID, THEME_LIGHT, 0, &style).0
        };
        assert!(text(draw("")).contains("height=\"100%\" fill=\"#ffffff\""));
        assert!(text(draw("#eee")).contains("height=\"100%\" fill=\"#eeeeee\""));
        assert!(!text(draw("transparent")).contains("height=\"100%\""));
        assert_eq!(draw("nope").unwrap_err(), "unknown background color nope");
    }

    #[test]
    fn highlights_in_utf16_units() {
        let json = spans_json("flowchart LR\n  a --> b\n".as_bytes(), LANG_MERMAID).unwrap();
        assert!(json.starts_with("[[0,9,\"keyword\"]"), "{json}");
        // A character outside the BMP is two UTF-16 units; a 2-byte one is one.
        let json = spans_json(
            "%% \u{1F600}\u{e9}\nflowchart LR\n".as_bytes(),
            LANG_MERMAID,
        )
        .unwrap();
        assert!(json.contains("[0,6,\"comment\"]"), "{json}");
        assert!(json.contains("[7,16,\"keyword\"]"), "{json}");
        assert_eq!(spans_json(b"\xff", LANG_DETECT), None);
        assert_eq!(spans_json(b"a", 9), None);
        input(2);
        INPUT.with_borrow_mut(|i| i.copy_from_slice(b"a;"));
        assert_eq!(highlight(LANG_DOT), 0);
        assert!(highlight_len() >= 2);
        assert_eq!(highlight_ptr(), HIGHLIGHT.with_borrow(|h| h.as_ptr()));
        INPUT.with_borrow_mut(|i| *i = b"\xff".to_vec());
        assert_eq!(highlight(LANG_DETECT), 1);
        assert_eq!(HIGHLIGHT.with_borrow(|h| h.clone()), b"[]");
    }

    #[test]
    fn completes_in_utf16_units() {
        // `😀` is two UTF-16 units and four bytes.
        let src = "%% 😀\nflowchart LR\n  su";
        let units = src.encode_utf16().count();
        let json = completions_json(src.as_bytes(), LANG_MERMAID, units).unwrap();
        let start = units - 2;
        assert_eq!(
            json,
            format!(
                r#"[{{"label":"subgraph","kind":"keyword","detail":"A group of nodes up to `end`: `subgraph id [title]`","start":{start},"end":{units}}}]"#
            )
        );
        let src = "\\alph";
        let json = completions_json(src.as_bytes(), LANG_LATEX, 99).unwrap();
        assert!(
            json.starts_with(
                r#"[{"label":"\\alpha","kind":"command","detail":"α","start":0,"end":5}"#
            ),
            "{json}"
        );
        assert_eq!(completions_json(b"x", LANG_VISIO, 0), None);
        assert_eq!(completions_json(b"\xff", LANG_DETECT, 0), None);
        input(2);
        INPUT.with_borrow_mut(|i| i.copy_from_slice(b"se"));
        assert_eq!(complete(LANG_MERMAID, 2), 0);
        assert!(complete_len() > 2);
        assert_eq!(complete_ptr(), COMPLETE.with_borrow(|c| c.as_ptr()));
        assert_eq!(complete(LANG_VISIO, 0), 1);
    }

    #[test]
    fn escapes_json_strings() {
        assert_eq!(json_string("a\"b\\c\nd\te"), r#""a\"b\\c\nd\u0009e""#);
    }

    /// The exports, as JavaScript calls them, with the input written through a safe slice.
    #[test]
    fn exports_round_trip() {
        let src = b"flowchart LR\n  a --> b\n";
        input(src.len());
        INPUT.with_borrow_mut(|i| i.copy_from_slice(src));
        assert_eq!(render(FORMAT_SVG, LANG_DETECT, THEME_LIGHT), 0);
        assert!(OUTPUT.with_borrow(|o| o.starts_with(b"<svg")));
        assert_eq!(output_ptr(), OUTPUT.with_borrow(|o| o.as_ptr()));
        assert!(output_len() > 0);
        assert_eq!(diagnostics_len(), 2);
        assert_eq!(diagnostics_ptr(), DIAGNOSTICS.with_borrow(|d| d.as_ptr()));
        assert_eq!(render(9, LANG_DETECT, THEME_LIGHT), 1);
        assert_eq!(OUTPUT.with_borrow(|o| o.clone()), b"unknown format code 9");
    }
}
