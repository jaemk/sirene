//! The C4-PlantUML library (PPRE-5). `!include <C4/C4_Container>`, or the library's file by its URL
//! or a path, reads no file: the library's macros are built in, and each call becomes the lines of
//! a component diagram.

use std::collections::HashMap;

use unicode_width::UnicodeWidthStr;

/// How wide a line of text may be before it wraps, in columns: a little under the 200 pixels at
/// which the library wraps, and at which images wrap the labels of elements and links.
const WRAP: usize = 26;
/// The longest color and tag names that are read, in bytes, so kept styles stay small.
const MAX_NAME: usize = 64;

/// The library's files, without `.puml`, and whether the file numbers relations. `C4_Sequence` is
/// not among them: its macros draw another kind of diagram.
const FILES: [(&str, bool); 6] = [
    ("C4", false),
    ("C4_Context", false),
    ("C4_Container", false),
    ("C4_Component", false),
    ("C4_Deployment", false),
    ("C4_Dynamic", true),
];

/// Macros that change nothing sirene draws: the person's icon, the sketch style, and the like.
const QUIET: [&str; 10] = [
    "C4VersionDetails",
    "HIDE_PERSON_SPRITE",
    "HIDE_STEREOTYPE",
    "LAYOUT_AS_SKETCH",
    "SET_SKETCH_STYLE",
    "SHOW_ELEMENT_TYPE",
    "SHOW_PERSON_OUTLINE",
    "SHOW_PERSON_PORTRAIT",
    "SHOW_PERSON_SPRITE",
    "SetDefaultLegendEntries",
];

/// Macros that add a legend, and so leave the stereotypes out of the elements.
const LEGENDS: [&str; 4] = [
    "LAYOUT_WITH_LEGEND",
    "SHOW_DYNAMIC_LEGEND",
    "SHOW_FLOATING_LEGEND",
    "SHOW_LEGEND",
];

/// The macros whose arguments are a tag or element name and then its fill, text, and border
/// colors.
const TAGS: [&str; 13] = [
    "AddBoundaryTag",
    "AddComponentTag",
    "AddContainerTag",
    "AddElementTag",
    "AddExternalComponentTag",
    "AddExternalContainerTag",
    "AddExternalPersonTag",
    "AddExternalSystemTag",
    "AddNodeTag",
    "AddPersonTag",
    "AddSystemTag",
    "UpdateBoundaryStyle",
    "UpdateElementStyle",
];

/// The file of the library that an `!include` of `path` names, as whether it numbers relations.
pub(super) fn file(path: &str) -> Option<bool> {
    let path = path.trim().trim_matches(['<', '>', '"']);
    let name = path.rsplit(['/', '\\']).next()?;
    let name = name.strip_suffix(".puml").unwrap_or(name);
    FILES
        .iter()
        .find(|(f, _)| f.eq_ignore_ascii_case(name))
        .map(|&(_, numbered)| numbered)
}

/// The arguments of a macro call, those given by name (`$tags="v2"`) apart.
#[derive(Debug, Default)]
pub(super) struct Args {
    pub positional: Vec<String>,
    pub named: Vec<(String, String)>,
}

impl Args {
    /// Argument `i`, or the one named `name`; empty when it is not given.
    fn get(&self, i: usize, name: &str) -> &str {
        let named = self.named.iter().rev().find(|(n, _)| n == name);
        named
            .map(|(_, v)| v)
            .or_else(|| self.positional.get(i))
            .map_or("", |v| v.trim())
    }
}

/// What a macro call came to.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Drawn {
    pub lines: Vec<String>,
    /// Why the call draws nothing.
    pub error: Option<String>,
    /// What of the call is not drawn.
    pub warning: Option<&'static str>,
}

impl Drawn {
    fn line(s: impl Into<String>) -> Drawn {
        Drawn {
            lines: vec![s.into()],
            ..Drawn::default()
        }
    }
}

/// The colors and line that an element, a tag, or a relation is drawn with.
#[derive(Debug, Clone, Default)]
struct Look {
    fill: Option<String>,
    text: Option<String>,
    border: Option<String>,
    /// `dashed`, `dotted`, or `bold`.
    line: Option<&'static str>,
}

impl Look {
    /// `self`, with what it leaves open taken from `other`.
    fn or(self, other: &Look) -> Look {
        Look {
            fill: self.fill.or_else(|| other.fill.clone()),
            text: self.text.or_else(|| other.text.clone()),
            border: self.border.or_else(|| other.border.clone()),
            line: self.line.or(other.line),
        }
    }

