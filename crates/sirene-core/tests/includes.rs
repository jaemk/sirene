//! PlantUML documents that include other files (PPRE-6), through the public API.

use std::path::Path;

use sirene_core::diagram::{Diagram, Lang, Lowered, lower_as, lower_in};
use sirene_core::ide;

/// A directory with `files`, each a path and its text.
fn dir(files: &[(&str, &str)]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = tmp.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    tmp
}

fn lower(src: &str, dir: &Path) -> Lowered {
    lower_in(src, Some(Lang::PlantUml), dir)
}

/// The names of the participants or nodes drawn, in order.
fn names(lowered: &Lowered) -> Vec<&str> {
    match &lowered.diagram {
        Diagram::Sequence(s) => s.participants.iter().map(|p| p.id.as_str()).collect(),
        Diagram::Graph(g) => g.nodes.iter().map(|n| n.id.as_str()).collect(),
        other => panic!("{other:?}"),
    }
}

/// The diagnostics as `LINE: MESSAGE`.
fn problems(src: &str, lowered: &Lowered) -> Vec<String> {
    let lines = sirene_core::diagnostic::LineIndex::new(src);
    (lowered.diagnostics.iter())
        .map(|d| format!("{}: {}", lines.line_col(d).0, d.message))
        .collect()
}

/// The files of `lowered`, relative to `dir`.
fn files(lowered: &Lowered, dir: &Path) -> Vec<String> {
    (lowered.files.iter())
        .map(|f| f.path().strip_prefix(dir).unwrap().display().to_string())
        .collect()
}

/// Files are read from the document's directory, and theirs from their own. Definitions made in one
/// hold after it, and the kind of the diagram is that of the whole text.
#[test]
fn files_beside_the_document() {
    let tmp = dir(&[
        (
            "style.iuml",
            "' shared\n!define SHOP Shop\n!$who = \"Ann\"\nskinparam componentBackgroundColor #eeeeee\n",
        ),
        (
            "parts/db.puml",
            "@startuml\n!include ../more/names.puml\ndatabase DB\n@enduml\nnot read\n",
        ),
        ("more/names.puml", "component NAMED\n"),
        ("a b.puml", "component Quoted\n"),
    ]);
    let src = "@startuml\n!include style.iuml\n!include parts/db.puml\n!include \"a b.puml\"\n\
               component SHOP\ncomponent $who\nShop --> DB\n@enduml\n";
    let lowered = lower(src, tmp.path());
    assert_eq!(problems(src, &lowered), [""; 0]);
    assert_eq!(names(&lowered), ["NAMED", "DB", "Quoted", "Shop", "Ann"]);
    assert_eq!(
        files(&lowered, tmp.path()),
        [
            "style.iuml",
            "parts/db.puml",
            "parts/../more/names.puml",
            "a b.puml"
        ]
    );
    assert!(lowered.files.iter().all(|f| !f.changed()));

    // A name may come from a variable, and a file may hold the whole diagram.
    let src = "@startuml\n!$part = \"db\"\n!include parts/$part.puml\n@enduml\n";
    assert_eq!(names(&lower(src, tmp.path())), ["NAMED", "DB"]);
}

/// `!include` takes a file once, `!include_many` each time, and `!include_once` reports a repeat.
#[test]
fn repeated_files() {
    let tmp = dir(&[("a.puml", "!$n = $n + 1\nparticipant P$n\n")]);
    let of = |lines: &str| {
        let src = format!("@startuml\n!$n = 0\n{lines}A -> B\n@enduml\n");
        let lowered = lower(&src, tmp.path());
        (names(&lowered).join(","), problems(&src, &lowered))
    };
    let none: Vec<String> = Vec::new();
    assert_eq!(
        of("!include a.puml\n!include ./a.puml\n"),
        ("P1,A,B".into(), none.clone())
    );
    assert_eq!(
        of("!include_many a.puml\n!include_many a.puml\n"),
        ("P1,P2,A,B".into(), none)
    );
    assert_eq!(
        of("!include_once a.puml\n!include_once a.puml\n"),
        (
            "P1,A,B".into(),
            vec!["4: `a.puml` is included already".into()]
        )
    );
}

