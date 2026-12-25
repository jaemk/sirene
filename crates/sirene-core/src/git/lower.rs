//! Replays a git graph's statements into commits and branches (MGIT-2, MGIT-3).

use std::collections::HashMap;

use rowan::TextRange;

use super::{Branch, Commit, CommitType, Direction, GitGraph};
use crate::diagnostic::Diagnostic;
use crate::flowchart::text;
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{SyntaxNode, SyntaxToken};

pub(crate) fn lower(root: &SyntaxNode) -> (GitGraph, Vec<Diagnostic>) {
    let mut l = Lowerer::new();
    for el in root.children_with_tokens() {
        let Some(t) = el.as_token() else { continue };
        match t.kind() {
            FRONTMATTER => {
                l.graph.title = text::frontmatter_title(t.text());
                for (k, v) in text::frontmatter_config(t.text(), "gitGraph") {
                    l.config(&k, &v, t.text_range());
                }
            }
            DIRECTIVE => {
                for (k, v) in directive_config(t.text()) {
                    l.config(&k, &v, t.text_range());
                }
            }
            _ => {}
        }
    }
    for stmt in root.children() {
        match stmt.kind() {
            HEADER => {
                l.graph.direction = match token(&stmt, DIR).as_ref().map(SyntaxToken::text) {
                    Some("TB") => Direction::TopBottom,
                    Some("BT") => Direction::BottomTop,
                    _ => Direction::LeftRight,
                }
            }
            GIT_STMT => l.statement(&stmt),
            ACC_TITLE_STMT => l.graph.acc_title = text_of(&stmt, ACC_TEXT),
            ACC_DESCR_STMT => l.graph.acc_descr = text_of(&stmt, ACC_TEXT),
            _ => {}
        }
    }
    l.finish()
}

/// The `key: value` pairs of the `gitGraph` object in an `%%{init: ...}%%` directive.
fn directive_config(directive: &str) -> Vec<(String, String)> {
    use crate::directive::Part::Key;

    let mut entries = Vec::new();
    crate::directive::read(directive, |path, value, _| {
        if let [Key(init), Key(section), Key(key)] = path
            && crate::directive::is_init(init)
            && section == "gitGraph"
        {
            entries.push((key.to_string(), value.to_owned()));
        }
    })
    .map_or_else(Vec::new, |()| entries)
}

fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children_with_tokens().filter_map(|e| e.into_token())
}

fn token(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    tokens(node).find(|t| t.kind() == kind)
}

fn text_of(node: &SyntaxNode, kind: SyntaxKind) -> Option<String> {
    token(node, kind).map(|t| t.text().trim().to_owned())
}

/// A name or value token's text, unquoted.
fn value(t: &SyntaxToken) -> String {
    match t.kind() {
        STRING => text::unquote(t.text()).to_owned(),
        _ => t.text().to_owned(),
    }
}

/// The attributes each statement takes.
fn allowed(kw: &str) -> &'static [&'static str] {
    match kw {
        "commit" => &["id", "type", "tag", "msg"],
        "branch" => &["order"],
        "merge" => &["id", "type", "tag"],
        "cherry-pick" => &["id", "parent", "tag"],
        _ => &[],
    }
}

