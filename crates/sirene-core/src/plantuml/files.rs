//! PlantUML file trees (PFILES-*): `@startfiles` paths, indented names, or the output of
//! `tree`, one entry per line, drawn as a tree view (MTREEV-2), with each `<note>` as its
//! entry's description.

use std::collections::HashMap;

use rowan::TextRange;

use super::lines::{self, Common, Cursor, Line};
use crate::diagnostic::Diagnostic;
use crate::lines::MAX_DEPTH;
use crate::syntax::SyntaxNode;
use crate::treeview::{Entry, TreeView};

/// The entry at `path` (indices into each level's children) in `entries`.
fn entry<'a>(entries: &'a mut [Entry], path: &[usize]) -> Option<&'a mut Entry> {
    let (first, rest) = path.split_first()?;
    let mut e = entries.get_mut(*first)?;
    for &i in rest {
        e = e.children.get_mut(i)?;
    }
    Some(e)
}

pub(crate) fn lower(root: &SyntaxNode) -> (TreeView, Vec<Diagnostic>) {
    let mut d = Vec::new();
    let mut view = TreeView {
        config: crate::treeview::Config {
            show_icons: true,
            ..Default::default()
        },
        ..TreeView::default()
    };
    let mut cursor = Cursor::new(lines::read(root));
    // The last path's entry, which a note describes.
    let mut last: Option<Vec<usize>> = None;
    let mut index = Index::new();
    let src = root.text().to_string();
    // The entries a deeper line is under: each one's column and its path.
    let mut open: Vec<(usize, String)> = Vec::new();
    while let Some(line) = cursor.next() {
        let t = line.text.as_str();
        // `header.h` and `title/` are names, not settings.
        if !t[lines::word(t).len()..].starts_with(['.', '/', '-', '_']) {
            match lines::common(&line, &mut cursor, &mut d) {
                Common::No => {}
                Common::Title(t) => {
                    super::decor::title(&t, line.range);
                    continue;
                }
                Common::Done | Common::Direction(_) => continue,
            }
        }
        if t.eq_ignore_ascii_case("<note>") {
            let (body, closer) = cursor.until(&["</note>"]);
            if closer.is_none() {
                d.push(Diagnostic::new(line.range, "`<note>` has no `</note>`"));
            }
            let text: Vec<&str> = body.iter().map(|l| l.text.as_str()).collect();
            match &last {
                Some(path) => {
                    let Some(e) = entry(&mut view.entries, path) else {
                        d.push(Diagnostic::new(
                            line.range,
                            "the note's path no longer exists",
                        ));
                        continue;
                    };
                    let note = text.join(" ");
                    match &mut e.description {
                        Some(before) => {
                            before.push(' ');
                            before.push_str(&note);
                        }
                        None => e.description = Some(note),
                    }
                }
                None => d.push(Diagnostic::new(
                    line.range,
                    "a note follows the path it describes",
                )),
            }
            continue;
        }
        if chatter(t) {
            continue;
        }
        if t.starts_with("[icon ") && t.ends_with(']') {
            d.push(Diagnostic::warning(
                line.range,
                "icon rules are not drawn; ignoring it",
            ));
            continue;
        }
        let start = usize::from(line.range.start());
        let lead = &src[src[..start].rfind('\n').map_or(0, |i| i + 1)..start];
        let Some((column, name, directory)) = branch(lead, t) else {
            continue;
        };
        if name.is_empty() {
            d.push(Diagnostic::new(
                line.range,
                "expected a name after the branch",
            ));
            continue;
        }
        let (mut found, name) = annotations(name, &line, &mut d);
        while open.last().is_some_and(|(c, _)| *c >= column) {
            open.pop();
        }
        let mut path = match name.strip_prefix('/').or_else(|| name.strip_prefix("~/")) {
            Some(path) => {
                open.clear();
                path.to_owned()
            }
            // The directory `tree` was run in.
            None if name == "." || drive(name) => {
                open.push((column, String::new()));
                continue;
            }
            None => match open.last() {
                Some((_, parent)) => format!("{}/{name}", parent.trim_end_matches('/')),
                None => name.to_owned(),
            },
        };
        if directory && !path.ends_with('/') {
            path.push('/');
        }
        last = add(&mut view.entries, &mut index, &path, line.range, &mut d);
        if let Some(e) = last.as_ref().and_then(|p| entry(&mut view.entries, p)) {
            e.class = found.class.take().or(e.class.take());
            e.icon = found.icon.take().or(e.icon.take());
            e.description = found.description.take().or(e.description.take());
            open.push((column, path));
        }
    }
    (view, d)
}

/// Whether `t` is a line `tree` prints around its tree: a count of what it listed, or the
/// volume's name on Windows.
fn chatter(t: &str) -> bool {
    let count = |s: &str, units: [&str; 2]| {
        s.trim()
            .split_once(' ')
            .is_some_and(|(n, unit)| n.bytes().all(|b| b.is_ascii_digit()) && units.contains(&unit))
    };
    let (dirs, files) = t.split_once(',').unwrap_or((t, "0 files"));
    count(dirs, ["directory", "directories"]) && count(files, ["file", "files"])
        || t.starts_with("Folder PATH listing")
        || t.starts_with("Volume serial number is ")
}

