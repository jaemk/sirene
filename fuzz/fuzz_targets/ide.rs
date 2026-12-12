#![no_main]

use std::ops::Range;

use libfuzzer_sys::fuzz_target;
use sirene_core::diagram::Lang;
use sirene_core::ide;

fuzz_target!(|data: &[u8]| {
    if data.len() < 3 || data.len() > 4096 {
        return;
    }
    let lang = [
        None,
        Some(Lang::Mermaid),
        Some(Lang::Dot),
        Some(Lang::PlantUml),
        Some(Lang::Latex),
    ][usize::from(data[0]) % 5];
    let src = String::from_utf8_lossy(&data[3..]);
    // Any offset, even inside a character or past the end.
    let offset = usize::from(u16::from_le_bytes([data[1], data[2]])) % (src.len() + 2);
    let valid = |r: &Range<usize>| {
        r.start <= r.end && src.is_char_boundary(r.start) && src.is_char_boundary(r.end)
    };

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
    for s in ide::symbols(&src, lang) {
        assert!(valid(&s.range) && !s.name.is_empty(), "{src:?} {s:?}");
    }
});
