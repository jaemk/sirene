//! Mermaid sequence diagrams (MSEQ-*): participants exchanging messages over time.

pub mod edit;
pub(crate) mod layout;
mod lower;
mod parser;

use rowan::GreenNode;

pub(crate) use parser::HEADERS;

use crate::diagnostic::Diagnostic;
use crate::flowchart::Click;
use crate::scene::Color;
use crate::syntax::SyntaxNode;

/// Text split into lines at `<br>`.
pub type Text = Vec<String>;

/// How a participant is drawn (MSEQ-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticipantKind {
    #[default]
    Participant,
    Actor,
    Boundary,
    Control,
    Entity,
    Database,
    Collections,
    Queue,
    /// ZenUML's implicit starter: no header or lifeline, so its calls come in from the left.
    Hidden,
}

impl ParticipantKind {
    /// The kind a `type` of `@{ "type": ... }` names.
    pub fn from_type(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "participant" => Self::Participant,
            "actor" => Self::Actor,
            "boundary" => Self::Boundary,
            "control" => Self::Control,
            "entity" => Self::Entity,
            "database" => Self::Database,
            "collections" => Self::Collections,
            "queue" => Self::Queue,
            _ => return None,
        })
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Participant {
    pub id: String,
    /// The alias, or the id.
    pub label: Text,
    pub kind: ParticipantKind,
    /// The `box` it was declared in, an index into [`Sequence::groups`].
    pub group: Option<usize>,
    /// The fill of its header, else the theme's (PSEQ-2).
    pub color: Option<Color>,
    /// The lines of its header, else the theme's.
    pub border: Option<Color>,
    /// Its label, else one that reads on the fill.
    pub text_color: Option<Color>,
    /// The link of its headers (DISPLA-14).
    pub click: Option<Click>,
    pub tooltip: Option<String>,
}

impl Participant {
    /// A participant of `kind` in no `box`.
    pub fn new(id: impl Into<String>, label: Text, kind: ParticipantKind) -> Self {
        Self {
            id: id.into(),
            label,
            kind,
            group: None,
            color: None,
            border: None,
            text_color: None,
            click: None,
            tooltip: None,
        }
    }
}

/// A `box` around participants (MSEQ-1).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Group {
    /// The CSS color it was given, as written.
    pub color: Option<String>,
    /// Its lines are separated by `\n`, as are those of a block's or divider's label.
    pub title: Option<String>,
    /// Index in [`Sequence::groups`] of the group around this one, always a lower index.
    /// Only PlantUML nests them.
    pub parent: Option<usize>,
}

/// The line of a message arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStyle {
    Solid,
    Dotted,
}

/// The end of a message arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// `->` and `-->`.
    None,
    /// `->>` and `-->>`.
    Filled,
    /// `-x` and `--x`.
    Cross,
    /// `-)` and `--)`, an async message.
    Open,
    /// `-|\`: the half of a filled head above the line, whichever way the message runs.
    HalfTop,
    /// `-|/`: the half of a filled head below the line.
    HalfBottom,
    /// `-\\`: the stroke of an open head above the line.
    StickTop,
    /// `-//`: the stroke of an open head below the line.
    StickBottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrow {
    pub line: LineStyle,
    pub head: Head,
    /// `<<->>` and `<<-->>`: a filled head at both ends.
    pub both: bool,
    /// `/|-` and the like: the head is at the sender's end.
    pub reversed: bool,
}