    /// The inline style (PSKIN-4), empty or with a space after it.
    fn spec(&self) -> String {
        let named = |key: &str, c: &Option<String>| c.as_ref().map(|c| format!("{key}{c}"));
        let parts: Vec<String> = [
            named("", &self.fill),
            named("line:", &self.border),
            named("text:", &self.text),
            self.line.map(|l| format!("line.{l}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            String::new()
        } else {
            format!("#{} ", parts.join(";"))
        }
    }
}

/// `value` as a color without its `#`, if it is one name or code.
fn color(value: &str) -> Option<String> {
    let c = value.trim_start_matches('#');
    let word = !c.is_empty() && c.len() <= MAX_NAME && c.chars().all(|c| c.is_ascii_alphanumeric());
    word.then(|| c.to_owned())
}

/// The `[[url]]` of an element or relation with a space after it, or nothing without a URL. What
/// would end it, or be read as its tooltip or text, is percent-encoded.
fn link(url: &str) -> String {
    let mut out = String::new();
    for c in url.chars() {
        match c {
            '[' | ']' | '{' | '}' | '"' | '<' | '>' => out.push_str(&format!("%{:02X}", c as u32)),
            c if c.is_whitespace() => out.push_str("%20"),
            c => out.push(c),
        }
    }
    if out.is_empty() {
        out
    } else {
        format!("[[{out}]] ")
    }
}

/// The line `DashedLine()`, `"dotted"`, and the like name.
fn line_style(value: &str) -> Option<&'static str> {
    let value = value.to_ascii_lowercase();
    ["dashed", "dotted", "bold"]
        .into_iter()
        .find(|l| value.starts_with(l))
}

/// A kind of element: the macro's name, the name of its stereotype, and its colors, then those
/// of the `_Ext` form.
struct Kind {
    call: &'static str,
    word: &'static str,
    colors: (&'static str, &'static str, &'static str),
    external: (&'static str, &'static str),
}

const KINDS: [Kind; 4] = [
    Kind {
        call: "Person",
        word: "person",
        colors: ("08427B", "073B6F", "FFFFFF"),
        external: ("686868", "8A8A8A"),
    },
    Kind {
        call: "System",
        word: "system",
        colors: ("1168BD", "3C7FC0", "FFFFFF"),
        external: ("999999", "8A8A8A"),
    },
    Kind {
        call: "Container",
        word: "container",
        colors: ("438DD5", "3C7FC0", "FFFFFF"),
        external: ("B3B3B3", "A6A6A6"),
    },
    Kind {
        call: "Component",
        word: "component",
        colors: ("85BBF0", "78A8D8", "000000"),
        external: ("CCCCCC", "BFBFBF"),
    },
];

/// The kind, element keyword, and stereotype of an element macro (`ContainerDb_Ext`), and whether
/// it is external.
fn element(name: &str) -> Option<(&'static Kind, &'static str, bool)> {
    let (base, external) = match name.strip_suffix("_Ext") {
        Some(b) => (b, true),
        None => (name, false),
    };
    let (base, shape) = if let Some(b) = base.strip_suffix("Db") {
        (b, "database")
    } else if let Some(b) = base.strip_suffix("Queue") {
        (b, "queue")
    } else {
        (base, "rectangle")
    };
    let kind = KINDS.iter().find(|k| k.call == base)?;
    match (kind.word, shape) {
        ("person", "rectangle") => Some((kind, "person", external)),
        ("person", _) => None,
        _ => Some((kind, shape, external)),
    }
}

/// The type shown for a boundary macro.
fn boundary(name: &str) -> Option<&'static str> {
    Some(match name {
        "Boundary" => "",
        "Enterprise_Boundary" => "Enterprise",
        "System_Boundary" => "System",
        "Container_Boundary" => "Container",
        _ => return None,
    })
}

fn is_node(name: &str) -> bool {
    let name = name.strip_prefix("Deployment_").unwrap_or(name);
    matches!(name, "Node" | "Node_L" | "Node_R")
}

/// A relation macro: `Rel`, `BiRel`, or `RelIndex`, with a direction or `_Back` or `_Neighbor`.
struct Relation {
    /// Whether its first argument is its number.
    index: bool,
    arrow: String,
}

fn relation(name: &str) -> Option<Relation> {
    let (rest, both, index) = if let Some(r) = name.strip_prefix("BiRel") {
        (r, true, false)
    } else if let Some(r) = name.strip_prefix("RelIndex") {
        (r, false, true)
    } else {
        (name.strip_prefix("Rel")?, false, false)
    };
    let (back, shaft) = match rest {
        "" => (false, "--"),
        "_Back" => (true, "--"),
        "_Neighbor" => (false, "-"),
        "_Back_Neighbor" => (true, "-"),
        _ => (false, direction(rest.strip_prefix('_')?)?),
    };
    let left = if both || back { "<" } else { "" };
    let right = if back { "" } else { ">" };
    Some(Relation {
        index,
        arrow: format!("{left}{shaft}{right}"),
    })
}

/// The arrow shaft of a direction: `D`, `Down`, and the others.
fn direction(name: &str) -> Option<&'static str> {
    Some(match name {
        "D" | "Down" => "-down-",
        "U" | "Up" => "-up-",
        "L" | "Left" => "-left-",
        "R" | "Right" => "-right-",
        _ => return None,
    })
}

