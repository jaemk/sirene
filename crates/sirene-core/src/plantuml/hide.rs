//! The `hide`, `show`, `remove`, and `restore` lines of class, use case, component, and deployment
//! diagrams: the elements they leave out (PCLS-10), and the parts of classes (PCLS-7).

use std::collections::{HashMap, HashSet};

use rowan::TextRange;

use super::lines::{self, Line, NoteDecor};
use super::link;
use crate::diagnostic::Diagnostic;
use crate::flowchart::{Flowchart, Stroke, Subgraph};

/// The most names with a `*` in them that are matched in a diagram, since each is tried on every
/// element.
const MAX_PATTERNS: usize = 100;

/// The number of the line that decides on an element or a part, and whether it leaves it out. The
/// last line decides, so of two the greater is the one that holds.
type Verdict = Option<(usize, bool)>;

/// The lines of `hide` and `show`, or of `remove` and `restore`, by what they name.
#[derive(Default)]
struct Rules {
    /// An id, `$tag`, `<<stereotype>>`, `*`, or `@unlinked`.
    named: HashMap<String, (usize, bool)>,
    /// Ids with a `*` in them.
    patterns: Vec<(String, usize, bool)>,
}

/// The keys of an element that is linked to nothing, and of every element.
const UNLINKED: &str = "@unlinked";
const ALL: &str = "*";

fn stereotype_key(name: &str) -> String {
    format!("<<{}>>", name.trim().to_lowercase())
}

/// Whether `text` matches `pattern`, whose `*`s stand for any text.
fn matches(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = parts.next().and_then(|first| text.strip_prefix(first)) else {
        return false;
    };
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.is_empty()
}

impl Rules {
    fn verdict(&self, id: &str, more: &[String], linked: bool) -> Verdict {
        let keys = [ALL, id].into_iter().chain(more.iter().map(String::as_str));
        let named = (keys.chain((!linked).then_some(UNLINKED)))
            .filter_map(|key| self.named.get(key).copied());
        let patterns = (self.patterns.iter())
            .filter(|(pattern, ..)| matches(pattern, id))
            .map(|&(_, at, out)| (at, out));
        named.chain(patterns).max()
    }
}

/// The elements left out of a diagram (PCLS-10).
#[derive(Default)]
pub(super) struct Elements {
    hide: Rules,
    remove: Rules,
    /// The tags and stereotypes of each element that has some, as keys of [`Rules::named`].
    keys: HashMap<String, Vec<String>>,
    /// The ids that lines leave out by name, to report those of no element.
    names: Vec<(String, TextRange)>,
    lines: usize,
}

impl Elements {
    /// Records that the element `id` has the tag `$name`.
    pub fn tag(&mut self, id: &str, tag: &str) {
        self.keys
            .entry(id.to_owned())
            .or_default()
            .push(tag.to_owned());
    }

    /// Records that the element `id` has the stereotype `name`.
    pub fn stereotype(&mut self, id: &str, name: &str) {
        self.tag(id, &stereotype_key(name));
    }

    /// Records the tags and stereotypes of the note `id`.
    pub fn note(&mut self, id: &str, decor: &NoteDecor) {
        for tag in &decor.tags {
            self.tag(id, tag);
        }
        for name in &decor.stereotypes {
            self.stereotype(id, name);
        }
    }

