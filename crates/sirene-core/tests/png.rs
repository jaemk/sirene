//! PNG output with the embedded font (DISPLA-11).

use resvg::tiny_skia::Pixmap;
use sirene_core::flowchart;
use sirene_core::scene::png::{self, FontMetrics, Options, Quality};
use sirene_core::scene::{self, Approx, Color, Scene, TextMetrics, Theme};

fn scene_of(src: &str, theme: &Theme) -> Scene {
    let chart = flowchart::parse(src).lower().flowchart;
    scene::flowchart(&chart, &FontMetrics, theme).unwrap()
}

/// Draws at `scale` with normal quality.
fn write(s: &Scene, scale: f32) -> sirene_core::Result<Vec<u8>> {
    png::write(s, &Options::new(Quality::Normal).with_scale(scale))
}

/// The number of distinct pixel colors.
fn colors(p: &Pixmap) -> usize {
    let mut seen: Vec<_> = p
        .pixels()
        .iter()
        .map(|c| (c.red(), c.green(), c.blue(), c.alpha()))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

#[test]
fn qualities() {
    assert_eq!(Options::default(), Options::new(Quality::Fine));
    let scales = [Quality::Draft, Quality::Normal, Quality::Fine].map(Quality::scale);
    assert_eq!(scales, [1.0, 2.0, 4.0]);

    let s = scene_of("flowchart LR\nA[Hello] --> B((World))\n", &Theme::LIGHT);
    let draw = |quality, scale| {
        Pixmap::decode_png(&png::write(&s, &Options::new(quality).with_scale(scale)).unwrap())
            .unwrap()
    };
    for q in [Quality::Draft, Quality::Normal, Quality::Fine] {
        let p = Pixmap::decode_png(&png::write(&s, &Options::new(q)).unwrap()).unwrap();
        assert_eq!(p.width(), (s.width * q.scale()).ceil() as u32, "{q:?}");
    }
    // Without anti-aliasing every pixel is one of the scene's own colors; with it, edges blend.
    let draft = colors(&draw(Quality::Draft, 2.0));
    let normal = colors(&draw(Quality::Normal, 2.0));
    assert!(draft < 16, "{draft}");
    assert!(normal > 4 * draft, "{normal} vs {draft}");
    assert!(colors(&draw(Quality::Fine, 2.0)) > 4 * draft);
}

#[test]
fn fit_to_the_largest_image() {
    let s = scene_of("flowchart LR\nA --> B\n", &Theme::LIGHT);
    assert_eq!(png::fit(&s, 4.0), 4.0);
    let side = s.width.max(s.height);
    let big = 2.0 * png::MAX_SIDE as f32 / side;
    let fitted = png::fit(&s, big);
    assert!(fitted < big && fitted > 0.99 * big / 2.0, "{fitted}");
    assert_eq!((side * fitted).ceil(), png::MAX_SIDE as f32);
}

#[test]
fn only_the_qualitys_own_scale_is_shrunk() {
    // Wide and flat, so the largest image stays small in memory.
    let wide = Scene::new(png::MAX_SIDE as f32 / 2.0, 1.0, Color::rgb(0), vec![]);
    let own = png::write(&wide, &Options::new(Quality::Fine)).unwrap();
    assert_eq!(Pixmap::decode_png(&own).unwrap().width(), png::MAX_SIDE);
    // A scale that was asked for is exact, or an error.
    let error = png::write(&wide, &Options::new(Quality::Fine).with_scale(4.0)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "a 32768x4 image is too large (at most 16384 pixels a side)"
    );
}

fn dark_pixels(p: &Pixmap) -> usize {
    p.pixels()
        .iter()
        .filter(|c| c.red() < 80 && c.green() < 80 && c.blue() < 80)
        .count()
}

#[test]
fn font_metrics() {
    let m = FontMetrics;
    assert_eq!(m.width("", 16.0), 0.0);
    let w = m.width("Hello", 16.0);
    assert!(w > 0.0 && w != Approx.width("Hello", 16.0), "{w}");
    assert!((m.width("Hello", 32.0) - 2.0 * w).abs() < 1e-3);
    // Proportional: "i" is narrower than "M".
    assert!(m.width("i", 16.0) < m.width("M", 16.0));
    // Characters the font lacks fall back to the estimate.
    assert_eq!(m.width("中", 16.0), Approx.width("中", 16.0));
    assert_eq!(
        m.width("a中", 16.0),
        m.width("a", 16.0) + Approx.width("中", 16.0)
    );
}

#[test]
fn image_size_and_background() {
    let s = scene_of("flowchart LR\nA --> B\n", &Theme::LIGHT);
    for scale in [1.0, 2.0, 0.5] {
        let bytes = write(&s, scale).unwrap();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let p = Pixmap::decode_png(&bytes).unwrap();
        assert_eq!(p.width(), (s.width * scale).ceil() as u32);
        assert_eq!(p.height(), (s.height * scale).ceil() as u32);
        let c = p.pixel(0, 0).unwrap();
        let bg = Theme::LIGHT.background;
        assert_eq!(
            (c.red(), c.green(), c.blue(), c.alpha()),
            (bg.r, bg.g, bg.b, 255)
        );
    }
    let dark = Pixmap::decode_png(&write(&scene_of("flowchart\nA\n", &Theme::DARK), 1.0).unwrap())
        .unwrap();
    let c = dark.pixel(0, 0).unwrap();
    let bg = Theme::DARK.background;
    assert_eq!((c.red(), c.green(), c.blue()), (bg.r, bg.g, bg.b));
}

/// Every kind of diagram is drawn on the theme's page (DISPLA-5).
#[test]
fn page_color() {
    use sirene_core::diagram::{self, Lang};
    use std::path::Path;

    let clear = Color::rgb(0).with_alpha(0);
    let theme = Theme::LIGHT.with_page(clear);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut dirs = vec![root.join("tests/fixtures"), root.join("../../examples")];
    let mut drawn = 0;
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let Some(lang) = Lang::of_path(&path) else {
                continue;
            };
            let lowered = diagram::lower_bytes(&std::fs::read(&path).unwrap(), Some(lang));
            // An empty drawing has no scene.
            let Ok(scene) = lowered.scene(&Approx, &theme) else {
                continue;
            };
            assert_eq!(scene.background, clear, "{}", path.display());
            // The rest is drawn as on the theme's background.
            let plain = lowered.scene(&Approx, &Theme::LIGHT).unwrap();
            assert!(scene.elements == plain.elements, "{}", path.display());
            drawn += 1;
        }
    }
    assert!(drawn > 200, "{drawn}");

    let p = Pixmap::decode_png(&write(&scene_of("flowchart\nA\n", &theme), 1.0).unwrap()).unwrap();
    assert_eq!(p.pixel(0, 0).unwrap().alpha(), 0);
    let gray = Color::rgb(0x808080);
    assert_eq!(Theme::DARK.with_page(gray).background, gray);
}

