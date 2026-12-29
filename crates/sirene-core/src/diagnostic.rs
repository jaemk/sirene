//! Parse and validation diagnostics.

use rowan::TextRange;

/// How serious a [`Diagnostic`] is.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Mermaid would fail to render the diagram.
    Error,
    /// Mermaid would ignore or guess; the diagram still renders.
    Warning,
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        })
    }
}

/// A problem found in the source, located by byte range.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub range: TextRange,
    pub message: String,
    pub severity: Severity,
}

/// Combine parse and lowering diagnostics in source order, keeping their order at equal offsets.
pub(crate) fn merge(parsed: &[Diagnostic], lowering: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut diagnostics = parsed.to_vec();
    diagnostics.extend(lowering);
    diagnostics.sort_by_key(|d| d.range.start());
    diagnostics
}

/// `error: message` or `warning: message`; [`Diagnostic::line_col`] gives the position.
impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.severity, self.message)
    }
}

impl Diagnostic {
    /// An error diagnostic.
    pub fn new(range: TextRange, message: impl Into<String>) -> Self {
        Self {
            range,
            message: message.into(),
            severity: Severity::Error,
        }
    }

    pub fn warning(range: TextRange, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::new(range, message)
        }
    }

    /// The 1-based line and column (in characters) where the diagnostic starts in `src`. A byte
    /// order mark at the start of `src` is not counted, as editors hide it. For several
    /// diagnostics in one source, [`LineIndex`] reads the source once.
    pub fn line_col(&self, src: &str) -> (usize, usize) {
        LineIndex::new(src).line_col(self)
    }
}

/// The line starts of a source, for finding many diagnostics' lines and columns without
/// reading it again for each.
#[derive(Debug)]
pub struct LineIndex<'a> {
    src: &'a str,
    /// The byte offset of each line's start, the first at 0.
    starts: Vec<usize>,
    /// The last position found: its line start, offset, column less one, and whether that
    /// column is in UTF-16 units, so a later position on the same line counts from there.
    last: std::cell::Cell<(usize, usize, usize, bool)>,
}

impl<'a> LineIndex<'a> {
    pub fn new(src: &'a str) -> Self {
        let bytes = src.as_bytes();
        // A lone `\r` breaks the line too, as editors show it; `\r\n` is one break.
        let starts = std::iter::once(0)
            .chain(
                (bytes.iter().enumerate())
                    .filter(|&(i, &b)| {
                        b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
                    })
                    .map(|(i, _)| i + 1),
            )
            .collect();
        LineIndex {
            src,
            starts,
            last: std::cell::Cell::new((0, 0, 0, false)),
        }
    }

    /// The 1-based line and column (in characters) where `diagnostic` starts. A byte order mark
    /// at the start of the source is not counted, as editors hide it.
    pub fn line_col(&self, diagnostic: &Diagnostic) -> (usize, usize) {
        self.position(diagnostic, false)
    }

    /// [`line_col`](Self::line_col) with the column in UTF-16 code units, as JavaScript strings
    /// and the Language Server Protocol count them.
    pub fn line_col_utf16(&self, diagnostic: &Diagnostic) -> (usize, usize) {
        self.position(diagnostic, true)
    }