    /// Reads a line that names elements: `hide A`, `show $tag`, `remove <<stereotype>>`,
    /// `remove @unlinked`, `restore *`. False when it is another statement.
    pub fn read(&mut self, line: &Line, d: &mut Vec<Diagnostic>) -> bool {
        let (rules, out) = match line.word().as_str() {
            "hide" => (&mut self.hide, true),
            "show" => (&mut self.hide, false),
            "remove" => (&mut self.remove, true),
            "restore" => (&mut self.remove, false),
            _ => return false,
        };
        let what = line.after_word().trim();
        let stereotype = (what.strip_prefix("<<")).and_then(|r| r.strip_suffix(">>"));
        let quoted = what.starts_with('"') && what.ends_with('"') && what.len() > 2;
        // `hide --> B` links an element named `hide`, `hide : text` gives it a member, and the
        // settings of a word such as `footbox` are not names.
        let one = !what.is_empty() && !what.contains(char::is_whitespace);
        if !(one || quoted || stereotype.is_some())
            || link::link(&line.text).is_some()
            || (what.starts_with(':') && !(what.len() > 2 && what.ends_with(':')))
            || [
                "footbox",
                "circle",
                "spot",
                "stereotype",
                "stereotypes",
                "members",
                "fields",
                "attributes",
                "methods",
            ]
            .contains(&what.to_ascii_lowercase().as_str())
        {
            return false;
        }
        self.lines += 1;
        let rule = (self.lines, out);
        if let Some(name) = stereotype {
            rules.named.insert(stereotype_key(name), rule);
            return true;
        }
        // `[Component]`, `(Use case)`, and `:Actor:` name by the text in them.
        let bare = [('[', ']'), ('(', ')'), (':', ':')]
            .iter()
            .find_map(|&(open, close)| what.strip_prefix(open)?.strip_suffix(close));
        let id = lines::id_of(bare.unwrap_or(what));
        if id.contains('*') && id != ALL {
            if rules.patterns.len() < MAX_PATTERNS {
                rules.patterns.push((id, rule.0, out));
            } else {
                d.push(Diagnostic::warning(
                    line.range,
                    format!("more than {MAX_PATTERNS} names with `*`; ignoring this one"),
                ));
            }
            return true;
        }
        if out && !id.starts_with(['$', '@']) && id != ALL {
            self.names.push((id.clone(), line.range_of(what)));
        }
        rules.named.insert(id, rule);
        true
    }

    /// Whether an element with the verdicts of the two sets of lines is left out.
    fn out([hide, remove]: [Verdict; 2]) -> bool {
        [hide, remove].iter().any(|v| v.is_some_and(|(_, out)| out))
    }

    fn verdicts(&self, id: &str, linked: bool) -> [Verdict; 2] {
        let keys = self.keys.get(id).map_or(&[][..], Vec::as_slice);
        [&self.hide, &self.remove].map(|rules| rules.verdict(id, keys, linked))
    }

    /// Takes the elements left out of `chart`, with their links and notes, and the containers that
    /// have nothing left in them.
    pub fn apply(&self, chart: &mut Flowchart, d: &mut Vec<Diagnostic>) {
        if self.lines == 0 {
            return;
        }
        let containers: HashMap<&str, usize> = (chart.subgraphs.iter().enumerate())
            .map(|(i, s)| (s.id.as_str(), i))
            .collect();
        let mut parents: HashMap<&str, usize> = HashMap::new();
        for (i, s) in chart.subgraphs.iter().enumerate() {
            for member in &s.members {
                parents.entry(member).or_insert(i);
            }
        }
        let known: HashSet<&str> = (chart.nodes.iter().map(|n| n.id.as_str()))
            .chain(containers.keys().copied())
            .collect();
        for (id, at) in &self.names {
            if !known.contains(id.as_str()) {
                let message = format!("no element is named `{id}`; nothing is left out");
                d.push(Diagnostic::warning(*at, message));
            }
        }
        let above: Vec<Option<usize>> = (chart.subgraphs.iter())
            .map(|s| parents.get(s.id.as_str()).copied())
            .collect();
        // What a line says about a container it says about the elements in it.
        let within = self.container_verdicts(&chart.subgraphs, &above);
        let verdicts = |id: &str, linked: bool| {
            let own = self.verdicts(id, linked);
            let outer = parents.get(id).map_or([None; 2], |&p| within[p]);
            [own[0].max(outer[0]), own[1].max(outer[1])]
        };
        // An element is linked when a line or a note joins it to one that is not left out for
        // another reason.
        let first_out = |id: &str| match containers.get(id) {
            Some(&i) => Self::out(within[i]),
            None => Self::out(verdicts(id, true)),
        };
        let mut linked: HashSet<&str> = chart.notes.iter().map(|n| n.target.as_str()).collect();
        for e in chart.edges.iter().filter(|e| e.stroke != Stroke::Invisible) {
            for (end, other) in [(&e.from, &e.to), (&e.to, &e.from)] {
                if !first_out(other) {
                    linked.insert(end);
                }
            }
        }
        let mut gone: HashSet<String> = (chart.nodes.iter())
            .filter(|n| Self::out(verdicts(&n.id, linked.contains(n.id.as_str()))))
            .map(|n| n.id.clone())
            .collect();
        // A container stays for what is left in it, or when it was empty.
        let mut kept = vec![false; chart.subgraphs.len()];
        let empty = (chart.subgraphs.iter().enumerate())
            .filter(|(i, s)| s.members.is_empty() && !Self::out(within[*i]))
            .map(|(i, _)| Some(i));
        let holding = (chart.nodes.iter())
            .filter(|n| !gone.contains(&n.id))
            .map(|n| parents.get(n.id.as_str()).copied());
        for mut at in empty.chain(holding) {
            while let Some(i) = at
                && !std::mem::replace(&mut kept[i], true)
            {
                at = above[i];
            }
        }
        for (s, _) in chart
            .subgraphs
            .iter()
            .zip(&kept)
            .filter(|(_, kept)| !**kept)
        {
            gone.insert(s.id.clone());
        }
        if gone.is_empty() {
            return;
        }
        let stays = |id: &String| !gone.contains(id);
        chart.nodes.retain(|n| stays(&n.id));
        chart.subgraphs.retain(|s| stays(&s.id));
        for s in &mut chart.subgraphs {
            s.members.retain(&stays);
        }
        chart.edges.retain(|e| stays(&e.from) && stays(&e.to));
        chart.notes.retain(|n| stays(&n.target));
    }

