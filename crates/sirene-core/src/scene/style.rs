//! `style`, `classDef`, and `linkStyle` declarations applied to drawing (DISPLA-6).

use std::collections::HashMap;

use super::Color;
use crate::flowchart::{ClassDef, Flowchart, Label, Row, Style};

/// `classDef` styles by class name, in declaration order.
#[derive(Debug, Default)]
pub(super) struct Defs<'a>(HashMap<&'a str, Vec<&'a [Style]>>);

impl<'a> Defs<'a> {
    pub(super) fn new(defs: &'a [ClassDef]) -> Defs<'a> {
        let mut by_name: HashMap<&str, Vec<&[Style]>> = HashMap::new();
        for d in defs {
            by_name.entry(d.name.as_str()).or_default().push(&d.styles);
        }
        Defs(by_name)
    }
}

/// Style overrides; `None` keeps the theme's value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Resolved {
    pub fill: Option<Color>,
    pub stroke: Option<Color>,
    pub stroke_width: Option<f32>,
    pub dash: Option<Option<(f32, f32)>>,
    pub color: Option<Color>,
    /// The corner radius of a rectangle, from `border-radius`, `rx`, or `ry`.
    pub radius: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
}

impl Resolved {
    fn set_label(&self, label: &mut Label) {
        label.bold = self.bold == Some(true);
        label.italic = self.italic == Some(true);
    }

    fn set_row(&self, row: &mut Row) {
        row.bold |= self.bold == Some(true);
        row.italic |= self.italic == Some(true);
    }
}

/// `chart` with the `font-weight` and `font-style` of its items set on their text, so it is
/// measured and drawn in them; `None` when it has neither.
pub(super) fn fonts(chart: &Flowchart) -> Option<Flowchart> {
    let all = (chart.classes.iter().map(|c| &c.styles))
        .chain(chart.nodes.iter().map(|n| &n.styles))
        .chain(chart.edges.iter().map(|e| &e.styles))
        .chain(chart.subgraphs.iter().map(|s| &s.styles))
        .chain([&chart.default_edge_styles]);
    let is_font = |s: &Style| matches!(s.property.trim(), "font-weight" | "font-style");
    if !all.flatten().any(is_font) {
        return None;
    }
    let mut out = chart.clone();
    let defs = Defs::new(&chart.classes);
    for (n, from) in out.nodes.iter_mut().zip(&chart.nodes) {
        let mut classes = vec!["default"];
        classes.extend(from.classes.iter().map(String::as_str));
        let r = resolve(&[], &classes, &from.styles, &defs);
        r.set_label(&mut n.label);
        for row in n.sections.iter_mut().flatten() {
            r.set_row(row);
        }
    }
    for s in &mut out.subgraphs {
        let classes: Vec<&str> = s.classes.iter().map(String::as_str).collect();
        resolve(&[], &classes, &s.styles, &defs).set_label(&mut s.title);
    }
    for e in &mut out.edges {
        let classes: Vec<&str> = e.classes.iter().map(String::as_str).collect();
        let r = resolve(&chart.default_edge_styles, &classes, &e.styles, &defs);
        if let Some(l) = &mut e.label {
            r.set_label(l);
        }
    }
    Some(out)
}

/// Applies `base`, then the named classes in order, then the inline styles; later declarations
/// win.
pub(super) fn resolve(base: &[Style], classes: &[&str], styles: &[Style], defs: &Defs) -> Resolved {
    let mut out = Resolved::default();
    apply_all(&mut out, base);
    for name in classes {
        for styles in defs.0.get(name).into_iter().flatten() {
            apply_all(&mut out, styles);
        }
    }
    apply_all(&mut out, styles);
    out
}

fn apply_all(out: &mut Resolved, styles: &[Style]) {
    for s in styles {
        apply(out, &s.property, s.value.trim());
    }
}

