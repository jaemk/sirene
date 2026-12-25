#![doc = include_str!("../README.md")]
// docs.rs builds with every feature and `--cfg docsrs`, marking what each feature adds.
#![cfg_attr(docsrs, feature(doc_cfg))]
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

#[doc(hidden)]
pub mod architecture;
pub mod ascii;
#[doc(hidden)]
pub mod block;
#[doc(hidden)]
pub mod c4;
#[doc(hidden)]
pub mod class;
#[doc(hidden)]
pub mod cynefin;
#[doc(hidden)]
pub mod decor;
pub mod diagnostic;
pub mod diagram;
mod directive;
#[doc(hidden)]
pub mod ditaa;
#[doc(hidden)]
pub mod dot;
mod edits;
#[doc(hidden)]
pub mod equation;
#[doc(hidden)]
pub mod er;
pub mod error;
#[doc(hidden)]
pub mod eventmodel;
pub mod flowchart;
#[doc(hidden)]
pub mod gantt;
#[doc(hidden)]
pub mod git;
mod green;
pub mod highlight;
pub mod ide;
#[doc(hidden)]
pub mod info;
#[doc(hidden)]
pub mod ishikawa;
#[doc(hidden)]
pub mod items;
#[doc(hidden)]
pub mod journey;
#[doc(hidden)]
pub mod kanban;
#[doc(hidden)]
pub mod layout;
mod lines;
pub mod markdown;
#[doc(hidden)]
pub mod math;
#[doc(hidden)]
pub mod mindmap;
#[doc(hidden)]
pub mod packet;
#[doc(hidden)]
pub mod pie;
#[doc(hidden)]
pub mod plantuml;
#[doc(hidden)]
pub mod profile;
#[doc(hidden)]
pub mod quadrant;
#[doc(hidden)]
pub mod radar;
#[doc(hidden)]
pub mod railroad;
#[doc(hidden)]
pub mod requirement;
#[doc(hidden)]
pub mod salt;
#[doc(hidden)]
pub mod sankey;
pub mod scene;
#[doc(hidden)]
pub mod sequence;
pub mod source;
#[doc(hidden)]
pub mod state;
#[doc(hidden)]
pub mod syntax;
pub mod theme;
#[doc(hidden)]
pub mod timeline;
#[doc(hidden)]
pub mod timing;
#[doc(hidden)]
pub mod treemap;
#[doc(hidden)]
pub mod treeview;
#[doc(hidden)]
pub mod usecase;
#[doc(hidden)]
pub mod venn;
#[doc(hidden)]
pub mod visio;
#[doc(hidden)]
pub mod wardley;
#[doc(hidden)]
pub mod wire;
#[doc(hidden)]
pub mod words;
#[doc(hidden)]
pub mod xychart;
#[doc(hidden)]
pub mod zenuml;

pub use diagnostic::{Diagnostic, Severity};
pub use diagram::{
    Diagram, Kind, Lang, Lowered, lower, lower_as, lower_bytes, lower_formula, lower_in,
};
pub use error::{Error, Result};
pub use rowan::{TextRange, TextSize};
pub use scene::Theme;

#[cfg(test)]
mod tests {
    /// docs/src/library.md's dependency line names this crate's minor version, so a reader gets
    /// the API the page documents.
    #[test]
    fn library_docs_name_the_current_version() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let page = std::fs::read_to_string(dir.join("../../docs/src/library.md")).unwrap();
        let minor = format!(
            "sirene-core = {{ version = \"{}.{}\"",
            env!("CARGO_PKG_VERSION_MAJOR"),
            env!("CARGO_PKG_VERSION_MINOR")
        );
        assert!(page.contains(&minor), "library.md should say {minor}");
    }
}