/// `FILE!N` and `FILE!ID` take one diagram of a file, `!includesub FILE!NAME` its `!startsub`
/// parts, and `!includedef` a `@startdef` block that an included file has.
#[test]
fn parts_of_a_file() {
    let tmp = dir(&[
        (
            "two.puml",
            "@startuml\nparticipant First\n@enduml\n@startuml(id=LAST)\nparticipant Second\n@enduml\n",
        ),
        (
            "subs.puml",
            "@startuml\nparticipant X\n!startsub BASIC\nparticipant Y\n!endsub\n\
             !startsub MORE\nparticipant Z\n!endsub\n!startsub BASIC\nparticipant W\n!endsub\n@enduml\n",
        ),
        (
            "defs.puml",
            "@startdef(id=shared)\nparticipant Shared\n@enddef\n",
        ),
    ]);
    let of = |lines: &str| {
        let src = format!("@startuml\n{lines}A -> B\n@enduml\n");
        let lowered = lower(&src, tmp.path());
        (names(&lowered).join(","), problems(&src, &lowered))
    };
    let clean = |names: &str| (names.to_owned(), Vec::new());
    assert_eq!(of("!include two.puml\n"), clean("First,A,B"));
    assert_eq!(of("!include two.puml!1\n"), clean("Second,A,B"));
    assert_eq!(of("!include two.puml!LAST\n"), clean("Second,A,B"));
    assert_eq!(
        of("!include two.puml!0\n!include two.puml!1\n"),
        clean("First,Second,A,B")
    );
    assert_eq!(of("!includesub subs.puml!BASIC\n"), clean("Y,W,A,B"));
    assert_eq!(of("!includesub subs.puml!MORE\n"), clean("Z,A,B"));
    assert_eq!(
        of("!include two.puml!7\n!includesub subs.puml!NO\n!includesub subs.puml\n").1,
        [
            "2: `two.puml` has no part `7`",
            "3: `subs.puml` has no part `NO`",
            "4: expected `!includesub subs.puml!NAME`",
        ]
    );
}

/// What cannot be read is an error at its `!include`, and the rest is drawn. A problem in a file
/// names it, at the line of the document that included it.
#[test]
fn errors_name_the_file() {
    let tmp = dir(&[
        (
            "bad.puml",
            "@startuml\nparticipant P\nhello there\n!include gone.puml\n!$x = 1 / 0\n@enduml\n",
        ),
        ("deep/up.puml", "!include ../bad.puml\n"),
        ("notes.txt", "secret\n"),
        ("dir.puml/a.txt", ""),
        ("self.puml", "!include_many self.puml\n"),
        ("open.puml", "\n\n\n\n!if 1\nparticipant P\n"),
        (
            "call.puml",
            "\n\n\n\n!procedure $p()\n!if 1\nparticipant P\n!endprocedure\n",
        ),
    ]);
    std::fs::write(tmp.path().join("latin.puml"), b"caf\xe9").unwrap();
    let of = |lines: &str| {
        let src = format!("@startuml\n{lines}A -> B\n@enduml\n");
        let lowered = lower(&src, tmp.path());
        assert!(names(&lowered).ends_with(&["A", "B"]), "{lines}");
        problems(&src, &lowered)
    };
    let bad = of("\n!include bad.puml\n");
    assert_eq!(bad.len(), 3, "{bad:?}");
    assert!(
        bad.iter().all(|p| p.starts_with("3: in `bad.puml`: ")),
        "{bad:?}"
    );
    assert!(
        bad.contains(&"3: in `bad.puml`: cannot read `gone.puml`: no such file".to_owned()),
        "{bad:?}"
    );
    assert_eq!(of("!include deep/up.puml\n").len(), 3);

    let one = |line: &str| {
        let mut all = of(line);
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    };
    assert_eq!(
        one("!include no.puml\n"),
        "2: cannot read `no.puml`: no such file"
    );
    assert_eq!(
        one("!include notes.txt\n"),
        "2: cannot read `notes.txt`: only PlantUML files (.puml, .plantuml, .iuml, .pu) are included"
    );
    assert_eq!(
        one("!include dir.puml\n"),
        "2: cannot read `dir.puml`: it is not a file"
    );
    assert_eq!(
        one("!include latin.puml\n"),
        "2: cannot read `latin.puml`: it is not UTF-8 text"
    );
    assert_eq!(
        one("!include https://example.com/a.puml\n"),
        "2: sirene reads no URLs; include a copy of the file"
    );
    assert_eq!(
        one("!include <awslib/AWSCommon>\n"),
        "2: the library file `<awslib/AWSCommon>` is not built in"
    );
    assert_eq!(
        one("!include open.puml\n"),
        "2: in `open.puml`: unclosed `!if`: expected `!endif`"
    );
    assert_eq!(
        one("!include call.puml\n$p()\n"),
        "3: unclosed `!if`: expected `!endif`"
    );
    // A limit stops the expansion (PPRE-3).
    let src = "@startuml\nA -> B\n!include self.puml\nB -> C\n@enduml\n";
    let lowered = lower(src, tmp.path());
    assert_eq!(names(&lowered), ["A", "B"]);
    assert_eq!(
        problems(src, &lowered),
        ["3: in `self.puml`: calls nest more than 64 deep"]
    );
}