fn apply(out: &mut Resolved, property: &str, value: &str) {
    match property.trim() {
        "fill" | "background" | "background-color" => {
            if let Some(c) = parse_color(value) {
                out.fill = Some(c);
            }
        }
        "stroke" => {
            if let Some(c) = parse_color(value) {
                out.stroke = Some(c);
            }
        }
        "color" => {
            if let Some(c) = parse_color(value) {
                out.color = Some(c);
            }
        }
        "stroke-width" => {
            if let Some(w) = parse_length(value) {
                out.stroke_width = Some(w.min(MAX_STROKE_WIDTH));
            }
        }
        "font-weight" => {
            // CSS draws 600 and up with the bold face.
            out.bold = match value.to_ascii_lowercase().as_str() {
                "bold" | "bolder" => Some(true),
                "normal" | "lighter" => Some(false),
                v => v.parse::<u16>().map_or(out.bold, |w| Some(w >= 600)),
            };
        }
        "font-style" => {
            out.italic = match value.to_ascii_lowercase().as_str() {
                "italic" | "oblique" => Some(true),
                "normal" => Some(false),
                _ => out.italic,
            };
        }
        "border-radius" | "rx" | "ry" => {
            if let Some(r) = parse_length(value) {
                out.radius = Some(r.min(MAX_RADIUS));
            }
        }
        "stroke-dasharray" => {
            let lengths: Vec<f32> = value
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .map_while(parse_length)
                .collect();
            // All-zero lengths draw a solid line, as in CSS, and so does a period
            // too fine to see, which would otherwise cost the renderers one
            // segment per dash.
            let dashed = |d: f32, g: f32| Some((d + g >= MIN_DASH_PERIOD).then_some((d, g)));
            out.dash = match lengths[..] {
                _ if value == "none" => Some(None),
                [d] => dashed(d, d),
                [d, g, ..] => dashed(d, g),
                [] => out.dash,
            };
        }
        _ => {}
    }
}

/// The widest stroke drawn; a wider `stroke-width` is drawn this wide, so a source cannot make
/// a line and its markers larger than any drawing.
const MAX_STROKE_WIDTH: f32 = 32.0;

/// The largest corner radius drawn.
const MAX_RADIUS: f32 = 64.0;

/// The shortest dash plus gap drawn as dashes; shorter patterns are solid.
const MIN_DASH_PERIOD: f32 = 1.0;

/// A non-negative length in pixels, with an optional `px` unit.
fn parse_length(value: &str) -> Option<f32> {
    let n = value.trim().strip_suffix("px").unwrap_or(value).trim();
    n.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

/// The CSS color names, sorted.
const NAMED: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

/// Parses a CSS color: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `hsl()` (either
/// with an alpha, and with commas or spaces), a name, or `none`/`transparent`.
pub fn parse_color(value: &str) -> Option<Color> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        return parse_hex(hex);
    }
    if v == "none" || v == "transparent" {
        return Some(Color::rgb(0).with_alpha(0));
    }
    if let Some((name, args)) = v.strip_suffix(')').and_then(|v| v.split_once('(')) {
        return match name {
            "rgb" | "rgba" => parse_function(args, false),
            "hsl" | "hsla" => parse_function(args, true),
            _ => None,
        };
    }
    let at = NAMED.binary_search_by(|(name, _)| (*name).cmp(&v)).ok()?;
    Some(Color::rgb(NAMED[at].1))
}

fn parse_hex(hex: &str) -> Option<Color> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |i: usize| u8::from_str_radix(&hex[i..=i], 16).ok();
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let (r, g, b, a) = match hex.len() {
        3 | 4 => (
            digit(0)? * 17,
            digit(1)? * 17,
            digit(2)? * 17,
            if hex.len() == 4 { digit(3)? * 17 } else { 255 },
        ),
        6 | 8 => (
            pair(0)?,
            pair(2)?,
            pair(4)?,
            if hex.len() == 8 { pair(6)? } else { 255 },
        ),
        _ => return None,
    };
    Some(Color { r, g, b, a })
}