impl Arrow {
    /// The arrow `s` spells, one of the parser's arrows.
    pub fn parse(s: &str) -> Option<Arrow> {
        // The half heads, with the dashes after them when reversed.
        if s.starts_with(['/', '\\']) {
            let head = match s.trim_end_matches('-') {
                "/|" => Head::HalfTop,
                "\\|" => Head::HalfBottom,
                "//" => Head::StickTop,
                "\\\\" => Head::StickBottom,
                _ => return None,
            };
            let line = if s.ends_with("--") {
                LineStyle::Dotted
            } else {
                LineStyle::Solid
            };
            return Some(Arrow {
                line,
                head,
                both: false,
                reversed: true,
            });
        }
        let both = s.starts_with("<<");
        let body = s.trim_start_matches('<');
        let line = if body.starts_with("--") {
            LineStyle::Dotted
        } else {
            LineStyle::Solid
        };
        let head = match body.trim_start_matches('-') {
            ">" => Head::None,
            ">>" => Head::Filled,
            "x" => Head::Cross,
            ")" => Head::Open,
            "|\\" => Head::HalfTop,
            "|/" => Head::HalfBottom,
            "\\\\" => Head::StickTop,
            "//" => Head::StickBottom,
            _ => return None,
        };
        Some(Arrow {
            line,
            head,
            both,
            reversed: false,
        })
    }
}

/// A message's `autonumber` number, in hundredths: Mermaid counts in steps such as `0.01`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Number(pub u64);

impl Number {
    pub fn whole(n: u32) -> Number {
        Number(u64::from(n) * 100)
    }

    /// `10`, `10.5`, or `.01`: at most two decimals, as in Mermaid.
    pub fn parse(s: &str) -> Option<Number> {
        let (whole, part) = s.split_once('.').map_or((s, None), |(w, p)| (w, Some(p)));
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole) || (whole.is_empty() && part.is_none()) {
            return None;
        }
        let whole: u32 = if whole.is_empty() {
            0
        } else {
            whole.parse().ok()?
        };
        let hundredths = match part {
            None => 0,
            Some(p) if digits(p) && p.len() == 1 => p.parse::<u64>().ok()? * 10,
            Some(p) if digits(p) && p.len() == 2 => p.parse().ok()?,
            Some(_) => return None,
        };
        Some(Number(u64::from(whole) * 100 + hundredths))
    }
}

/// Without trailing zeros: `10`, `10.5`, `10.01`.
impl std::fmt::Display for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (whole, part) = (self.0 / 100, self.0 % 100);
        match part {
            0 => write!(f, "{whole}"),
            p if p % 10 == 0 => write!(f, "{whole}.{}", p / 10),
            p => write!(f, "{whole}.{p:02}"),
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub from: usize,
    pub to: usize,
    pub arrow: Arrow,
    pub text: Text,
    /// `+` after the arrow: the target becomes active.
    pub activate: bool,
    /// `-` after the arrow: the sender stops being active.
    pub deactivate: bool,
    /// `()` beside the sender and beside the target: a small circle on that lifeline.
    pub circles: [bool; 2],
    /// The number `autonumber` gives it.
    pub number: Option<Number>,
    /// The color of its line and heads, else the theme's (PSEQ-3).
    pub color: Option<Color>,
    /// Whether its line is drawn thick.
    pub bold: bool,
    /// The fill of the activation bar it opens.
    pub bar: Option<Color>,
    /// Whether it shares the row of the message or note before it.
    pub parallel: bool,
    /// The link of its arrow and text (DISPLA-14).
    pub click: Option<Click>,
    pub tooltip: Option<String>,
}

impl Message {
    /// A message without a number that activates nothing.
    pub fn new(from: usize, to: usize, arrow: Arrow, text: Text) -> Self {
        Self {
            from,
            to,
            arrow,
            text,
            activate: false,
            deactivate: false,
            circles: [false; 2],
            number: None,
            color: None,
            bold: false,
            bar: None,
            parallel: false,
            click: None,
            tooltip: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteSide {
    Left,
    Right,
    Over,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub side: NoteSide,
    /// One participant, or two for a note over both.
    pub participants: Vec<usize>,
    pub text: Text,
    /// Its fill, else the theme's (PSEQ-4).
    pub color: Option<Color>,
    /// Its border, else the theme's.
    pub border: Option<Color>,
    /// Its text, else one that reads on the fill.
    pub text_color: Option<Color>,
    /// Whether it shares the row of the message or note before it.
    pub parallel: bool,
}

impl Note {
    pub fn new(side: NoteSide, participants: Vec<usize>, text: Text) -> Self {
        Self {
            side,
            participants,
            text,
            color: None,
            border: None,
            text_color: None,
            parallel: false,
        }
    }
}

/// The opening of a block.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    /// Its lines, separated by `\n`.
    pub label: String,
    /// The fill of its tab, and of its body up to the first divider (PSEQ-4).
    pub tab: Option<Color>,
    pub fill: Option<Color>,
}

impl Block {
    pub fn new(kind: BlockKind, label: impl Into<String>) -> Self {
        Self {
            kind,
            label: label.into(),
            tab: None,
            fill: None,
        }
    }
}

/// `else`, `and`, or `option` in a block.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divider {
    /// Its lines, separated by `\n`.
    pub label: String,
    /// The fill of the part of the block below it.
    pub fill: Option<Color>,
}

impl Divider {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            fill: None,
        }
    }
}