/// Whether `name` is a Windows drive's directory, such as `C:.` or `C:\WORK`.
fn drive(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'.' | b'\\')
}

/// The name on a line after its indentation and branches (`│   ├── `, `|   +---`, `|-- `), the
/// column it starts at, and whether the branch is one Windows' `tree` draws to a directory
/// (`├───bin`). `None` for a line of trunks alone.
fn branch<'a>(lead: &str, t: &'a str) -> Option<(usize, &'a str, bool)> {
    // Tabs stop every four columns.
    let step = |column: usize, c: char| match c {
        '\t' => column / 4 * 4 + 4,
        _ => column + 1,
    };
    let mut column = lead.chars().fold(0, step);
    let mut rest = t;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let ends = match c {
            '│' | '┃' | '¦' => false,
            '├' | '└' | '┣' | '┗' => true,
            '|' | '+' | '\\' | '`' if after.starts_with("--") => true,
            '|' => false,
            _ if c.is_whitespace() => {
                column = step(column, c);
                rest = after;
                continue;
            }
            _ => break,
        };
        column += 1;
        rest = after;
        if ends {
            let name = rest.trim_start_matches(['─', '━', '-']);
            let spaced = name.trim_start();
            column += rest.chars().count() - spaced.chars().count();
            return Some((column, spaced, name.len() == spaced.len()));
        }
    }
    (!rest.is_empty()).then_some((column, rest, false))
}

/// The annotations after a name (`:::highlight`, `icon(name)`, `## text`), and the name. A
/// stereotype, a color, and an icon sirene does not have are warnings.
fn annotations<'a>(s: &'a str, line: &Line, d: &mut Vec<Diagnostic>) -> (Entry, &'a str) {
    let (mut e, mut name, mut rest) = crate::treeview::annotated(s);
    // `icon(:rocket:)` stops the name, and is not one of the icons drawn.
    if let Some((icon, after)) = rest.strip_prefix("icon(").and_then(|r| r.split_once(')')) {
        d.push(Diagnostic::warning(
            line.range,
            format!("no icon is named `{icon}`; drawing the default"),
        ));
        rest = crate::treeview::annotations(&mut e, after);
    }
    if !rest.is_empty() {
        d.push(Diagnostic::new(
            line.range_of(rest),
            "expected `:::class`, `icon(name)`, or `## description`",
        ));
    }
    while let Some((before, last)) = name.rsplit_once([' ', '\t']) {
        let color = last.starts_with('#') && lines::color(last).is_some();
        if !color && !(last.starts_with("<<") && last.ends_with(">>")) {
            break;
        }
        d.push(Diagnostic::warning(
            line.range_of(last),
            format!("`{last}` is not drawn in file trees; ignoring it"),
        ));
        name = before.trim_end();
    }
    (e, name)
}

/// Each entry's index among its siblings, by its path from the root (`a/b`).
type Index = HashMap<String, usize>;