/// The arguments of `rgb()`, or of `hsl()`: three values and an optional alpha, separated by
/// commas, or by spaces with `/` before the alpha.
fn parse_function(args: &str, hsl: bool) -> Option<Color> {
    let parts: Vec<&str> = if args.contains(',') {
        args.split(',').map(str::trim).collect()
    } else {
        args.split([' ', '/']).filter(|s| !s.is_empty()).collect()
    };
    let (&[x, y, z], alpha) = parts.split_first_chunk::<3>()?;
    // A number, or a percentage of `full`.
    let number = |s: &str, full: f32| -> Option<f32> {
        let n = match s.strip_suffix('%') {
            Some(p) => p.parse::<f32>().ok()? / 100.0 * full,
            None => s.parse().ok()?,
        };
        n.is_finite().then_some(n)
    };
    let a = match alpha {
        [] => 1.0,
        [a] => number(a, 1.0)?.clamp(0.0, 1.0),
        _ => return None,
    };
    let (r, g, b) = if hsl {
        let hue = number(x.strip_suffix("deg").unwrap_or(x), 360.0)?;
        let part = |s| number(s, 100.0).map(|v| v.clamp(0.0, 100.0));
        crate::theme::from_hsl(hue.rem_euclid(360.0), part(y)?, part(z)?)
    } else {
        let channel = |s| number(s, 255.0).map(|v| v.clamp(0.0, 255.0).round() as u8);
        (channel(x)?, channel(y)?, channel(z)?)
    };
    let a = (a * 255.0).round() as u8;
    Some(Color { r, g, b, a })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(property: &str, value: &str) -> Style {
        Style {
            property: property.into(),
            value: value.into(),
        }
    }

    #[test]
    fn colors() {
        let c = |r, g, b, a| Some(Color { r, g, b, a });
        assert_eq!(parse_color("#f96"), c(0xff, 0x99, 0x66, 255));
        assert_eq!(parse_color("#f968"), c(0xff, 0x99, 0x66, 0x88));
        assert_eq!(parse_color(" #FF9966 "), c(0xff, 0x99, 0x66, 255));
        assert_eq!(parse_color("#ff996680"), c(0xff, 0x99, 0x66, 0x80));
        assert_eq!(parse_color("rgb(1, 2, 300)"), c(1, 2, 255, 255));
        assert_eq!(parse_color("rgba(1,2,3,0.5)"), c(1, 2, 3, 128));
        assert_eq!(parse_color("rgb(0 50% 100% / 50%)"), c(0, 128, 255, 128));
        assert_eq!(parse_color("hsl(120, 100%, 25%)"), c(0, 128, 0, 255));
        assert_eq!(
            parse_color("hsla(-120deg 100% 50% / 0.5)"),
            c(0, 0, 255, 128)
        );
        assert_eq!(parse_color("Red"), c(255, 0, 0, 255));
        assert_eq!(parse_color("GreenYellow"), c(0xad, 0xff, 0x2f, 255));
        assert_eq!(parse_color("rebeccapurple"), c(0x66, 0x33, 0x99, 255));
        assert!(NAMED.is_sorted_by_key(|(name, _)| *name));
        assert_eq!(parse_color("none"), c(0, 0, 0, 0));
        assert_eq!(parse_color("transparent"), c(0, 0, 0, 0));
        for bad in [
            "#ff",
            "#fffff",
            "#ggg",
            "#é12",
            "rgb(1,2)",
            "rgb(a,2,3)",
            "rgba(1,2,3,x)",
            "rgb(1,2,3,1,1)",
            "rgb(inf,2,3)",
            "hsl(1,2)",
            "lab(1,2,3)",
            "nope",
        ] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn later_declarations_win() {
        let defs = vec![
            ClassDef {
                name: "a".into(),
                styles: vec![style("fill", "red"), style("stroke", "blue")],
            },
            ClassDef {
                name: "b".into(),
                styles: vec![style("fill", "green"), style("stroke-width", "3px")],
            },
            // A class declared again adds to the first declaration.
            ClassDef {
                name: "a".into(),
                styles: vec![style("stroke-dasharray", "4 2")],
            },
        ];
        let r = resolve(
            &[style("fill", "white"), style("color", "red")],
            &["a", "b", "missing"],
            &[style("stroke", "#000"), style("color", "white")],
            &Defs::new(&defs),
        );
        assert_eq!(r.fill, parse_color("green"));
        assert_eq!(r.stroke, parse_color("#000"));
        assert_eq!(r.stroke_width, Some(3.0));
        assert_eq!(r.color, parse_color("white"));
        assert!(matches!(r.dash, Some(Some(_))), "{:?}", r.dash);
    }

    #[test]
    fn invalid_values_are_ignored() {
        let r = resolve(
            &[],
            &[],
            &[
                style("fill", "red"),
                style("fill", "bogus"),
                style("stroke", "bogus"),
                style("color", "bogus"),
                style("stroke-width", "-1"),
                style("stroke-width", "wide"),
                style("font-size", "20px"),
            ],
            &Defs::default(),
        );
        assert_eq!(
            r,
            Resolved {
                fill: parse_color("red"),
                ..Resolved::default()
            }
        );
    }

    #[test]
    fn stroke_widths() {
        let width =
            |v: &str| resolve(&[], &[], &[style("stroke-width", v)], &Defs::default()).stroke_width;
        assert_eq!(width("0"), Some(0.0));
        assert_eq!(width(" 2.5px "), Some(2.5));
        assert_eq!(width("32"), Some(32.0));
        assert_eq!(width("33px"), Some(MAX_STROKE_WIDTH));
        assert_eq!(width("1e30"), Some(MAX_STROKE_WIDTH));
        assert_eq!(width("inf"), None);
        assert_eq!(width("nan"), None);
    }

    #[test]
    fn border_radii() {
        let radius =
            |v: &str| resolve(&[], &[], &[style("border-radius", v)], &Defs::default()).radius;
        assert_eq!(radius("0"), Some(0.0));
        assert_eq!(radius("12px"), Some(12.0));
        assert_eq!(radius("1e30"), Some(MAX_RADIUS));
        assert_eq!(radius("-1"), None);
        assert_eq!(radius("round"), None);
        let rx = resolve(
            &[],
            &[],
            &[style("rx", "5px"), style("ry", "7")],
            &Defs::default(),
        );
        assert_eq!(rx.radius, Some(7.0));
    }

    #[test]
    fn font_styles() {
        let font = |p: &str, v: &str| {
            let r = resolve(&[], &[], &[style(p, v)], &Defs::default());
            (r.bold, r.italic)
        };
        for (value, bold) in [
            ("bold", Some(true)),
            ("Bolder", Some(true)),
            ("600", Some(true)),
            ("500", Some(false)),
            ("normal", Some(false)),
            ("heavy", None),
        ] {
            assert_eq!(font("font-weight", value), (bold, None), "{value}");
        }
        assert_eq!(font("font-style", "italic"), (None, Some(true)));
        assert_eq!(font("font-style", "normal"), (None, Some(false)));
        assert_eq!(font("font-style", "slanted"), (None, None));
    }

    #[test]
    fn dash_arrays() {
        let dash =
            |v: &str| resolve(&[], &[], &[style("stroke-dasharray", v)], &Defs::default()).dash;
        assert_eq!(dash("5 3"), Some(Some((5.0, 3.0))));
        assert_eq!(dash("5px,3px,1"), Some(Some((5.0, 3.0))));
        assert_eq!(dash("4"), Some(Some((4.0, 4.0))));
        assert_eq!(dash("none"), Some(None));
        assert_eq!(dash("0"), Some(None));
        assert_eq!(dash("0 0"), Some(None));
        assert_eq!(dash("x"), None);
        // Too fine to see: solid.
        assert_eq!(dash("0.0001"), Some(None));
        assert_eq!(dash("0.4 0.5"), Some(None));
        assert_eq!(dash("0.5 0.5"), Some(Some((0.5, 0.5))));
        assert_eq!(dash("0.5"), Some(Some((0.5, 0.5))));
    }
}