    /// The verdicts on each container, with those on the containers around it: `above` has the one
    /// each is in.
    fn container_verdicts(
        &self,
        containers: &[Subgraph],
        above: &[Option<usize>],
    ) -> Vec<[Verdict; 2]> {
        let mut out = vec![[None; 2]; containers.len()];
        let mut seen = vec![false; containers.len()];
        for i in 0..containers.len() {
            let (mut path, mut at) = (Vec::new(), Some(i));
            while let Some(j) = at
                && !std::mem::replace(&mut seen[j], true)
            {
                path.push(j);
                at = above[j];
            }
            let mut outer: [Verdict; 2] = at.map_or([None; 2], |j| out[j]);
            for j in path.into_iter().rev() {
                let own = self.verdicts(&containers[j].id, true);
                outer = [own[0].max(outer[0]), own[1].max(outer[1])];
                out[j] = outer;
            }
        }
        out
    }
}

/// A part of a class that a line hides or shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Part {
    Fields,
    Methods,
    /// The compartment, when it is empty.
    NoFields,
    NoMethods,
    Stereotypes,
    /// The fields, or with `true` the methods, whose row starts with the visibility mark.
    Marked(char, bool),
}

/// The parts of classes left out (PCLS-7).
#[derive(Default)]
pub(super) struct Parts {
    /// Of every class (`*`), a class (its id), those of a keyword (`class `), or of a stereotype.
    rules: HashMap<(String, Part), (usize, bool)>,
    /// How many lines were read, by which they are numbered.
    lines: usize,
}

/// The key of the classes declared with `keyword`, which no id is: it ends with a space.
fn keyword_key(keyword: &str) -> String {
    format!("{keyword} ")
}