/// Whether the line `t` leaves the stereotypes out, as `HIDE_STEREOTYPE()` does.
pub(super) fn hides_stereotypes(t: &str) -> bool {
    let mut words = t.split_whitespace();
    let mut next = |w: &str| words.next().is_some_and(|t| t.eq_ignore_ascii_case(w));
    next("hide") && next("stereotype") && words.next().is_none()
}

/// Whether `name` is a macro of the library.
pub(super) fn is_macro(name: &str) -> bool {
    element(name).is_some()
        || boundary(name).is_some()
        || is_node(name)
        || relation(name).is_some()
        || name
            .strip_prefix("Lay_")
            .is_some_and(|d| d == "Distance" || direction(d).is_some())
        || QUIET.contains(&name)
        || LEGENDS.contains(&name)
        || TAGS.contains(&name)
        || boundary_style(name)
        || matches!(
            name,
            "LAYOUT_LEFT_RIGHT"
                | "LAYOUT_LANDSCAPE"
                | "LAYOUT_TOP_DOWN"
                | "UpdateLegendTitle"
                | "UpdateRelStyle"
                | "AddRelTag"
                | "SetPropertyHeader"
                | "WithoutPropertyHeader"
                | "AddProperty"
                | "increment"
                | "setIndex"
        )
}

/// `UpdateContainerBoundaryStyle` and its like, which take no name.
fn boundary_style(name: &str) -> bool {
    name.strip_prefix("Update")
        .and_then(|n| n.strip_suffix("Style"))
        .is_some_and(|n| {
            n != "Boundary" && boundary(&n.replacen("Boundary", "_Boundary", 1)).is_some()
        })
}

/// `text` wrapped at [`WRAP`] columns, its own line breaks (`\n`) kept and its tabs (`\t`) spaces.
fn wrap(text: &str) -> Vec<String> {
    let text = (text.replace('\n', "\\n").replace("\\t", " ")).replace('"', "<U+0022>");
    let mut out = Vec::new();
    for part in text.split("\\n") {
        let mut line = String::new();
        let mut width = 0;
        for word in part.split_whitespace() {
            let w = word.replace("<U+0022>", "'").width();
            if width > 0 && width + 1 + w > WRAP {
                out.push(std::mem::take(&mut line));
                width = 0;
            }
            if width > 0 {
                line.push(' ');
                width += 1;
            }
            line.push_str(word);
            width += w;
        }
        out.push(line);
    }
    out
}

/// `lines`, each between two of `mark`, unless it is blank or has a pair of its own. One `mark`
/// alone in a line is text (`api***`), so its characters are written by their codes.
fn marked(lines: Vec<String>, mark: &str) -> impl Iterator<Item = String> {
    let one = &mark[..1];
    let code = format!("<U+{:04X}>", mark.as_bytes()[0]);
    lines
        .into_iter()
        .map(move |l| match l.matches(mark).count() {
            _ if l.is_empty() => l,
            0 => format!("{mark}{l}{mark}"),
            1 => format!("{mark}{}{mark}", l.replace(one, &code)),
            _ => l,
        })
}

/// The text of an element or relation: its label in bold, `[detail]` in italics, and the
/// description under a blank line.
fn text(label: &str, detail: &str, description: &str) -> String {
    let mut lines: Vec<String> = marked(wrap(label), "**").collect();
    if !detail.is_empty() {
        lines.extend(marked(wrap(&format!("[{detail}]")), "//"));
    }
    if !description.is_empty() {
        lines.push(String::new());
        lines.extend(wrap(description));
    }
    lines.join("\\n")
}