/// Adds `path`'s directories and its entry, returning the entry's place.
fn add(
    entries: &mut Vec<Entry>,
    index: &mut Index,
    path: &str,
    range: TextRange,
    d: &mut Vec<Diagnostic>,
) -> Option<Vec<usize>> {
    let directory = path.ends_with('/');
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    if parts.len() > MAX_DEPTH {
        d.push(Diagnostic::new(
            range,
            format!("paths nest more than {MAX_DEPTH} levels deep"),
        ));
        return None;
    }
    let mut place = Vec::new();
    let mut level = entries;
    let mut key = String::new();
    for (k, part) in parts.iter().enumerate() {
        let leaf = k + 1 == parts.len();
        if k > 0 {
            key.push('/');
        }
        key.push_str(part);
        let i = match index.get(&key) {
            Some(&i) => i,
            None => {
                level.push(Entry {
                    name: (*part).to_owned(),
                    directory: !leaf || directory,
                    ..Entry::default()
                });
                index.insert(key.clone(), level.len() - 1);
                level.len() - 1
            }
        };
        if !leaf || directory {
            level[i].directory = true;
        }
        place.push(i);
        level = &mut level[i].children;
    }
    Some(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ERRORH-1: a missing internal path is handled without indexing or panicking.
    #[test]
    fn entry_rejects_missing_path_components() {
        let mut entries = vec![Entry::default()];
        assert!(entry(&mut entries, &[]).is_none());
        assert!(entry(&mut entries, &[1]).is_none());
        assert!(entry(&mut entries, &[0, 0]).is_none());
        assert!(entry(&mut entries, &[0]).is_some());
    }

    fn names(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| {
                let name = if e.directory {
                    format!("{}/", e.name)
                } else {
                    e.name.clone()
                };
                if e.children.is_empty() {
                    name
                } else {
                    format!("{name}({})", names(&e.children).join(" "))
                }
            })
            .collect()
    }

    #[test]
    fn notes_join_on_their_entry() {
        let src = "@startfiles\n<note>\nx\n</note>\n/a/b\n<note>\none\ntwo\n</note>\n\
                   <note>\nthree\n</note>\n@endfiles\n";
        let (diagram, d) = super::super::parse(src).lower();
        let d: Vec<_> = d.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(d, ["a note follows the path it describes"]);
        let crate::diagram::Diagram::TreeView(v) = diagram else {
            panic!("not a tree view")
        };
        let b = &v.entries[0].children[0];
        assert_eq!(b.description.as_deref(), Some("one two three"));
        assert_eq!(v.entries[0].description, None);
    }

    fn view(body: &str) -> (TreeView, Vec<String>) {
        let (diagram, d) = super::super::parse(&format!("@startfiles\n{body}@endfiles\n")).lower();
        let crate::diagram::Diagram::TreeView(v) = diagram else {
            panic!("not a tree view")
        };
        (v, d.into_iter().map(|d| d.message).collect())
    }

    #[test]
    fn indented_and_tree_output() {
        for (body, expected) in [
            (
                "my app/\n   src/\n\tmain/java/\n\t     App.java\n   \"a ## b.txt\"\n  build\n\
                 /my app/docs/\n    guide.md\nheader.h\n",
                "my app/(src/(main/(java/(App.java))) a ## b.txt build docs/(guide.md)) header.h",
            ),
            // `tree`, with its non-breaking spaces, and its heavy and ASCII forms.
            (
                ".\n├── src/\n│\u{a0}\u{a0} ├── a.ts\n│\u{a0}\u{a0} └── b.ts\n┣━━ c\n┗━━ d\n    ┃\n    \
                 ┗━━ e\n\n2 directories, 4 files\n",
                "src/(a.ts b.ts) c d/(e)",
            ),
            (
                "root\n|-- a\n|   `-- b\n`-- +page.svelte\n\n1 directory\n",
                "root/(a/(b) +page.svelte)",
            ),
            // Windows' `tree /f`, and `tree /f /a`.
            (
                "Folder PATH listing for volume OS\nVolume serial number is 12-AB\nC:.\n│   r.md\n│\n\
                 ├───bin\n│       a.exe\n│\n└───etc\n    └───empty\n",
                "r.md bin/(a.exe) etc/(empty/)",
            ),
            (
                "|   r.md\n+---bin\n|       a.exe\n\\---etc\n    +---x\n",
                "r.md bin/(a.exe) etc/(x/)",
            ),
        ] {
            let (v, d) = view(body);
            assert!(d.is_empty(), "{d:?}");
            assert_eq!(names(&v.entries).join(" "), expected);
        }
        assert_eq!(view("├──\n").1, ["expected a name after the branch"]);
    }

    #[test]
    fn annotated_names() {
        let (v, d) = view(
            "/a/b.md :::highlight ## read  me\nc icon(none)\nd <<todo>> #red ## x\n\
             e icon(:rocket:) ## y\nf#1.txt\n[icon *.kt <:gem:>]\ng icon(\n",
        );
        let b = &v.entries[0].children[0];
        assert!(b.highlighted());
        assert_eq!(b.description.as_deref(), Some("read  me"));
        assert_eq!(v.entries[1].shown_icon(true), None);
        let found: Vec<_> = v.entries[2..]
            .iter()
            .map(|e| (e.name.as_str(), e.description.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                ("d", Some("x")),
                ("e", Some("y")),
                ("f#1.txt", None),
                ("g", None)
            ]
        );
        assert_eq!(
            d,
            [
                "`<<todo>>` is not drawn in file trees; ignoring it",
                "`#red` is not drawn in file trees; ignoring it",
                "no icon is named `:rocket:`; drawing the default",
                "icon rules are not drawn; ignoring it",
                "expected `:::class`, `icon(name)`, or `## description`",
            ]
        );
    }

    #[test]
    fn paths() {
        let mut entries = Vec::new();
        let mut index = Index::new();
        let mut d = Vec::new();
        let r = TextRange::default();
        let mut add =
            |path: &str, d: &mut Vec<Diagnostic>| add(&mut entries, &mut index, path, r, d);
        assert_eq!(add("a/b.txt", &mut d), Some(vec![0, 0]));
        assert_eq!(add("a/c/", &mut d), Some(vec![0, 1]));
        assert_eq!(add("a/c/d", &mut d), Some(vec![0, 1, 0]));
        assert_eq!(add("e", &mut d), Some(vec![1]));
        // A file named again as a directory becomes one.
        assert_eq!(add("e/f", &mut d), Some(vec![1, 0]));
        assert_eq!(add("/", &mut d), None);
        assert_eq!(add("a//c/d", &mut d), Some(vec![0, 1, 0]));
        let deep = "x/".repeat(MAX_DEPTH + 1);
        assert_eq!(add(&deep, &mut d), None);
        assert_eq!(names(&entries), ["a/(b.txt c/(d))", "e/(f)"]);
        assert_eq!(d.len(), 1);
    }
}