/// A file that could not be read is one the drawing depends on, and so is each of those a problem
/// is in.
#[test]
fn files_that_change() {
    let tmp = dir(&[("a.puml", "participant P\n")]);
    let src = "@startuml\n!include a.puml\n!include later.puml\nA -> B\n@enduml\n";
    let lowered = lower(src, tmp.path());
    assert_eq!(files(&lowered, tmp.path()), ["a.puml", "later.puml"]);
    let changed = || {
        lowered
            .files
            .iter()
            .map(|f| f.changed())
            .collect::<Vec<_>>()
    };
    assert_eq!(changed(), [false, false]);
    std::fs::write(tmp.path().join("later.puml"), "participant Q\n").unwrap();
    std::fs::remove_file(tmp.path().join("a.puml")).unwrap();
    assert_eq!(changed(), [true, true]);
    assert_eq!(names(&lower(src, tmp.path())), ["Q", "A", "B"]);
}

/// Without a directory nothing is read. The C4 library is built in either way, and a file that
/// cannot be read in a C4 document holds icons.
#[test]
fn documents_with_no_directory() {
    let src = "@startuml\n!include a.puml\nA -> B\n@enduml\n";
    let lowered = lower_as(src, Some(Lang::PlantUml));
    assert_eq!(
        problems(src, &lowered),
        ["2: `!include` reads a file, and this diagram is in no directory to read it from"]
    );
    assert!(lowered.files.is_empty());

    let tmp = dir(&[("people.puml", "Person(ann, \"Ann\")\n")]);
    let src = "@startuml\n!include <C4/C4_Context>\n!include people.puml\n\
               !include https://example.com/icons.puml\nSystem(shop, \"Shop\")\n@enduml\n";
    let lowered = lower(src, tmp.path());
    assert_eq!(names(&lowered), ["ann", "shop"]);
    assert_eq!(
        problems(src, &lowered),
        [
            "4: `!include https://example.com/icons.puml` is not read; the icons of a C4 diagram are \
          not drawn"
        ]
    );
}

/// The PlantUML blocks of a Markdown file include the files beside it.
#[test]
fn markdown_blocks() {
    let tmp = dir(&[("a.puml", "participant P\n")]);
    let md = "# A\n\n```plantuml\n!include a.puml\n!include b.puml\nA -> B\n```\n";
    let messages: Vec<String> = (ide::markdown::diagnostics_in(md, tmp.path()).iter())
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(messages, ["cannot read `b.puml`: no such file"]);
    assert_eq!(ide::markdown::diagnostics(md).len(), 2);
}
