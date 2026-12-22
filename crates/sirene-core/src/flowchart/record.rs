//! The fields of a DOT record node (DOT-3): the model, and where each field sits in the node.

use super::model::Label;

/// The fields of a record node, in the node's box.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub fields: Vec<Field>,
    /// Whether the outermost fields lie side by side; else they are stacked. The fields of a
    /// group run the other way from the group's own.
    pub across: bool,
}

/// A field of a record.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    /// Text, and how each of its lines is aligned in the field; a line past those is centered.
    #[non_exhaustive]
    Text { label: Label, align: Vec<Align> },
    /// Fields in braces.
    Group(Vec<Field>),
}

/// How a line of text sits in its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Center,
    Left,
    Right,
}

impl Record {
    /// The text fields in order, those in groups included, as [`super::Edge::rows`] counts them.
    pub fn texts(&self) -> Vec<(&Label, &[Align])> {
        fn walk<'a>(fields: &'a [Field], out: &mut Vec<(&'a Label, &'a [Align])>) {
            for f in fields {
                match f {
                    Field::Text { label, align } => out.push((label, align)),
                    Field::Group(g) => walk(g, out),
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.fields, &mut out);
        out
    }

    /// The labels of [`Record::texts`].
    pub(crate) fn labels_mut(&mut self) -> Vec<&mut Label> {
        fn walk<'a>(fields: &'a mut [Field], out: &mut Vec<&'a mut Label>) {
            for f in fields {
                match f {
                    Field::Text { label, .. } => out.push(label),
                    Field::Group(g) => walk(g, out),
                }
            }
        }
        let mut out = Vec::new();
        walk(&mut self.fields, &mut out);
        out
    }
}

/// A rectangle of a record's inside: `x`, `y`, width, and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Area {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

/// A rule between two fields: across its area, or down it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Rule {
    Across(Area),
    Down(Area),
}

/// A record's fields with their sizes.
pub(crate) struct Fields {
    root: Part,
    /// How thick the rule between two fields is.
    rule: f32,
}

struct Part {
    w: f32,
    h: f32,
    across: bool,
    /// Empty for text.
    parts: Vec<Part>,
}

impl Fields {
    /// `sizes` are those of the text fields, in the order of [`Record::texts`], with their
    /// padding. A `rule` of 1 is for a grid of characters, where every position is whole.
    pub(crate) fn new(record: &Record, sizes: &[(f32, f32)], rule: f32) -> Fields {
        fn part(fields: &[Field], across: bool, sizes: &mut &[(f32, f32)], rule: f32) -> Part {
            let parts: Vec<Part> = fields
                .iter()
                .map(|f| match f {
                    Field::Text { .. } => {
                        let (w, h) = sizes.split_off_first().copied().unwrap_or_default();
                        Part {
                            w,
                            h,
                            across,
                            parts: Vec::new(),
                        }
                    }
                    Field::Group(g) => part(g, !across, sizes, rule),
                })
                .collect();
            let rules = rule * parts.len().saturating_sub(1) as f32;
            let sum = |of: fn(&Part) -> f32| parts.iter().map(of).sum::<f32>() + rules;
            let most = |of: fn(&Part) -> f32| parts.iter().map(of).fold(0.0, f32::max);
            let (w, h) = if across {
                (sum(|p| p.w), most(|p| p.h))
            } else {
                (most(|p| p.w), sum(|p| p.h))
            };
            Part {
                w,
                h,
                across,
                parts,
            }
        }
        let mut sizes = sizes;
        Fields {
            root: part(&record.fields, record.across, &mut sizes, rule),
            rule,
        }
    }

    /// The size the fields need.
    pub(crate) fn size(&self) -> (f32, f32) {
        (self.root.w, self.root.h)
    }

    /// The area of each text field in `area`, which the fields share out evenly when it is
    /// larger than they need, and the rules between them, as thick as `rule`.
    pub(crate) fn place(&self, area: Area) -> (Vec<Area>, Vec<Rule>) {
        let (mut texts, mut rules) = (Vec::new(), Vec::new());
        self.put(&self.root, area, &mut texts, &mut rules);
        (texts, rules)
    }

    fn put(&self, part: &Part, area: Area, texts: &mut Vec<Area>, rules: &mut Vec<Rule>) {
        if part.parts.is_empty() {
            texts.push(area);
            return;
        }
        let n = part.parts.len();
        let spare = if part.across {
            area.w - part.w
        } else {
            area.h - part.h
        };
        // What the first `k` fields take of the spare room.
        let share = |k: usize| {
            let s = spare.max(0.0) * k as f32 / n as f32;
            if self.rule > 0.0 { s.floor() } else { s }
        };
        let mut at = 0.0;
        for (k, p) in part.parts.iter().enumerate() {
            if k > 0 {
                rules.push(if part.across {
                    Rule::Down(Area {
                        x: area.x + at,
                        w: self.rule,
                        ..area
                    })
                } else {
                    Rule::Across(Area {
                        y: area.y + at,
                        h: self.rule,
                        ..area
                    })
                });
                at += self.rule;
            }
            let more = share(k + 1) - share(k);
            let inner = if part.across {
                Area {
                    x: area.x + at,
                    w: p.w + more,
                    ..area
                }
            } else {
                Area {
                    y: area.y + at,
                    h: p.h + more,
                    ..area
                }
            };
            at += if part.across { inner.w } else { inner.h };
            self.put(p, inner, texts, rules);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> Field {
        Field::Text {
            label: Label::plain("x"),
            align: Vec::new(),
        }
    }

    fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area { x, y, w, h }
    }

    /// `a | { b | c } | d` across: `b` over `c` between `a` and `d`.
    #[test]
    fn groups_run_the_other_way() {
        let r = Record {
            fields: vec![text(), Field::Group(vec![text(), text()]), text()],
            across: true,
        };
        assert_eq!(r.texts().len(), 4);
        let sizes = [(10.0, 20.0), (30.0, 20.0), (40.0, 20.0), (10.0, 20.0)];
        let f = Fields::new(&r, &sizes, 0.0);
        assert_eq!(f.size(), (60.0, 40.0));
        let (texts, rules) = f.place(area(0.0, 0.0, 60.0, 40.0));
        assert_eq!(
            texts,
            [
                area(0.0, 0.0, 10.0, 40.0),
                area(10.0, 0.0, 40.0, 20.0),
                area(10.0, 20.0, 40.0, 20.0),
                area(50.0, 0.0, 10.0, 40.0),
            ]
        );
        assert_eq!(
            rules,
            [
                Rule::Down(area(10.0, 0.0, 0.0, 40.0)),
                Rule::Across(area(10.0, 20.0, 40.0, 0.0)),
                Rule::Down(area(50.0, 0.0, 0.0, 40.0)),
            ]
        );
    }

    /// Room past what the fields need is shared, in whole cells with a rule of 1.
    #[test]
    fn spare_room_is_shared() {
        let r = Record {
            fields: vec![text(), text()],
            across: true,
        };
        let f = Fields::new(&r, &[(3.0, 1.0), (3.0, 1.0)], 1.0);
        assert_eq!(f.size(), (7.0, 1.0));
        let (texts, rules) = f.place(area(1.0, 1.0, 10.0, 1.0));
        assert_eq!(texts, [area(1.0, 1.0, 4.0, 1.0), area(6.0, 1.0, 5.0, 1.0)]);
        assert_eq!(rules, [Rule::Down(area(5.0, 1.0, 1.0, 1.0))]);
    }
}