/// The state of the library while a document's macros are expanded.
#[derive(Debug)]
pub(super) struct Library {
    /// Whether relations are numbered (`C4_Dynamic`).
    pub numbered: bool,
    /// The number of the next relation, and the last one given.
    index: i64,
    last: i64,
    /// Whether elements show their kind (`«container»`): not when a legend does.
    stereotypes: bool,
    legend: bool,
    legend_title: Option<String>,
    /// The rows of the legend: the kinds and tags drawn, in order, each in its colors.
    used: Vec<(String, String)>,
    /// Looks by tag, or by element or boundary name.
    looks: HashMap<String, Look>,
    relations: Look,
    relation_tags: HashMap<String, Look>,
}

impl Library {
    /// The library for the document `src`.
    pub fn new(src: &str) -> Library {
        let hidden = src.lines().map(str::trim).any(|l| {
            hides_stereotypes(l)
                || LEGENDS
                    .iter()
                    .chain(&["HIDE_STEREOTYPE"])
                    .any(|m| l.strip_prefix(m).is_some_and(|rest| rest.starts_with('(')))
        });
        Library {
            numbered: false,
            index: 1,
            last: 1,
            stereotypes: !hidden,
            legend: false,
            legend_title: None,
            used: Vec::new(),
            looks: HashMap::new(),
            relations: Look::default(),
            relation_tags: HashMap::new(),
        }
    }

    /// The lines that the call `name(args)` draws; `name` is a macro ([`is_macro`]).
    pub fn call(&mut self, name: &str, args: &Args) -> Drawn {
        if let Some((kind, shape, external)) = element(name) {
            return self.element(name, kind, shape, external, args);
        }
        if let Some(word) = boundary(name) {
            let own = name == "Boundary";
            let detail = if own { args.get(2, "type") } else { word };
            let (tags, url, about) = if own { (3, 4, 5) } else { (2, 3, 4) };
            let look = Look {
                line: Some("dashed"),
                ..Look::default()
            };
            let look = self.look(args.get(tags, "tags"), &[name, "boundary"], &look);
            let url = link(args.get(url, "link"));
            return container(name, args, detail, args.get(about, "descr"), &look, &url);
        }
        if is_node(name) {
            let look = self.look(args.get(5, "tags"), &["node"], &Look::default());
            let (detail, about) = (args.get(2, "type"), args.get(3, "descr"));
            let url = link(args.get(6, "link"));
            return container(name, args, detail, about, &look, &url);
        }
        if let Some(r) = relation(name) {
            return self.relation(name, &r, args);
        }
        if let Some(way) = name.strip_prefix("Lay_") {
            let (a, b) = (args.get(0, "from"), args.get(1, "to"));
            if a.is_empty() || b.is_empty() {
                return missing(name, "two aliases");
            }
            let shaft = match direction(way) {
                Some(d) => d.trim_start_matches('-').to_owned(),
                None => {
                    let n = args.get(2, "distance").parse::<usize>().unwrap_or(0);
                    "-".repeat(n.min(10) + 1)
                }
            };
            return Drawn::line(format!("{a} -[hidden]{shaft} {b}"));
        }
        if TAGS.contains(&name) {
            let key = args.get(
                0,
                if name.starts_with("Add") {
                    "tagStereo"
                } else {
                    "elementName"
                },
            );
            let key = if key.is_empty() && name == "UpdateBoundaryStyle" {
                "boundary"
            } else {
                key
            };
            if key.len() <= MAX_NAME {
                self.looks.insert(key.to_owned(), look_of(args, 1));
            }
            return Drawn::default();
        }
        if boundary_style(name) {
            let key = name
                .trim_start_matches("Update")
                .trim_end_matches("Style")
                .replacen("Boundary", "_Boundary", 1);
            self.looks.insert(key, look_of(args, 0));
            return Drawn::default();
        }
        if LEGENDS.contains(&name) {
            self.legend = true;
            return Drawn::default();
        }
        match name {
            "LAYOUT_LEFT_RIGHT" | "LAYOUT_LANDSCAPE" => {
                return Drawn::line("left to right direction");
            }
            "LAYOUT_TOP_DOWN" => return Drawn::line("top to bottom direction"),
            "UpdateLegendTitle" => {
                self.legend_title = Some(wrap(args.get(0, "newTitle")).join(" "));
            }
            "UpdateRelStyle" | "AddRelTag" => {
                let tag = name == "AddRelTag";
                let i = usize::from(tag);
                let look = Look {
                    text: color(args.get(i, "textColor")),
                    border: color(args.get(i + 1, "lineColor")),
                    line: line_style(args.get(i + 2, "lineStyle")),
                    fill: None,
                };
                let key = args.get(0, "tagStereo");
                if !tag {
                    self.relations = look;
                } else if key.len() <= MAX_NAME {
                    self.relation_tags.insert(key.to_owned(), look);
                }
            }
            "increment" => {
                self.last = self.index;
                self.index += args.get(0, "offset").parse::<i32>().map_or(1, i64::from);
            }
            "setIndex" => {
                self.last = self.index;
                if let Ok(n) = args.get(0, "new_index").parse::<i32>() {
                    self.index = i64::from(n);
                }
            }
            "AddProperty" => {
                return Drawn {
                    warning: Some("the properties of C4 elements are not drawn"),
                    ..Drawn::default()
                };
            }
            _ => {}
        }
        Drawn::default()
    }