#[test]
fn text_is_drawn() {
    // One node and no edges: the only dark pixels are its label.
    let blank = scene_of("flowchart\nA[\" \"]\n", &Theme::LIGHT);
    let label = scene_of("flowchart\nA[Hello world]\n", &Theme::LIGHT);
    let blank = Pixmap::decode_png(&write(&blank, 2.0).unwrap()).unwrap();
    let label = Pixmap::decode_png(&write(&label, 2.0).unwrap()).unwrap();
    assert_eq!(dark_pixels(&blank), 0);
    assert!(dark_pixels(&label) > 100, "{}", dark_pixels(&label));
}

/// Characters XML cannot hold (C0 controls other than tab, newline, and
/// carriage return) in a label still draw.
#[test]
fn control_characters_in_labels() {
    for src in [
        "flowchart\nA[\"a\u{1}b\"]\n",
        "flowchart\nA[a\u{1b}b]\n",
        "flowchart\nA -->|x\u{7}y| B\n",
    ] {
        let s = scene_of(src, &Theme::LIGHT);
        write(&s, 1.0).unwrap_or_else(|e| panic!("{src:?}: {e}"));
    }
}

#[test]
fn deterministic() {
    let s = scene_of(
        "flowchart TD\nA[One] --> B{Two}\nB -->|x| C((Three))\n",
        &Theme::LIGHT,
    );
    assert_eq!(write(&s, 2.0).unwrap(), write(&s, 2.0).unwrap());
}

#[test]
fn empty_scene_is_an_error() {
    let s = Scene::new(0.0, 0.0, Color::rgb(0x010203), Vec::new());
    let e = write(&s, 1.0).unwrap_err();
    assert!(e.report().starts_with("cannot draw the diagram: "), "{e}");
}

#[test]
fn errors() {
    let s = scene_of("flowchart\nA\n", &Theme::LIGHT);
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let e = write(&s, bad).unwrap_err();
        assert!(
            e.report().starts_with("scale must be a positive number"),
            "{e}"
        );
    }
    let e = write(&s, 1000.0).unwrap_err();
    assert!(
        e.report()
            .contains("too large (at most 16384 pixels a side)"),
        "{e}"
    );
}
