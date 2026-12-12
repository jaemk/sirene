//! The control words the parser reads, for completion and hover (LSP-2, LSP-3).

use std::sync::OnceLock;

use super::functions_data::FUNCTIONS;
use super::macros_data::CONTROLS as MACROS;
use super::parser;
use super::symbols_data::MATH_CONTROLS;

/// A control word of math mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Command {
    /// The name without its backslash.
    pub name: &'static str,
    /// The text a symbol draws.
    pub glyph: Option<&'static str>,
    /// Arguments in braces, for a function.
    pub args: usize,
}

/// Every control word made of letters that math mode reads, sorted by name: the symbols, the
/// functions the parser builds, and the macros. A name that is several is listed once, as a
/// symbol first.
pub(crate) fn commands() -> &'static [Command] {
    static ALL: OnceLock<Vec<Command>> = OnceLock::new();
    ALL.get_or_init(|| {
        let letters = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic());
        let mut out = Vec::new();
        for &(name, _, _, glyph) in MATH_CONTROLS {
            if letters(name) {
                out.push(Command {
                    name,
                    glyph: Some(glyph).filter(|g| !g.trim().is_empty()),
                    args: 0,
                });
            }
        }
        for row in FUNCTIONS {
            let (name, args, in_math) = (row.0, row.2, row.5);
            if let Some(name) = name.strip_prefix('\\')
                && letters(name)
                && in_math
            {
                out.push(Command {
                    name,
                    glyph: None,
                    args: usize::from(args),
                });
            }
        }
        for &(name, _) in MACROS {
            if letters(name) {
                out.push(Command {
                    name,
                    glyph: None,
                    args: 0,
                });
            }
        }
        out.sort_by_key(|c| c.name);
        out.dedup_by_key(|c| c.name);
        out.retain(supported);
        out
    })
}

/// The command named `name` (without its backslash).
pub(crate) fn command(name: &str) -> Option<Command> {
    let all = commands();
    all.binary_search_by(|c| c.name.cmp(name))
        .ok()
        .map(|i| all[i])
}

/// Whether the parser builds `c` given its arguments, rather than saying it is not supported.
fn supported(c: &Command) -> bool {
    let src = format!("\\{}{}", c.name, "{x}".repeat(c.args));
    let settings = parser::Settings { display_mode: true };
    match parser::parse_with(&src, settings) {
        Ok(_) => true,
        Err(e) => !e.message.ends_with("supported yet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_functions_and_macros_are_listed() {
        assert_eq!(command("alpha").and_then(|c| c.glyph), Some("α"));
        assert_eq!(command("frac").map(|c| c.args), Some(2));
        assert!(command("sqrt").is_some());
        assert!(command("nope").is_none());
        assert!(commands().windows(2).all(|w| w[0].name < w[1].name));
        assert!(commands().len() > 500, "{}", commands().len());
    }
}