    /// The look that `tags` (`a+b`, the first one winning) and the names of `kinds` give, over
    /// `base`.
    fn look(&self, tags: &str, kinds: &[&str], base: &Look) -> Look {
        tags.split('+')
            .map(str::trim)
            .chain(kinds.iter().copied())
            .filter_map(|t| self.looks.get(t))
            .fold(Look::default(), |look, l| look.or(l))
            .or(base)
    }

    fn element(
        &mut self,
        name: &str,
        kind: &Kind,
        shape: &str,
        external: bool,
        args: &Args,
    ) -> Drawn {
        let (alias, label) = (args.get(0, "alias"), args.get(1, "label"));
        if alias.is_empty() || label.is_empty() {
            return missing(name, "an alias and a label");
        }
        // People and systems have no technology, but may have a type.
        let plain = matches!(kind.word, "person" | "system");
        let (detail, about, tags, url) = if plain {
            (
                args.get(6, "type"),
                args.get(2, "descr"),
                args.get(4, "tags"),
                args.get(5, "link"),
            )
        } else {
            (
                args.get(2, "techn"),
                args.get(3, "descr"),
                args.get(5, "tags"),
                args.get(6, "link"),
            )
        };
        let word = if external {
            format!("external_{}", kind.word)
        } else {
            kind.word.to_owned()
        };
        let (mut fill, mut border, text_color) = kind.colors;
        if external {
            (fill, border) = kind.external;
        }
        let base = Look {
            fill: Some(fill.to_owned()),
            text: Some(text_color.to_owned()),
            border: Some(border.to_owned()),
            line: None,
        };
        let style = self.look(tags, &[&word], &base);
        self.show(&word.replace('_', " "), &self.look("", &[&word], &base));
        for tag in tags.split('+').map(str::trim) {
            if let Some(l) = self.looks.get(tag).cloned() {
                self.show(tag, &l);
            }
        }
        let stereotype = if self.stereotypes {
            format!("<<{word}>> ")
        } else {
            String::new()
        };
        let line = format!(
            "{shape} \"{}\" as {alias} {stereotype}{}{}",
            text(label, detail, about),
            style.spec(),
            link(url)
        );
        Drawn::line(line.trim_end())
    }

    /// Adds `name` to the legend, once.
    fn show(&mut self, name: &str, look: &Look) {
        if let Some(fill) = &look.fill
            && !self.used.iter().any(|(n, _)| n == name)
        {
            let text = match &look.text {
                Some(c) => format!("<color:#{c}>{name}</color>"),
                None => name.to_owned(),
            };
            self.used
                .push((name.to_owned(), format!("|<#{fill}> {text} |")));
        }
    }

    fn relation(&mut self, name: &str, r: &Relation, args: &Args) -> Drawn {
        let i = usize::from(r.index);
        let (from, to) = (args.get(i, "from"), args.get(i + 1, "to"));
        if from.is_empty() || to.is_empty() {
            return missing(name, "two aliases");
        }
        let given = if r.index {
            args.get(0, "e_index")
        } else {
            args.get(8, "index")
        };
        let number = if self.numbered || !given.is_empty() {
            format!("{}: ", self.number(given))
        } else {
            String::new()
        };
        let label = format!("{number}{}", args.get(i + 2, "label"));
        let words = text(
            label.trim(),
            args.get(i + 3, "techn"),
            args.get(i + 4, "descr"),
        );
        let look = (args.get(i + 6, "tags").split('+'))
            .filter_map(|t| self.relation_tags.get(t.trim()))
            .fold(Look::default(), |look, l| look.or(l))
            .or(&self.relations);
        let url = link(args.get(i + 7, "link"));
        let line = format!("{from} {} {to} {}{url}", r.arrow, look.spec());
        let line = line.trim_end();
        Drawn::line(if words.is_empty() {
            line.to_owned()
        } else {
            format!("{line} : {words}")
        })
    }