/// The kind of a block (MSEQ-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Loop,
    Alt,
    Opt,
    Par,
    Critical,
    Break,
    /// A colored background; its label is the color.
    Rect,
    /// ZenUML's `try`, with `catch` and `finally` dividers.
    Try,
    /// PlantUML's `group`: its tab holds its label instead of a keyword (PSEQ-4).
    Group,
}

impl BlockKind {
    pub fn keyword(self) -> &'static str {
        match self {
            BlockKind::Loop => "loop",
            BlockKind::Alt => "alt",
            BlockKind::Opt => "opt",
            BlockKind::Par => "par",
            BlockKind::Critical => "critical",
            BlockKind::Break => "break",
            BlockKind::Rect => "rect",
            BlockKind::Try => "try",
            BlockKind::Group => "group",
        }
    }

    /// A block's tab text and the bracketed text after it: the keyword and the label, or
    /// for `group`, the label up to a final `[...]` and that bracket.
    pub fn tab(self, label: &str) -> (String, String) {
        let bracket = |s: &str| {
            if s.is_empty() {
                String::new()
            } else {
                format!("[{s}]")
            }
        };
        if self != BlockKind::Group {
            return (self.keyword().to_owned(), bracket(label));
        }
        let split = label
            .strip_suffix(']')
            .and_then(|s| s.rfind('[').map(|i| (s[..i].trim_end(), &s[i..])));
        let (name, after) = match split {
            Some((name, b)) if !name.is_empty() => (name, format!("{b}]")),
            _ => (label, String::new()),
        };
        let name = if name.is_empty() { "group" } else { name };
        (name.to_owned(), after)
    }
}

/// One step of a sequence diagram, in order (MSEQ-2).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Message(Message),
    Note(Note),
    /// `activate`, and the fill of its bar when one is given.
    Activate(usize, Option<Color>),
    Deactivate(usize),
    Start(Block),
    Divider(Divider),
    End,
    /// `create`: the participant's header is drawn here instead of at the top.
    Create(usize),
    /// `destroy`: the participant's lifeline ends at its next message, or here.
    Destroy(usize),
    /// PlantUML's `== text ==`: a rule across the diagram with the text, whose lines `\n`
    /// separates, in the middle.
    Separator(String),
    /// PlantUML's `...` or `... text ...`: a gap with dotted lifelines, and the text as above.
    Delay(Option<String>),
    /// PlantUML's `|||` (`None`, a blank row) or `||N||` (`N` pixels).
    Space(Option<u32>),
    /// PlantUML's `ref over`: a frame tagged `ref` over the participants, holding the text.
    Ref {
        participants: Vec<usize>,
        text: Text,
    },
}

/// A sequence diagram (MSEQ-2).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sequence {
    pub title: Option<String>,
    pub acc_title: Option<String>,
    pub acc_descr: Option<String>,
    pub participants: Vec<Participant>,
    pub groups: Vec<Group>,
    pub events: Vec<Event>,
    /// PlantUML's `hide footbox`: no headers at the bottom.
    pub hide_footbox: bool,
    /// The delimiters of a formula in participant labels, message text, and notes: `$$...$$` for
    /// Mermaid (LEMB-1), `<latex>...</latex>` for PlantUML (LEMB-2); none reads no formulas. The
    /// text keeps the formula's source; [`crate::flowchart::formula`] reads it.
    pub math: Option<crate::flowchart::Delim>,
}