/// A short, stable hash for generated ids (FNV-1a).
fn hash(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

struct State {
    name: String,
    /// `order:`, or `0.k` for the k-th branch declared (MGIT-2).
    order: f64,
    head: Option<usize>,
}

/// A statement's attributes.
#[derive(Default)]
struct Attrs {
    id: Option<(String, TextRange)>,
    kind: CommitType,
    tags: Vec<String>,
    message: Option<String>,
    order: Option<f64>,
    parent: Option<(String, TextRange)>,
}

struct Lowerer {
    graph: GitGraph,
    diagnostics: Vec<Diagnostic>,
    branches: Vec<State>,
    current: usize,
    ids: HashMap<String, usize>,
    /// Branch name to its index in `branches`.
    names: HashMap<String, usize>,
}

impl Lowerer {
    fn new() -> Self {
        Lowerer {
            graph: GitGraph::default(),
            diagnostics: Vec::new(),
            branches: vec![State {
                name: "main".to_owned(),
                order: 0.0,
                head: None,
            }],
            current: 0,
            ids: HashMap::new(),
            names: HashMap::from([("main".to_owned(), 0)]),
        }
    }

    fn error(&mut self, range: TextRange, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    /// A `config.gitGraph` entry, applied before any statement (MGIT-2).
    fn config(&mut self, key: &str, value: &str, range: TextRange) {
        match key {
            "mainBranchName" if !value.is_empty() => {
                self.names.remove(&self.branches[0].name);
                self.names.insert(value.to_owned(), 0);
                self.branches[0].name = value.to_owned();
            }
            "mainBranchOrder" => match value.parse::<f64>() {
                Ok(n) if n.is_finite() => self.branches[0].order = n,
                _ => self.error(range, "`mainBranchOrder` takes a number"),
            },
            _ => {}
        }
    }

    fn branch_index(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied()
    }

    fn attrs(&mut self, stmt: &SyntaxNode, kw: &str) -> Attrs {
        let mut out = Attrs::default();
        for a in stmt.children().filter(|n| n.kind() == ATTR) {
            let Some(v) = tokens(&a).find(|t| matches!(t.kind(), STRING | IDENT | NUMBER)) else {
                continue;
            };
            let range = a.text_range();
            // A commit's bare `"..."` is its message.
            let key = token(&a, ATTR_KEY);
            let key = key.as_ref().map_or("msg", |k| k.text());
            if !allowed(kw).contains(&key) {
                self.error(range, format!("`{key}` does not apply to `{kw}`"));
                continue;
            }
            let text = value(&v);
            match key {
                "id" => out.id = Some((text, v.text_range())),
                "parent" => out.parent = Some((text, v.text_range())),
                "tag" => out.tags.push(text),
                "msg" => out.message = Some(text),
                "type" => match text.as_str() {
                    "NORMAL" => out.kind = CommitType::Normal,
                    "REVERSE" => out.kind = CommitType::Reverse,
                    "HIGHLIGHT" => out.kind = CommitType::Highlight,
                    _ => self.error(
                        v.text_range(),
                        "expected `NORMAL`, `REVERSE`, or `HIGHLIGHT`",
                    ),
                },
                _ => match text.parse::<f64>() {
                    Ok(n) if v.kind() == NUMBER && n.is_finite() => out.order = Some(n),
                    _ => self.error(v.text_range(), "`order` takes a whole number"),
                },
            }
        }
        out
    }

    fn statement(&mut self, stmt: &SyntaxNode) {
        let Some(kw) = token(stmt, GIT_KW) else {
            return;
        };
        let kw = kw.text().to_owned();
        // A statement with a syntax error, anywhere in it, is skipped; an attribute without a
        // value is one at the end of a line.
        let incomplete = |n: &SyntaxNode| {
            n.kind() == ATTR && !tokens(n).any(|t| matches!(t.kind(), STRING | IDENT | NUMBER))
        };
        if stmt
            .descendants()
            .any(|n| n.kind() == ERROR || incomplete(&n))
        {
            return;
        }
        let name = tokens(stmt)
            .find(|t| matches!(t.kind(), IDENT | STRING))
            .map(|t| (value(&t), t.text_range()));
        let attrs = self.attrs(stmt, &kw);
        let range = stmt.text_range();
        match (kw.as_str(), name) {
            ("commit", _) => self.commit(attrs, Vec::new(), None, range),
            ("branch", Some((name, at))) => self.branch(name, at, attrs.order),
            ("checkout" | "switch", Some((name, at))) => match self.branch_index(&name) {
                Some(i) => self.current = i,
                None => self.error(at, format!("unknown branch `{name}`")),
            },
            ("merge", Some((name, at))) => self.merge(name, at, attrs, range),
            ("cherry-pick", _) => self.cherry_pick(attrs, range),
            _ => {}
        }
    }

    /// Adds a commit on the current branch after its head, plus `extra` parents.
    fn commit(
        &mut self,
        attrs: Attrs,
        extra: Vec<usize>,
        cherry_pick: Option<String>,
        range: TextRange,
    ) {
        let index = self.graph.commits.len();
        let show_id = cherry_pick.is_none() && (extra.is_empty() || attrs.id.is_some());
        let id = match attrs.id {
            Some((id, at)) => {
                if self.ids.contains_key(&id) {
                    self.error(at, format!("commit id `{id}` is already used"));
                    return;
                }
                id
            }
            None => {
                let branch = &self.branches[self.current].name;
                // Rehash with a counter past ids already written, so ids stay unique.
                let mut seed = format!("{index}:{branch}");
                let mut n = 0u32;
                loop {
                    let id = format!("{index}-{:07x}", hash(&seed) & 0x0fff_ffff);
                    if !self.ids.contains_key(&id) {
                        break id;
                    }
                    n += 1;
                    seed = format!("{index}:{branch}:{n}");
                }
            }
        };
        let mut parents: Vec<usize> = self.branches[self.current].head.into_iter().collect();
        parents.extend(extra);
        self.ids.insert(id.clone(), index);
        self.graph.commits.push(Commit {
            id,
            kind: attrs.kind,
            branch: self.current,
            parents,
            tags: attrs.tags,
            message: attrs.message,
            cherry_pick,
            show_id,
            range,
        });
        self.branches[self.current].head = Some(index);
    }

    fn branch(&mut self, name: String, at: TextRange, order: Option<f64>) {
        if self.branch_index(&name).is_some() {
            self.error(at, format!("branch `{name}` already exists"));
            return;
        }
        let k = self.branches.len();
        let order = order.unwrap_or_else(|| format!("0.{k}").parse().unwrap_or(0.0));
        let head = self.branches[self.current].head;
        self.names.insert(name.clone(), k);
        self.branches.push(State { name, order, head });
        self.current = k;
    }

    fn merge(&mut self, name: String, at: TextRange, attrs: Attrs, range: TextRange) {
        let Some(other) = self.branch_index(&name) else {
            self.error(at, format!("unknown branch `{name}`"));
            return;
        };
        let current = &self.branches[self.current];
        let problem = if other == self.current {
            Some(format!("cannot merge `{name}` into itself"))
        } else if current.head.is_none() {
            Some(format!(
                "cannot merge into `{}`, which has no commits",
                current.name
            ))
        } else if self.branches[other].head.is_none() {
            Some(format!("cannot merge `{name}`, which has no commits"))
        } else if self.branches[other].head == current.head {
            Some(format!(
                "`{name}` and `{}` have the same head",
                current.name
            ))
        } else {
            None
        };
        if let Some(message) = problem {
            self.error(at, message);
            return;
        }
        let Some(head) = self.branches[other].head else {
            self.error(at, "the merged branch has no head");
            return;
        };
        self.commit(attrs, vec![head], None, range);
    }

    fn cherry_pick(&mut self, mut attrs: Attrs, range: TextRange) {
        let Some((id, at)) = attrs.id.take() else {
            self.error(range, "`cherry-pick` needs `id: \"...\"`");
            return;
        };
        let Some(&source) = self.ids.get(&id) else {
            self.error(at, format!("unknown commit `{id}`"));
            return;
        };
        let commit = &self.graph.commits[source];
        if commit.branch == self.current {
            self.error(at, format!("commit `{id}` is already on this branch"));
            return;
        }
        if self.branches[self.current].head.is_none() {
            let name = self.branches[self.current].name.clone();
            self.error(
                range,
                format!("cannot cherry-pick onto `{name}`, which has no commits"),
            );
            return;
        }
        let merge = commit.is_merge();
        let mut tag = format!("cherry-pick:{id}");
        if let Some((p, pat)) = &attrs.parent {
            if !commit
                .parents
                .iter()
                .any(|&i| self.graph.commits[i].id == *p)
            {
                let message = format!("`{p}` is not a parent of `{id}`");
                let pat = *pat;
                self.error(pat, message);
                return;
            }
            if merge {
                tag = format!("{tag}|parent:{p}");
            }
        } else if merge {
            self.error(
                at,
                format!("`{id}` is a merge: name one of its parents with `parent:`"),
            );
            return;
        }
        // `tag: ""` leaves the commit without one.
        if attrs.tags.is_empty() {
            attrs.tags.push(tag);
        }
        attrs.tags.retain(|t| !t.is_empty());
        self.commit(attrs, Vec::new(), Some(id), range);
    }

    fn finish(mut self) -> (GitGraph, Vec<Diagnostic>) {
        // Sort by order, ties in declaration order (MGIT-2).
        let mut order: Vec<usize> = (0..self.branches.len()).collect();
        order.sort_by(|&a, &b| self.branches[a].order.total_cmp(&self.branches[b].order));
        let mut position = vec![0; order.len()];
        for (pos, &i) in order.iter().enumerate() {
            position[i] = pos;
        }
        for c in &mut self.graph.commits {
            c.branch = position[c.branch];
        }
        self.graph.branches = order
            .iter()
            .map(|&i| Branch {
                name: self.branches[i].name.clone(),
            })
            .collect();
        (self.graph, self.diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_stable() {
        assert_eq!(hash(""), 0x811c_9dc5);
        assert_ne!(hash("0:main"), hash("1:main"));
    }

    #[test]
    fn generated_ids_skip_written_ones() {
        let taken = format!("1-{:07x}", hash("1:main") & 0x0fff_ffff);
        let src = format!(
            "gitGraph\n  commit id: \"{taken}\"\n  commit\n  branch dev\n  commit\n  cherry-pick id: \"{taken}\"\n"
        );
        let (graph, d) = crate::git::parse(&src).lower();
        assert!(d.is_empty(), "{d:?}");
        let ids: Vec<&str> = graph.commits.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), 4, "{ids:?}");
        assert_eq!(ids[0], taken);
        assert_ne!(ids[1], taken);
        assert!(ids[1].starts_with("1-"), "{ids:?}");
        // The cherry-pick copies the written commit, not the generated one.
        assert_eq!(
            graph.commits[3].cherry_pick.as_deref(),
            Some(taken.as_str())
        );
        assert_eq!(graph.commits[3].parents, [2]);
        // Same source, same ids (MGIT-2).
        let (again, _) = crate::git::parse(&src).lower();
        assert_eq!(again.commits[1].id, ids[1]);
    }
}
