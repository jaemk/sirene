#![no_main]

use std::ops::Range;

use libfuzzer_sys::fuzz_target;
use sirene_core::diagram::Lang;
use sirene_core::ide;

fuzz_target!(|data: &[u8]| {
    if data.len() < 3 || data.len() > 4096 {
        return;
    }
    let pick = usize::from(data[0]) % 6;
    let src = String::from_utf8_lossy(&data[3..]);
    // Any offset, even inside a character or past the end.
    let offset = usize::from(u16::from_le_bytes([data[1], data[2]])) % (src.len() + 2);
    let valid = |r: &Range<usize>| {
        r.start <= r.end && src.is_char_boundary(r.start) && src.is_char_boundary(r.end)
    };

    if pick == 5 {
        markdown(&src, offset);
        return;
    }
    let lang = [
        None,
        Some(Lang::Mermaid),
        Some(Lang::Dot),
        Some(Lang::PlantUml),
        Some(Lang::Latex),
    ][pick];
    for c in ide::complete(&src, offset, lang) {
        assert!(valid(&c.replace) && c.replace.end <= offset, "{src:?} {offset} {c:?}");
        assert!(!c.label.is_empty(), "{src:?} {offset}");
    }
    if let Some(h) = ide::hover(&src, offset, lang) {
        assert!(valid(&h.range) && !h.text.is_empty(), "{src:?} {offset} {h:?}");
    }
    let refs = ide::references(&src, offset, lang);
    assert!(refs.iter().all(valid), "{src:?} {offset} {refs:?}");
    assert!(refs.windows(2).all(|w| w[0].start <= w[1].start), "{refs:?}");
    assert_eq!(ide::definition(&src, offset, lang), refs.first().cloned());
    if let Ok(ranges) = ide::rename(&src, offset, "renamed", lang) {
        assert!(ranges.iter().all(valid), "{src:?} {offset} {ranges:?}");
        assert!(ranges.windows(2).all(|w| w[0].end <= w[1].start), "{ranges:?}");
    }
    for s in ide::symbols(&src, lang) {
        assert!(valid(&s.range) && !s.name.is_empty(), "{src:?} {s:?}");
    }
});

/// The same checks with `src` read as Markdown, and its diagnostics and spans in it, in order.
fn markdown(src: &str, offset: usize) {
    use ide::markdown as md;
    let valid = |r: &Range<usize>| {
        r.start <= r.end
            && r.end <= src.len()
            && src.is_char_boundary(r.start)
            && src.is_char_boundary(r.end)
    };
    for c in md::complete(src, offset) {
        assert!(valid(&c.replace) && c.replace.end <= offset, "{src:?} {offset} {c:?}");
    }
    if let Some(h) = md::hover(src, offset) {
        assert!(valid(&h.range), "{src:?} {offset} {h:?}");
    }
    let refs = md::references(src, offset);
    assert!(refs.iter().all(valid), "{src:?} {offset} {refs:?}");
    assert_eq!(md::definition(src, offset), refs.first().cloned());
    if let Ok(ranges) = md::rename(src, offset, "renamed") {
        assert!(ranges.iter().all(valid), "{src:?} {offset} {ranges:?}");
    }
    assert!(md::symbols(src).iter().all(|s| valid(&s.range)), "{src:?}");
    for d in md::diagnostics(src) {
        let r = usize::from(d.range.start())..usize::from(d.range.end());
        assert!(valid(&r), "{src:?} {d:?}");
    }
    let spans = md::highlight(src);
    assert!(spans.iter().all(|(r, _)| valid(r) && r.start < r.end), "{src:?}");
    assert!(spans.windows(2).all(|w| w[0].0.end <= w[1].0.start), "{src:?}");
}