    fn position(&self, diagnostic: &Diagnostic, utf16: bool) -> (usize, usize) {
        let count = |s: &str| {
            if utf16 {
                s.encode_utf16().count()
            } else {
                s.chars().count()
            }
        };
        let src = self.src;
        let mut offset = usize::from(diagnostic.range.start()).min(src.len());
        while !src.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = self.starts.partition_point(|&s| s <= offset);
        // Between a `\r` and its `\n`, the column counts from the `\r`.
        let start = if offset > 0 && src.as_bytes()[offset - 1] == b'\r' {
            offset
        } else {
            self.starts[line - 1]
        };
        // Line 1 counts from after a leading BOM. `offset` is a char boundary, so it is 0 or
        // past the BOM.
        let start = if start == 0 && src.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8().min(offset)
        } else {
            start
        };
        let (last_start, last_offset, last_col, last_utf16) = self.last.get();
        let col = if last_utf16 == utf16
            && last_start == start
            && (start..=offset).contains(&last_offset)
        {
            last_col + count(&src[last_offset..offset])
        } else {
            count(&src[start..offset])
        };
        self.last.set((start, offset, col, utf16));
        (line, col + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rowan::TextSize;

    fn at(offset: u32) -> Diagnostic {
        Diagnostic::new(TextRange::empty(TextSize::new(offset)), "m")
    }

    #[test]
    fn merge_preserves_input_and_equal_position_order() {
        assert!(merge(&[], vec![]).is_empty());
        let diagnostic =
            |offset, message| Diagnostic::new(TextRange::empty(TextSize::new(offset)), message);
        let parsed = vec![
            diagnostic(4, "parse first"),
            diagnostic(1, "early"),
            diagnostic(4, "parse second"),
        ];
        let original = parsed.clone();
        let lowering = vec![
            diagnostic(4, "lower first"),
            diagnostic(4, "lower second"),
            diagnostic(7, "late"),
        ];
        let merged = merge(&parsed, lowering);
        assert_eq!(parsed, original);
        assert_eq!(
            merged
                .iter()
                .map(|d| d.message.as_str())
                .collect::<Vec<_>>(),
            [
                "early",
                "parse first",
                "parse second",
                "lower first",
                "lower second",
                "late"
            ]
        );
    }

    #[test]
    fn line_col() {
        let src = "ab\nçd\n";
        assert_eq!(at(0).line_col(src), (1, 1));
        assert_eq!(at(2).line_col(src), (1, 3));
        assert_eq!(at(3).line_col(src), (2, 1));
        assert_eq!(at(5).line_col(src), (2, 2));
        assert_eq!(at(7).line_col(src), (3, 1));
        assert_eq!(at(99).line_col(src), (3, 1));
        // Inside a multi-byte character.
        assert_eq!(at(4).line_col(src), (2, 1));
        // `\r\n` is one break, and a lone `\r` is one too.
        let src = "a\r\nb\rcd";
        assert_eq!(at(3).line_col(src), (2, 1));
        assert_eq!(at(6).line_col(src), (3, 2));
        assert_eq!(at(2).line_col(src), (1, 1));
    }

    /// Editors hide a leading BOM, so line 1's columns count from after it.
    #[test]
    fn leading_bom_is_not_a_column() {
        let src = "\u{feff}ab\nc";
        for (offset, at_pos) in [(0, (1, 1)), (1, (1, 1)), (3, (1, 1)), (4, (1, 2))] {
            assert_eq!(at(offset).line_col(src), at_pos, "offset {offset}");
        }
        assert_eq!(at(5).line_col(src), (1, 3));
        assert_eq!(at(6).line_col(src), (2, 1));
        let index = LineIndex::new(src);
        assert_eq!(index.line_col(&at(5)), (1, 3));
        assert_eq!(index.line_col_utf16(&at(4)), (1, 2));
        // A BOM elsewhere is text.
        assert_eq!(at(4).line_col("a\u{feff}b"), (1, 3));
        assert_eq!(at(5).line_col("a\n\u{feff}b"), (2, 2));
    }

    /// `line_col_utf16` counts a character outside the BMP as two units; one index answers both
    /// kinds of question interleaved.
    #[test]
    fn utf16_columns() {
        // `😀` is four bytes and two UTF-16 units; `ç` two bytes and one unit.
        let src = "a😀b\nç😀x";
        let index = LineIndex::new(src);
        for _ in 0..2 {
            assert_eq!(index.line_col(&at(5)), (1, 3));
            assert_eq!(index.line_col_utf16(&at(5)), (1, 4));
            assert_eq!(index.line_col_utf16(&at(13)), (2, 4));
            assert_eq!(index.line_col(&at(13)), (2, 3));
            assert_eq!(index.line_col_utf16(&at(9)), (2, 2));
            assert_eq!(index.line_col_utf16(&at(13)), (2, 4));
        }
        // Inside a character, as for `line_col`.
        assert_eq!(index.line_col_utf16(&at(3)), (1, 2));
    }

    /// One index answers like a fresh scan per diagnostic, in any order.
    #[test]
    fn index_matches_single_lookups() {
        let src = "ab\r\nçd\re\n\nlong line ç ç\r\n";
        let index = LineIndex::new(src);
        let offsets = (0..=src.len() as u32 + 2).chain((0..=src.len() as u32).rev());
        for o in offsets.chain([12, 14, 13, 20, 16, 1]) {
            let d = at(o);
            let mut off = usize::from(d.range.start()).min(src.len());
            while !src.is_char_boundary(off) {
                off -= 1;
            }
            let before = &src[..off];
            let line_start = before.rfind(['\n', '\r']).map_or(0, |i| i + 1);
            let line = before.matches('\n').count()
                + before
                    .match_indices('\r')
                    .filter(|&(i, _)| src.as_bytes().get(i + 1) != Some(&b'\n'))
                    .count()
                + 1;
            let scanned = (line, before[line_start..].chars().count() + 1);
            assert_eq!(index.line_col(&d), scanned, "offset {o}");
        }
    }
}