impl Sequence {
    pub fn messages(&self) -> impl Iterator<Item = &Message> {
        self.events.iter().filter_map(|e| match e {
            Event::Message(m) => Some(m),
            _ => None,
        })
    }
}

/// The result of parsing sequence diagram source: a lossless syntax tree plus diagnostics.
#[derive(Debug, Clone)]
pub struct Parse {
    green: GreenNode,
    diagnostics: Vec<Diagnostic>,
}

impl Parse {
    /// Root of the syntax tree. Its text is always identical to the parsed source.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Lowers the tree to a [`Sequence`]. The returned diagnostics include the parser's,
    /// ordered by position.
    pub fn lower(&self) -> (Sequence, Vec<Diagnostic>) {
        let (sequence, lowering) = lower::lower(&self.syntax());
        let diagnostics = crate::diagnostic::merge(&self.diagnostics, lowering);
        log::debug!(
            "lowered a sequence diagram: {} participants, {} events; {} diagnostics",
            sequence.participants.len(),
            sequence.events.len(),
            diagnostics.len()
        );
        (sequence, diagnostics)
    }
}

/// Parses sequence diagram source. Never fails; problems are reported as diagnostics.
pub fn parse(src: &str) -> Parse {
    let (green, diagnostics) = parser::parse(src);
    Parse { green, diagnostics }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        for (s, n, shown) in [
            ("10", 1000, "10"),
            ("10.1", 1010, "10.1"),
            ("10.10", 1010, "10.1"),
            (".01", 1, "0.01"),
            ("0.5", 50, "0.5"),
            ("4294967295", 429_496_729_500, "4294967295"),
        ] {
            assert_eq!(Number::parse(s), Some(Number(n)), "{s}");
            assert_eq!(Number(n).to_string(), shown);
        }
        for s in ["", ".", "1.", "1.001", "-1", "+1", "1e3", "x", "4294967296"] {
            assert_eq!(Number::parse(s), None, "{s}");
        }
    }

    #[test]
    fn arrows() {
        for (s, line, head, both) in [
            ("->", LineStyle::Solid, Head::None, false),
            ("-->", LineStyle::Dotted, Head::None, false),
            ("->>", LineStyle::Solid, Head::Filled, false),
            ("-->>", LineStyle::Dotted, Head::Filled, false),
            ("-x", LineStyle::Solid, Head::Cross, false),
            ("--x", LineStyle::Dotted, Head::Cross, false),
            ("-)", LineStyle::Solid, Head::Open, false),
            ("--)", LineStyle::Dotted, Head::Open, false),
            ("<<->>", LineStyle::Solid, Head::Filled, true),
            ("<<-->>", LineStyle::Dotted, Head::Filled, true),
        ] {
            let reversed = false;
            let arrow = Arrow {
                line,
                head,
                both,
                reversed,
            };
            assert_eq!(Arrow::parse(s), Some(arrow), "{s}");
        }
        for (end, start, head) in [
            ("|\\", "/|", Head::HalfTop),
            ("|/", "\\|", Head::HalfBottom),
            ("\\\\", "//", Head::StickTop),
            ("//", "\\\\", Head::StickBottom),
        ] {
            for (dashes, line) in [("-", LineStyle::Solid), ("--", LineStyle::Dotted)] {
                for (s, reversed) in [
                    (format!("{dashes}{end}"), false),
                    (format!("{start}{dashes}"), true),
                ] {
                    let arrow = Arrow {
                        line,
                        head,
                        both: false,
                        reversed,
                    };
                    assert_eq!(Arrow::parse(&s), Some(arrow), "{s}");
                    assert!(parser::ARROWS.contains(&s.as_str()), "{s}");
                }
            }
        }
        assert_eq!(Arrow::parse("/-"), None);
        assert_eq!(Arrow::parse("=>"), None);
        assert_eq!(
            ParticipantKind::from_type("Database"),
            Some(ParticipantKind::Database)
        );
        assert_eq!(ParticipantKind::from_type("cloud"), None);
    }
}
