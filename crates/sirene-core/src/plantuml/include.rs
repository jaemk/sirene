//! The files a document includes (PPRE-6): where one is, what may be read, and which of its lines
//! an `!include` takes.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::preprocess::Line;

/// The largest file read, in bytes (PPRE-3).
const MAX_FILE: u64 = 16 << 20;

/// A file a diagram includes (PPRE-6), and what it looked like when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Included {
    path: PathBuf,
    /// Its modification time and length; `None` when there was no such file.
    stamp: Option<(SystemTime, u64)>,
}

impl Included {
    /// Made before the file is read, so a change during the read counts as one.
    pub(super) fn new(path: PathBuf) -> Included {
        let stamp = Self::stamp(&path);
        Included { path, stamp }
    }

    fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
        let meta = std::fs::metadata(path).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    }

    /// Where the file is: its name joined to the directory of the file that includes it.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the file was written, added, or removed since the diagram was read.
    pub fn changed(&self) -> bool {
        Self::stamp(&self.path) != self.stamp
    }
}

/// What an `!include` line names.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Place<'a> {
    /// A file, and the part of it after a `!`: a number, or an id.
    File(&'a str, Option<&'a str>),
    /// `<...>`: a file of a library that comes with PlantUML.
    Library(&'a str),
    Url,
}

impl<'a> Place<'a> {
    pub fn of(args: &'a str) -> Place<'a> {
        let name = args.trim().trim_matches('"').trim();
        if name.starts_with('<') {
            return Place::Library(name);
        }
        if name.contains("://") {
            return Place::Url;
        }
        match name.rsplit_once('!') {
            Some((file, part)) if !file.trim().is_empty() => {
                Place::File(file.trim(), Some(part.trim()))
            }
            _ => Place::File(name, None),
        }
    }
}

/// The text of the PlantUML file at `path`. Files with other extensions are not read, so a drawing
/// cannot hold the text of any file its reader has.
pub(super) fn read(path: &Path) -> Result<String, String> {
    if crate::diagram::Lang::of_path(path) != Some(crate::diagram::Lang::PlantUml) {
        return Err("only PlantUML files (.puml, .plantuml, .iuml, .pu) are included".into());
    }
    let failed = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => "no such file".to_owned(),
        std::io::ErrorKind::InvalidData => "it is not UTF-8 text".to_owned(),
        _ => e.to_string(),
    };
    let meta = std::fs::metadata(path).map_err(failed)?;
    if !meta.is_file() {
        return Err("it is not a file".to_owned());
    }
    if meta.len() > MAX_FILE {
        return Err("it is over 16 MiB".to_owned());
    }
    let text = std::fs::read_to_string(path).map_err(failed)?;
    let text = &text[crate::lines::bom_len(&text)..];
    Ok(crate::lines::lone_cr_as_lf(text).into_owned())
}

/// The path that is the same for every way to write the name of a file.
pub(super) fn identity(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

/// Whether `line` starts with `word`, in any case.
fn starts(line: &Line, word: &str) -> bool {
    let t = line.text.trim_start();
    !line.comment && (t.get(..word.len())).is_some_and(|start| start.eq_ignore_ascii_case(word))
}

/// The lines an `!include` takes of a file: those between the `@start` and `@end` lines of its first
/// block, of the block numbered `part` from 0, or of the one with `part` as its id (`@startuml(id=x)`).
/// A file with no `@start` line is taken whole. `None` when there is no such block.
pub(super) fn block(lines: Vec<Line>, part: Option<&str>) -> Option<Vec<Line>> {
    let mut opens = (lines.iter().enumerate()).filter(|(_, l)| starts(l, "@start"));
    let at = match part {
        None => match opens.next() {
            Some((i, _)) => i,
            None => return Some(lines),
        },
        Some(part) => {
            let number = part.parse::<usize>().ok();
            let mut found = opens.enumerate().filter(|(n, (_, l))| match number {
                Some(number) => *n == number,
                None => id(&l.text) == Some(part),
            });
            found.next()?.1.0
        }
    };
    let body = lines.into_iter().skip(at + 1);
    Some(body.take_while(|l| !starts(l, "@end")).collect())
}

/// The id of a `@startuml(id=x)` line.
fn id(line: &str) -> Option<&str> {
    let (_, inner) = line.split_once('(')?;
    let mut parts = inner.trim_end().trim_end_matches(')').split(',');
    parts
        .find_map(|p| p.trim().strip_prefix("id="))
        .map(str::trim)
}

/// The lines an `!includesub` takes of a file: those between each `!startsub name` line and the next
/// `!endsub`. `None` when there are none.
pub(super) fn sub(lines: Vec<Line>, name: &str) -> Option<Vec<Line>> {
    let mut out = Vec::new();
    let (mut inside, mut found) = (false, false);
    for line in lines {
        if starts(&line, "!startsub") {
            inside = line.text.trim()["!startsub".len()..].trim() == name;
            found |= inside;
        } else if starts(&line, "!endsub") {
            inside = false;
        } else if inside {
            out.push(line);
        }
    }
    found.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::split;
    use super::*;

    #[test]
    fn changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.puml");
        let missing = Included::new(path.clone());
        assert!(!missing.changed());
        std::fs::write(&path, "a").unwrap();
        assert!(missing.changed());
        let file = Included::new(path.clone());
        assert!(!file.changed() && file.path() == path);
        std::fs::write(&path, "ab").unwrap();
        assert!(file.changed());
        std::fs::remove_file(&path).unwrap();
        assert!(file.changed());
    }

    #[test]
    fn places() {
        assert_eq!(Place::of("a/b.puml"), Place::File("a/b.puml", None));
        assert_eq!(Place::of(" \"a b.puml\" "), Place::File("a b.puml", None));
        assert_eq!(Place::of("b.puml!2"), Place::File("b.puml", Some("2")));
        assert_eq!(Place::of("b.puml!ID"), Place::File("b.puml", Some("ID")));
        assert_eq!(
            Place::of("<awslib/AWSCommon>"),
            Place::Library("<awslib/AWSCommon>")
        );
        assert_eq!(Place::of("https://a.b/c.puml"), Place::Url);
    }

    #[test]
    fn blocks_and_subs() {
        let text = |lines: Option<Vec<Line>>| {
            lines.map(|l| {
                l.iter()
                    .map(|l| l.text.clone())
                    .collect::<Vec<_>>()
                    .join(",")
            })
        };
        let of = |src: &str, part| text(block(split(src), part));
        assert_eq!(of("a\nb\n", None).as_deref(), Some("a,b"));
        assert_eq!(of("a\n", Some("0")), None);
        let src =
            "x\n@startuml\na\n@enduml\ny\n@startuml(id=two)\nb\n@enduml\n@startuml(id=3)\nc\n";
        assert_eq!(of(src, None).as_deref(), Some("a"));
        assert_eq!(of(src, Some("1")).as_deref(), Some("b"));
        assert_eq!(of(src, Some("two")).as_deref(), Some("b"));
        assert_eq!(of(src, Some("2")).as_deref(), Some("c"));
        assert_eq!(of(src, Some("3")), None);
        assert_eq!(of(src, Some("one")), None);
        let src =
            "a\n!startsub X\nb\n!endsub\nc\n!startsub Y\nd\n!endsub\n!startsub X\ne\n!endsub\n";
        assert_eq!(text(sub(split(src), "X")).as_deref(), Some("b,e"));
        assert_eq!(text(sub(split(src), "Z")), None);
    }
}