impl Parts {
    /// Reads `hide members`, `hide empty fields`, `show Foo methods`, `hide interface fields`,
    /// `hide <<stereotype>> members`, `hide private members`, and the like. False when the line is
    /// another statement.
    pub fn read(&mut self, line: &Line) -> bool {
        let out = match line.word().as_str() {
            "hide" => true,
            "show" => false,
            _ => return false,
        };
        let words: Vec<&str> = line.after_word().split_whitespace().collect();
        let Some((last, mut rest)) = words.split_last() else {
            return false;
        };
        let last = last.to_ascii_lowercase();
        let (fields, methods) = match last.strip_suffix('s').unwrap_or(&last) {
            "member" => (true, true),
            "field" | "attribute" => (true, false),
            "method" => (false, true),
            "stereotype" | "circle" | "spot" => (false, false),
            _ => return false,
        };
        let (mut empty, mut marks) = (false, Vec::new());
        while let Some((word, before)) = rest.split_last() {
            let word = word.to_ascii_lowercase();
            let of = |w: &str| match w {
                "public" => Some('+'),
                "private" => Some('-'),
                "protected" => Some('#'),
                "package" => Some('~'),
                _ => None,
            };
            let named: Option<Vec<char>> = (word.split(',').filter(|w| !w.is_empty()))
                .map(of)
                .collect();
            match named {
                _ if word == "empty" => empty = true,
                Some(named) => marks.extend(named),
                None => break,
            }
            rest = before;
        }
        let of = rest.join(" ");
        let lower = of.to_ascii_lowercase();
        let key = if of.is_empty() {
            ALL.to_owned()
        } else if let Some(name) = of.strip_prefix("<<").and_then(|r| r.strip_suffix(">>")) {
            stereotype_key(name)
        } else if lower == "abstract" || lower == "abstract class" {
            stereotype_key("abstract")
        } else if super::class::KINDS.iter().any(|(k, _)| *k == lower) {
            keyword_key(&lower)
        } else if rest.len() == 1 || (of.starts_with('"') && of.ends_with('"')) {
            lines::id_of(&of)
        } else {
            return false;
        };
        let parts: Vec<Part> = if last.starts_with("stereotype") {
            vec![Part::Stereotypes]
        } else if !marks.is_empty() {
            (marks.into_iter())
                .flat_map(|c| [(fields, false), (methods, true)].map(|(on, m)| (on, c, m)))
                .filter_map(|(on, c, m)| on.then_some(Part::Marked(c, m)))
                .collect()
        } else {
            let of = match empty {
                true => [Part::NoFields, Part::NoMethods],
                false => [Part::Fields, Part::Methods],
            };
            (of.into_iter().zip([fields, methods]))
                .filter_map(|(part, on)| on.then_some(part))
                .collect()
        };
        self.lines += 1;
        for part in parts {
            self.rules.insert((key.clone(), part), (self.lines, out));
        }
        true
    }