    /// The number that `given` is: `Index()`, `LastIndex()`, `SetIndex(5)`, or itself; the next
    /// one when it is empty.
    fn number(&mut self, given: &str) -> String {
        let (name, args) = match given.split_once('(') {
            Some((name, args)) => (name.trim(), args.trim_end_matches(')')),
            None if given.is_empty() => ("Index", ""),
            None => return given.to_owned(),
        };
        let mut numbers = args
            .split(',')
            .map(|a| a.trim().parse::<i32>().ok().map(i64::from));
        let mut next = || numbers.next().flatten();
        match name {
            "LastIndex" => {}
            "SetIndex" => {
                self.last = next().unwrap_or(self.index);
                self.index = self.last + next().unwrap_or(1);
            }
            "Index" => {
                self.last = self.index;
                self.index += next().unwrap_or(1);
            }
            _ => return given.to_owned(),
        }
        self.last.to_string()
    }

    /// The lines before the end of a diagram: the legend, when a macro asked for one.
    pub fn finish(&mut self) -> Vec<String> {
        let used = std::mem::take(&mut self.used);
        if !std::mem::take(&mut self.legend) || used.is_empty() {
            return Vec::new();
        }
        let title = self.legend_title.as_deref().unwrap_or("Legend");
        let mut out = vec!["legend right".to_owned(), format!("**{title}**")];
        out.extend(used.into_iter().map(|(_, row)| row));
        out.push("endlegend".to_owned());
        out
    }
}

/// The fill, text, and border colors of a style macro, the first of them argument `i`.
fn look_of(args: &Args, i: usize) -> Look {
    Look {
        fill: color(args.get(i, "bgColor")),
        text: color(args.get(i + 1, "fontColor")),
        border: color(args.get(i + 2, "borderColor")),
        line: line_style(args.get(usize::MAX, "borderStyle")),
    }
}

/// A boundary or deployment node, which holds the elements of the braces after it.
fn container(name: &str, args: &Args, detail: &str, about: &str, look: &Look, url: &str) -> Drawn {
    let (alias, label) = (args.get(0, "alias"), args.get(1, "label"));
    if alias.is_empty() || label.is_empty() {
        return missing(name, "an alias and a label");
    }
    let line = format!(
        "rectangle \"{}\" as {alias} {}{url}",
        text(label, detail, about),
        look.spec()
    );
    Drawn::line(line.trim_end())
}

