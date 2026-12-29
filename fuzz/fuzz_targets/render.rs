#![no_main]

//! Draws a document as `sirene svg`, `text`, `png`, and `pdf` do: lowering, layout, the scene, its
//! SVG, the text drawing, the PNG, and the PDF. A drawing that fails is fine; a panic, a hang, or a
//! scene of non-finite size is not.

use libfuzzer_sys::fuzz_target;
use sirene_core::ascii::Options;
use sirene_core::diagram::{self, Lang};
use sirene_core::scene::{self, Approx, Theme, png};

fuzz_target!(|data: &[u8]| {
    if data.is_empty() || data.len() > 2048 {
        return;
    }
    // The first byte picks how the rest is read, so one input reaches every language.
    let lang = match data[0] % 5 {
        0 => None,
        1 => Some(Lang::Mermaid),
        2 => Some(Lang::Dot),
        3 => Some(Lang::PlantUml),
        _ => Some(Lang::Latex),
    };
    let src = String::from_utf8_lossy(&data[1..]);
    let lowered = diagram::lower_as(&src, lang);
    let theme = if data[0] & 0x80 != 0 {
        Theme::DARK.with_font_size(20.0)
    } else {
        Theme::LIGHT
    };
    let mut size = 0;
    if let Ok(scene) = lowered.scene(&Approx, &theme) {
        assert!(
            scene.width.is_finite() && scene.height.is_finite(),
            "{} x {}: {src:?}",
            scene.width,
            scene.height
        );
        let svg = scene::svg::write(&scene);
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>\n"), "{src:?}");
        size = svg.len();
    }
    let _ = lowered.ascii(&Options::UNICODE);
    // A PlantUML loop can make megabytes of text, which resvg and krilla take seconds per megabyte
    // to draw. That is no hang.
    if size > 128 * 1024 {
        return;
    }
    // As `sirene png` does: PNG font metrics lay out differently, then resvg rasterizes. Draft
    // quality, on a quarter of the inputs, keeps runs fast.
    match data[0] & 0x60 {
        0x60 => {
            if let Ok(png) = lowered.png(&theme, &png::Options::new(png::Quality::Draft)) {
                assert!(png.starts_with(b"\x89PNG"), "{src:?}");
            }
        }
        // As `sirene pdf` does, on another quarter.
        0x40 => {
            if let Ok(pdf) = lowered.pdf(&theme) {
                assert!(pdf.starts_with(b"%PDF-"), "{src:?}");
            }
        }
        _ => {}
    }
});