    /// What is left out of the class `id`, declared with `keyword` and with `stereotypes`.
    pub fn of<'a>(
        &'a self,
        id: &str,
        keyword: &str,
        stereotypes: &[String],
    ) -> impl Fn(Part) -> bool + use<'a> {
        let keys: Vec<String> = match self.rules.is_empty() {
            true => Vec::new(),
            false => [ALL.to_owned(), id.to_owned(), keyword_key(keyword)]
                .into_iter()
                .chain(stereotypes.iter().map(|s| stereotype_key(s)))
                .collect(),
        };
        move |part| {
            let rules = keys
                .iter()
                .filter_map(|k| self.rules.get(&(k.clone(), part)));
            rules.max().is_some_and(|&(_, out)| out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        for (pattern, text, yes) in [
            ("A*", "Ab", true),
            ("A*", "bA", false),
            ("*b", "ab", true),
            ("a*b", "ab", true),
            ("a*b*c", "a.b.c", true),
            ("a*b*c", "acb", false),
            ("*x*", "axb", true),
            ("ab*ba", "aba", false),
            ("**", "", true),
        ] {
            assert_eq!(matches(pattern, text), yes, "{pattern} {text}");
        }
    }

    /// The nodes and containers drawn, the links between them, and the messages.
    fn drawn(body: &str) -> (String, Vec<String>) {
        let src = format!("@startuml\n{body}\n@enduml\n");
        let (diagram, d) = super::super::parse(&src).lower();
        let g = diagram.into_graph();
        let nodes = g.nodes.iter().map(|n| n.id.clone());
        let packages = g.subgraphs.iter().map(|s| {
            let members: Vec<&str> = s.members.iter().map(String::as_str).collect();
            format!("{}({})", s.id, members.join(" "))
        });
        let edges = g.edges.iter().map(|e| format!("{}>{}", e.from, e.to));
        let notes = g.notes.iter().map(|n| format!("note:{}", n.target));
        let all: Vec<String> = nodes.chain(packages).chain(edges).chain(notes).collect();
        (all.join(" "), d.into_iter().map(|d| d.message).collect())
    }

    #[test]
    fn leaves_out_elements() {
        let classes = "class A $x $y\nclass B <<Old Thing>>\nclass C $x\nclass Lone\n\
                       package P {\nclass In.One\nclass In.Two\n}\nA --> B\nB --> C\n\
                       C --> In.One\nnote left of A : n\n";
        let parts = "[A] $x $y\n[B] <<Old Thing>>\n[C] $x\n[Lone]\n\
                     package P {\n[In.One]\n[In.Two]\n}\n[A] --> [B]\n[B] --> [C]\n\
                     [C] --> [In.One]\nnote left of [A] : n\n";
        let all = "A B C Lone In.One In.Two P(In.One In.Two) A>B B>C C>In.One note:A";
        for (lines, expected) in [
            ("", all),
            (
                "hide B",
                "A C Lone In.One In.Two P(In.One In.Two) C>In.One note:A",
            ),
            (
                "remove <<old thing>>",
                "A C Lone In.One In.Two P(In.One In.Two) C>In.One note:A",
            ),
            ("remove B\nrestore B", all),
            ("hide B\nshow *", all),
            // `restore` does not undo `hide`.
            (
                "hide B\nrestore B",
                "A C Lone In.One In.Two P(In.One In.Two) C>In.One note:A",
            ),
            ("remove $x", "B Lone In.One In.Two P(In.One In.Two)"),
            (
                "remove $x\nrestore $y",
                "A B Lone In.One In.Two P(In.One In.Two) A>B note:A",
            ),
            ("remove *\nrestore $x", "A C note:A"),
            ("remove In.*", "A B C Lone A>B B>C note:A"),
            ("remove P", "A B C Lone A>B B>C note:A"),
            (
                "remove P\nrestore In.Two",
                "A B C Lone In.Two P(In.Two) A>B B>C note:A",
            ),
            ("remove *\nrestore P", "In.One In.Two P(In.One In.Two)"),
            (
                "remove @unlinked",
                "A B C In.One P(In.One) A>B B>C C>In.One note:A",
            ),
            // With `C` left out, `In.One` is linked to nothing. `A` has a note.
            ("hide C\nhide B\nremove @unlinked", "A note:A"),
            (
                "remove @unlinked\nrestore Lone",
                "A B C Lone In.One P(In.One) A>B B>C C>In.One note:A",
            ),
        ] {
            for body in [classes, parts] {
                // The lines hold for what is declared before and after them.
                for src in [
                    format!("{body}{lines}"),
                    format!("class Z\nremove Z\n{lines}\n{body}"),
                ] {
                    let src = match body == parts {
                        true => src.replace("class Z", "[Z]"),
                        false => src,
                    };
                    let (found, d) = drawn(&src);
                    assert_eq!(found, expected, "{src}");
                    assert_eq!(d, [""; 0], "{src}");
                }
            }
        }
    }

    #[test]
    fn other_lines_that_start_with_the_words() {
        assert_eq!(drawn("class hide\nclass B\nhide --> B").0, "hide B hide>B");
        assert_eq!(drawn("class show\nshow : field").0, "show");
        assert_eq!(drawn("class A\nhide \"A\"").0, "");
        assert_eq!(drawn("actor A\n(Use) as U\nhide (Use)\nhide :A:").0, "U");
        let (found, d) = drawn("class A\nclass B\nhide Bee");
        assert_eq!((found.as_str(), d.len()), ("A B", 1));
        assert_eq!(d[0], "no element is named `Bee`; nothing is left out");
        // Empty containers, and one opened again in its own content, which stays where it was.
        assert_eq!(drawn("package P {\n}\nclass A\nhide A").0, "P()");
        // The note on a package goes with it.
        let noted = "package P {\nclass A\n}\nclass B\nnote top of P : n\n";
        assert_eq!(drawn(noted).0, "A B P(A) note:P");
        assert_eq!(drawn(&format!("{noted}hide A")).0, "B");
        assert_eq!(drawn(&format!("{noted}remove P")).0, "B");
        // A note of its own has tags and stereotypes, and one on an element goes with that.
        for first in ["class A", "[A]"] {
            let notes = format!(
                "{first}\nnote \"n\" as N $x\nnote as M <<s>>\nm\nend note\nnote left of A $x : a\n"
            );
            assert_eq!(drawn(&notes).0, "A N M note:A");
            let (found, d) = drawn(&format!("{notes}hide $x\nremove <<S>>"));
            assert_eq!((found.as_str(), d.len()), ("A note:A", 0));
        }
        let loops = "package P {\npackage Q {\npackage P {\nclass A\n}\n}\n}\nclass B\n";
        assert_eq!(drawn(&format!("{loops}remove B")).0, "A P(Q A) Q()");
        assert_eq!(drawn(&format!("{loops}remove Q")).0, "A B P(A)");
        let many: String = (0..=MAX_PATTERNS)
            .map(|i| format!("hide x{i}*\n"))
            .collect();
        let (_, d) = drawn(&format!("class A\n{many}"));
        assert_eq!(d, ["more than 100 names with `*`; ignoring this one"]);
    }

    #[test]
    fn hides_parts_of_classes() {
        let classes = "class A <<E>> {\n+a\n-b\n+f()\n-g()\n}\ninterface I {\nc\nh()\n}\n\
                       class S {\n+x\n--\n-y()\n}\nclass Empty\n";
        // Each class as its title and compartments.
        let of = |lines: &str| {
            let src = format!("@startuml\n{classes}{lines}\n@enduml\n");
            let (diagram, d) = super::super::parse(&src).lower();
            assert!(d.is_empty(), "{d:?}");
            let sections = |n: &crate::flowchart::Node| {
                let rows = |s: &Vec<crate::flowchart::Row>| {
                    s.iter()
                        .map(|r| r.cells[0].as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                };
                let s: Vec<String> = n.sections.iter().map(rows).collect();
                format!("{}[{}]", n.label.text.replace('\n', " "), s.join("|"))
            };
            let g = diagram.into_graph();
            g.nodes.iter().map(sections).collect::<Vec<_>>().join(" ")
        };
        let (a, i, s) = (
            "«E» A[+a,-b|+f(),-g()]",
            "«interface» I[c|h()]",
            "S[+x|-y()]",
        );
        let empty = "Empty[]";
        assert_eq!(of(""), format!("{a} {i} {s} {empty}"));
        assert_eq!(of("hide members"), "«E» A[] «interface» I[] S[] Empty[]");
        assert_eq!(
            of("hide members\nshow A fields"),
            "«E» A[+a,-b] «interface» I[] S[] Empty[]"
        );
        assert_eq!(of("hide A members"), format!("«E» A[] {i} {s} {empty}"));
        assert_eq!(
            of("hide A members\nshow members"),
            format!("{a} {i} {s} {empty}")
        );
        assert_eq!(
            of("hide interface fields"),
            format!("{a} «interface» I[h()] {s} {empty}")
        );
        assert_eq!(
            of("hide <<e>> methods"),
            format!("«E» A[+a,-b] {i} {s} {empty}")
        );
        assert_eq!(
            of("hide <<E>> stereotype"),
            format!("A[+a,-b|+f(),-g()] {i} {s} {empty}")
        );
        assert_eq!(
            of("hide private members"),
            format!("«E» A[+a|+f()] {i} S[+x|] {empty}")
        );
        assert_eq!(
            of("hide private, public methods\nhide empty members"),
            format!("«E» A[+a,-b] {i} S[+x] {empty}")
        );
        assert_eq!(
            of("hide A circle\nhide class circle"),
            format!("{a} {i} {s} {empty}")
        );
    }
}
