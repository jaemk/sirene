//! Fallible terminal output. Diagnostics never panic, even when stderr is closed.

use std::fmt;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

static FAILED: AtomicBool = AtomicBool::new(false);

pub fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}

pub fn line(out: &mut impl Write, args: fmt::Arguments<'_>) -> std::io::Result<()> {
    out.write_fmt(args)?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Prints one line to stderr, with terminal controls in it shown escaped (see [`printable`]).
pub fn diagnostic(args: fmt::Arguments<'_>) {
    let raw = args.to_string();
    let text = printable(&raw);
    if line(&mut std::io::stderr().lock(), format_args!("{text}")).is_err() {
        FAILED.store(true, Ordering::Relaxed);
    }
}

/// `text` with the characters a terminal acts on instead of printing written as Rust escapes
/// (`\u{1b}`, `\r`): C0 controls other than newline and tab, DEL, C1 controls, and the bidirectional
/// embeddings, overrides, and isolates. Diagnostics quote source text, which must not retitle,
/// recolor, or reorder the terminal.
pub fn printable(text: &str) -> std::borrow::Cow<'_, str> {
    let escaped = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    if !text.chars().any(escaped) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        if escaped(c) {
            out.extend(c.escape_debug());
        } else {
            out.push(c);
        }
    }
    std::borrow::Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }
    }

    /// ERRORH-3: failed terminal output returns its I/O cause without unwinding.
    #[test]
    fn output_failure_is_returned() {
        assert_eq!(
            line(&mut Broken, format_args!("hello")).unwrap_err().kind(),
            std::io::ErrorKind::BrokenPipe
        );
        let mut bytes = Vec::new();
        line(&mut bytes, format_args!("{}", 42)).unwrap();
        assert_eq!(bytes, b"42\n");
    }

    /// Source text quoted in a diagnostic cannot drive the terminal: C0, DEL, C1, and bidi
    /// controls print escaped; newlines, tabs, and other text are kept.
    #[test]
    fn diagnostics_escape_terminal_controls() {
        let quoted = "unknown class `\u{1b}]0;pwned\u{7}\u{1b}[31mRED\u{1b}[2J`";
        assert_eq!(
            printable(quoted),
            "unknown class `\\u{1b}]0;pwned\\u{7}\\u{1b}[31mRED\\u{1b}[2J`"
        );
        assert_eq!(
            printable("a\rb\u{7f}c\u{9b}d\u{202e}e\u{2066}f\u{200f}"),
            "a\\rb\\u{7f}c\\u{9b}d\\u{202e}e\\u{2066}f\u{200f}"
        );
        let plain = "a.mmd:1:2: error: «x» ┌─┐ \\u{1b}\n\tnext";
        assert!(matches!(printable(plain), std::borrow::Cow::Borrowed(s) if s == plain));
    }
}
