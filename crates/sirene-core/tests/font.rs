use sirene_core::diagram::lower;
use sirene_core::scene::font::{self, Font};
use sirene_core::scene::png::{FontMetrics, Quality};
use sirene_core::scene::{TextMetrics, TextStyle, Theme};

/// A monospace face, so that its widths differ from the default font's.
const MONO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fonts/katex/KaTeX_Typewriter-Regular.ttf"
);

const SRC: &str = "flowchart LR\n  A[iiiiiiiiiiiiiiiiiiii] --> B\n";

fn mono() -> Font {
    Font::load(MONO).unwrap()
}

#[test]
fn measures_in_the_chosen_font() {
    let font = mono();
    let width = |text| font.width(text, 10.0);
    assert!((width("iiii") - width("WWWW")).abs() < 1e-3);
    assert!(width("iiii") > FontMetrics.width("iiii", 10.0));
    // No bold face in the file: its regular one is used.
    let bold = TextStyle {
        bold: true,
        ..TextStyle::default()
    };
    assert_eq!(font.styled_width("ab", 10.0, bold), width("ab"));
    // A character the font lacks is measured too, as a fallback font draws it.
    assert!(width("\u{4e2d}") > 0.0);
}

#[test]
fn lays_out_and_names_the_chosen_font() {
    let font = mono();
    let lowered = lower(SRC);
    let svg = lowered.svg_with_font(&Theme::LIGHT, &font).unwrap();
    let family = font.family();
    assert!(
        svg.contains(&format!("font-family=\"'{family}', ")),
        "{svg}"
    );
    assert_ne!(
        svg.lines().next(),
        lowered.svg(&Theme::LIGHT).unwrap().lines().next()
    );
}

#[test]
fn draws_png_text_in_the_chosen_font() {
    let font = mono();
    let lowered = lower(SRC);
    let chosen = lowered
        .png_with_font(&Theme::LIGHT, Quality::Normal, Some(1.0), &font)
        .unwrap();
    let default = lowered
        .png(&Theme::LIGHT, Quality::Normal, Some(1.0))
        .unwrap();
    assert_ne!(chosen, default);
}

#[test]
fn unknown_fonts_are_errors() {
    let e = Font::load("no such family 4f1c").unwrap_err();
    assert!(e.to_string().contains("no installed font family"), "{e}");
    let e = Font::load("/no/such/font.ttf").unwrap_err();
    assert!(e.to_string().contains("cannot read font"), "{e}");
    assert!(Font::from_data(b"not a font".to_vec()).is_none());
}

#[test]
fn installed_families_load_by_name_in_any_case() {
    // A machine may have no system fonts.
    let Some(name) = font::families().into_iter().next() else {
        return;
    };
    let loaded = Font::load(&name.to_uppercase()).unwrap();
    assert_eq!(loaded.family(), name);
}