fn missing(name: &str, what: &str) -> Drawn {
    Drawn {
        error: Some(format!("`{name}` needs {what}")),
        ..Drawn::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of a C4 document after its macros are expanded, without the first and last.
    fn lines(body: &str) -> Vec<String> {
        let src = format!("@startuml\n!include <C4/C4_Container>\n{body}\n@enduml\n");
        let e = super::super::preprocess::expand(&src, None).unwrap();
        assert!(e.diagnostics.is_empty(), "{body}: {:?}", e.diagnostics);
        let all: Vec<&str> = e.text.lines().collect();
        assert_eq!((all[0], all[all.len() - 1]), ("@startuml", "@enduml"));
        all[1..all.len() - 1]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    fn messages(src: &str) -> Vec<String> {
        let e = super::super::preprocess::expand(src, None).unwrap();
        e.diagnostics.into_iter().map(|d| d.message).collect()
    }

    #[test]
    fn the_files_of_the_library() {
        for (path, numbered) in [
            ("<C4/C4_Container>", false),
            ("<c4/C4_Context.puml>", false),
            ("<C4/C4_Dynamic>", true),
            ("C4_Component.puml", false),
            (
                "https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Deployment.puml",
                false,
            ),
        ] {
            assert_eq!(file(path), Some(numbered), "{path}");
        }
        for path in [
            "<C4/C4_Sequence>",
            "x.puml",
            "<awslib/AWSCommon>",
            "",
            "C4_Container/x",
        ] {
            assert_eq!(file(path), None, "{path}");
        }
    }

    #[test]
    fn elements() {
        assert_eq!(
            lines("Person(u, \"User\", \"Pays, and reads\")\nPerson_Ext(v, Visitor)"),
            [
                "person \"**User**\\n\\nPays, and reads\" as u <<person>> #08427B;line:073B6F;text:FFFFFF",
                "person \"**Visitor**\" as v <<external_person>> #686868;line:8A8A8A;text:FFFFFF",
            ]
        );
        assert_eq!(
            lines("ContainerDb(db, \"Store\", \"Postgres\", \"Users\")\nComponentQueue_Ext(q, Q)"),
            [
                "database \"**Store**\\n//[Postgres]//\\n\\nUsers\" as db <<container>> #438DD5;line:3C7FC0;text:FFFFFF",
                "queue \"**Q**\" as q <<external_component>> #CCCCCC;line:BFBFBF;text:000000",
            ]
        );
        // Text wraps, and a quotation mark does not end it.
        assert_eq!(
            lines(r#"System(s, "S", 'Says "hello" to each of the people who sign in')"#),
            [
                "rectangle \"**S**\\n\\nSays <U+0022>hello<U+0022> to each of\\nthe people who sign in\" as s <<system>> #1168BD;line:3C7FC0;text:FFFFFF"
            ]
        );
    }

    #[test]
    fn markers_in_text_are_text() {
        // A tab is a space, and `***` or a URL does not end the bold or italic around it.
        assert_eq!(
            lines(r#"Node(n, "api***\tx8", "http://a.b")"#),
            [
                "rectangle \"**api<U+002A><U+002A><U+002A> x8**\\n//[http:<U+002F><U+002F>a.b]//\" as n"
            ]
        );
        // Text with styles of its own keeps them.
        assert_eq!(
            lines(r#"Node(n, "an **old** node")"#),
            ["rectangle \"an **old** node\" as n"]
        );
    }

    #[test]
    fn boundaries_and_nodes_hold_elements() {
        assert_eq!(
            lines("System_Boundary(c, \"Bank\") {\n}\nBoundary(b, \"B\", $type=\"zone\"){\n}"),
            [
                "rectangle \"**Bank**\\n//[System]//\" as c #line.dashed {",
                "}",
                "rectangle \"**B**\\n//[zone]//\" as b #line.dashed {",
                "}",
            ]
        );
        assert_eq!(
            lines("Deployment_Node(n, \"Web\", \"Ubuntu\") {\n}\nNode(m, \"M\")"),
            [
                "rectangle \"**Web**\\n//[Ubuntu]//\" as n {",
                "}",
                "rectangle \"**M**\" as m",
            ]
        );
    }

    /// As after a procedure's call, the text after a macro belongs to the last line it draws.
    #[test]
    fn text_after_a_macro() {
        assert_eq!(
            lines("Node(m, \"M\") #pink\nNode(n, \"N\") $t {\n}\nRel(m, n, \"\") : go"),
            [
                "rectangle \"**M**\" as m #pink",
                "rectangle \"**N**\" as n $t {",
                "}",
                "m --> n : go",
            ]
        );
        let start = "@startuml\n!include <C4/C4_Container>\n";
        assert_eq!(
            messages(&format!("{start}SHOW_LEGEND() zq\nPerson(a) zq\n@enduml\n")),
            [
                "unexpected `zq` after `SHOW_LEGEND(...)`",
                "`Person` needs an alias and a label",
            ]
        );
    }

    #[test]
    fn relations_and_layout() {
        for (call, line) in [
            (
                "Rel(a, b, \"Uses\", \"HTTPS\")",
                "a --> b : **Uses**\\n//[HTTPS]//",
            ),
            ("Rel(a, b, \"\")", "a --> b"),
            ("BiRel(a, b, \"Syncs\")", "a <--> b : **Syncs**"),
            ("Rel_Back(a, b, \"x\")", "a <-- b : **x**"),
            ("Rel_Neighbor(a, b, \"x\")", "a -> b : **x**"),
            ("Rel_Back_Neighbor(a, b, \"x\")", "a <- b : **x**"),
            ("Rel_D(a, b, \"x\")", "a -down-> b : **x**"),
            ("BiRel_Left(a, b, \"x\")", "a <-left-> b : **x**"),
            ("RelIndex(7, a, b, \"x\")", "a --> b : **7: x**"),
            ("Lay_R(a, b)", "a -[hidden]right- b"),
            ("Lay_Distance(a, b, 2)", "a -[hidden]--- b"),
            ("LAYOUT_LEFT_RIGHT()", "left to right direction"),
        ] {
            assert_eq!(lines(call), [line], "{call}");
        }
        assert_eq!(lines("SHOW_PERSON_OUTLINE()\nLAYOUT_AS_SKETCH()"), [""; 0]);
    }

    #[test]
    fn dynamic_diagrams_number_relations() {
        let src = "@startuml\n!include <C4/C4_Dynamic>\nRel(a, b, \"x\")\nRel(b, c, \"y\")\n\
                   RelIndex(LastIndex(), b, d, \"z\")\nsetIndex(9)\nRel(a, d, \"w\")\n\
                   RelIndex(SetIndex(5), a, b, \"v\")\nRel(a, b, \"u\")\n@enduml\n";
        let e = super::super::preprocess::expand(src, None).unwrap();
        let labels: Vec<&str> = e
            .text
            .lines()
            .filter_map(|l| l.split("**").nth(1))
            .collect();
        assert_eq!(labels, ["1: x", "2: y", "2: z", "9: w", "5: v", "6: u"]);
    }

    #[test]
    fn tags_and_styles_change_colors() {
        assert_eq!(
            lines(
                "AddElementTag(\"new\", $bgColor=\"#green\", $borderStyle=DashedLine())\n\
                 UpdateElementStyle(\"system\", $fontColor=\"black\", $bgColor=\"#pink\")\n\
                 AddRelTag(\"async\", $textColor=\"red\", $lineColor=\"#red\", $lineStyle=DottedLine())\n\
                 System(s, \"S\", $tags=\"new+old\")\nSystem(t, \"T\")\n\
                 Rel(s, t, \"x\", $tags=\"async\")"
            ),
            [
                "rectangle \"**S**\" as s <<system>> #green;line:3C7FC0;text:black;line.dashed",
                "rectangle \"**T**\" as t <<system>> #pink;line:3C7FC0;text:black",
                "s --> t #line:red;text:red;line.dotted : **x**",
            ]
        );
    }

    #[test]
    fn a_legend_shows_the_kinds_drawn() {
        assert_eq!(
            lines("System(s, \"S\")\nPerson_Ext(p, \"P\")\nSystem(t, \"T\")\nSHOW_LEGEND()"),
            [
                "rectangle \"**S**\" as s #1168BD;line:3C7FC0;text:FFFFFF",
                "person \"**P**\" as p #686868;line:8A8A8A;text:FFFFFF",
                "rectangle \"**T**\" as t #1168BD;line:3C7FC0;text:FFFFFF",
                "legend right",
                "**Legend**",
                "|<#1168BD> <color:#FFFFFF>system</color> |",
                "|<#686868> <color:#FFFFFF>external person</color> |",
                "endlegend",
            ]
        );
    }

    #[test]
    fn stereotypes_can_be_hidden() {
        for hide in ["hide stereotype", "Hide  Stereotype", "HIDE_STEREOTYPE()"] {
            assert_eq!(
                lines(&format!("{hide}\nSystem(s, \"S\")")),
                ["rectangle \"**S**\" as s #1168BD;line:3C7FC0;text:FFFFFF"],
                "{hide}"
            );
        }
    }

    #[test]
    fn macros_run_with_the_rest_of_the_preprocessor() {
        // Variables, conditions, and the document's own procedures.
        assert_eq!(
            lines(
                "!$name = \"Shop\"\n!procedure $sys($a, $l)\nSystem($a, $l)\n!endprocedure\n\
                 $sys(s, $name)\n!if (1 == 2)\nSystem(no, \"No\")\n!endif"
            ),
            ["rectangle \"**Shop**\" as s <<system>> #1168BD;line:3C7FC0;text:FFFFFF"]
        );
        // A name of the library is only text when the library is not included, or after a word.
        let src = "@startuml\n!$x = 1\nSystem(a, \"A\")\n@enduml\n";
        assert!(
            super::super::preprocess::expand(src, None)
                .unwrap()
                .text
                .contains("System(a, \"A\")")
        );
        assert_eq!(lines("note as n\nSystem (old)\nend note").len(), 3);
    }

    #[test]
    fn what_is_wrong_or_not_drawn_is_reported() {
        let doc = |body: &str| format!("@startuml\n!include <C4/C4_Component>\n{body}\n@enduml\n");
        assert_eq!(
            messages(&doc("System(a)")),
            ["`System` needs an alias and a label"]
        );
        assert_eq!(messages(&doc("Rel(a)")), ["`Rel` needs two aliases"]);
        assert_eq!(
            messages(&doc("AddProperty(\"a\", \"b\")\nSystem(a, \"A\")")),
            ["the properties of C4 elements are not drawn"]
        );
        assert_eq!(
            messages(&doc("System(a, \"A\"")),
            ["unclosed `(` in `System`"]
        );
        // Icons are left out, so their libraries are not missed.
        assert_eq!(
            messages(&doc(
                "!include DEVICONS/react.puml\nSystem(a, \"A\", $sprite=\"react\")"
            )),
            ["`!include DEVICONS/react.puml` is not read; the icons of a C4 diagram are not drawn"]
        );
    }
}
