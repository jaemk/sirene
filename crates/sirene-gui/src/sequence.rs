//! Drawing edits on a Mermaid sequence diagram (WYSIWY-21). Participants are `Item::Node` by
//! id and messages `Item::Edge` by their place among the diagram's messages. Mindmaps
//! (WYSIWY-26) and timelines (WYSIWY-27), also drawn from `Document::other`, take the same
//! paths: mindmap nodes and timeline periods are `Item::Node` by index, and timeline events
//! `Item::Edge` by their place among every period's events. So do lists of items (WYSIWY-28),
//! each item an `Item::Node` by index.

use std::collections::HashMap;
use std::ops::Range;

use gpui::{Context, Window};
use sirene_core::flowchart::edit::TextEdit;
use sirene_core::items::Items;
use sirene_core::mindmap;
use sirene_core::scene::Owner;
use sirene_core::sequence::edit;
use sirene_core::timeline::{self, Text};

use crate::SetMessageArrow;
use crate::drawing::{Item, NEW_NODE};
use crate::viewer::Viewer;

/// The label of a new timeline period, and of a new event (WYSIWY-27).
const NEW_PERIOD: &str = "New period";
const NEW_EVENT: &str = "New event";

/// What a diagram drawn from `Document::other` holds, by item kind: enough to find any item's
/// scene owner and to list every item without reading the document again.
pub(crate) enum SceneItems<'a> {
    /// A list of items (WYSIWY-28): nodes by index.
    List { count: usize },
    /// A timeline (WYSIWY-27): periods are nodes by index, events edges.
    Timeline { periods: usize, events: usize },
    /// A mindmap (WYSIWY-26): nodes by index.
    Mindmap { nodes: usize },
    /// A sequence diagram (WYSIWY-21): participants are nodes by id, messages edges.
    Sequence {
        participants: Vec<&'a str>,
        ids: HashMap<&'a str, usize>,
        messages: usize,
    },
}

impl SceneItems<'_> {
    /// The scene owner of `item`, while it exists.
    pub(crate) fn owner(&self, item: &Item) -> Option<Owner> {
        let index = |id: &str, n: usize| id.parse().ok().filter(|&i| i < n);
        match (self, item) {
            (Self::List { count: n }, Item::Node(id))
            | (Self::Timeline { periods: n, .. }, Item::Node(id))
            | (Self::Mindmap { nodes: n }, Item::Node(id)) => index(id, *n).map(Owner::Node),
            (Self::Sequence { ids, .. }, Item::Node(id)) => {
                ids.get(id.as_str()).copied().map(Owner::Node)
            }
            (Self::Timeline { events: n, .. }, Item::Edge(e))
            | (Self::Sequence { messages: n, .. }, Item::Edge(e)) => {
                (e < n).then_some(Owner::Edge(*e))
            }
            (Self::List { .. } | Self::Mindmap { .. }, Item::Edge(_)) => None,
        }
    }

    /// The node items, in the order their scene owners number them.
    pub(crate) fn nodes(&self) -> Vec<Item> {
        match self {
            Self::List { count: n }
            | Self::Timeline { periods: n, .. }
            | Self::Mindmap { nodes: n } => (0..*n).map(|i| Item::Node(i.to_string())).collect(),
            Self::Sequence { participants, .. } => participants
                .iter()
                .map(|id| Item::Node((*id).to_owned()))
                .collect(),
        }
    }

    /// Every item: the nodes, then the edges.
    pub(crate) fn all(&self) -> Vec<Item> {
        let edges = match self {
            Self::Timeline { events: n, .. } | Self::Sequence { messages: n, .. } => *n,
            Self::List { .. } | Self::Mindmap { .. } => 0,
        };
        let mut items = self.nodes();
        items.extend((0..edges).map(Item::Edge));
        items
    }
}

impl Viewer {
    /// Sets the arrow of the selected messages (WYSIWY-21).
    pub(crate) fn set_message_arrow(
        &mut self,
        a: &SetMessageArrow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.doc.sequence().is_none() {
            return;
        }
        let src = self.doc.source.clone();
        let mut out = src.clone();
        for n in self.selected_edges() {
            if let Some(e) = edit::set_message_arrow(&out, n, &a.arrow) {
                out = e.apply(&out);
            }
        }
        if let Some(e) = TextEdit::between(&src, &out) {
            self.record(e, window, cx);
        }
    }

    /// The mindmap node `item` names, by index (WYSIWY-26).
    fn mindmap_node(&self, item: &Item) -> Option<usize> {
        let map = self.doc.mindmap()?;
        match item {
            Item::Node(id) => id.parse().ok().filter(|&i| i < map.nodes.len()),
            Item::Edge(_) => None,
        }
    }

    /// The periods and the events of the timeline, by index (WYSIWY-27).
    fn timeline_parts(&self) -> Option<(Vec<&Text>, Vec<&Text>)> {
        let t = self.doc.timeline()?;
        let periods = t.periods().map(|(_, p)| &p.label).collect();
        let events = t.periods().flat_map(|(_, p)| &p.events).collect();
        Some((periods, events))
    }

    /// The timeline period `item` names, by index.
    fn timeline_period(&self, item: &Item) -> Option<usize> {
        let periods = self.doc.timeline()?.periods().count();
        match item {
            Item::Node(id) => id.parse().ok().filter(|&i| i < periods),
            Item::Edge(_) => None,
        }
    }

    /// The items of a sequence diagram, a mindmap, a timeline, or a list of items, read once so
    /// that looking up many items costs one pass over the document.
    pub(crate) fn scene_items(&self) -> Option<SceneItems<'_>> {
        if let Some(list) = self.doc.items() {
            return Some(SceneItems::List {
                count: list.count(&self.doc.source),
            });
        }
        if let Some(t) = self.doc.timeline() {
            return Some(SceneItems::Timeline {
                periods: t.periods().count(),
                events: t.periods().map(|(_, p)| p.events.len()).sum(),
            });
        }
        if let Some(map) = self.doc.mindmap() {
            return Some(SceneItems::Mindmap {
                nodes: map.nodes.len(),
            });
        }
        let seq = self.doc.sequence()?;
        let participants: Vec<&str> = seq.participants.iter().map(|p| p.id.as_str()).collect();
        let mut ids = HashMap::new();
        for (i, id) in participants.iter().enumerate() {
            // The first participant with an id.
            ids.entry(*id).or_insert(i);
        }
        Some(SceneItems::Sequence {
            participants,
            ids,
            messages: seq.messages().count(),
        })
    }

    /// The list and index of the list item `item` names (WYSIWY-28).
    fn list_item(&self, item: &Item) -> Option<(Items, usize)> {
        let list = self.doc.items()?;
        match item {
            Item::Node(id) => (id.parse().ok())
                .filter(|&i| i < list.count(&self.doc.source))
                .map(|i| (list, i)),
            Item::Edge(_) => None,
        }
    }

    /// The item scene owner `owner` draws, on a sequence diagram, a mindmap, a timeline, or a
    /// list of items.
    pub(crate) fn sequence_item(&self, owner: Owner) -> Option<Item> {
        if let Some(list) = self.doc.items() {
            return match owner {
                Owner::Node(i) if i < list.count(&self.doc.source) => {
                    Some(Item::Node(i.to_string()))
                }
                _ => None,
            };
        }
        if let Some((periods, events)) = self.timeline_parts() {
            return match owner {
                Owner::Node(i) if i < periods.len() => Some(Item::Node(i.to_string())),
                Owner::Edge(n) if n < events.len() => Some(Item::Edge(n)),
                _ => None,
            };
        }
        if let Some(map) = self.doc.mindmap() {
            return match owner {
                Owner::Node(i) if i < map.nodes.len() => Some(Item::Node(i.to_string())),
                _ => None,
            };
        }
        let seq = self.doc.sequence()?;
        match owner {
            Owner::Node(i) => seq.participants.get(i).map(|p| Item::Node(p.id.clone())),
            Owner::Edge(n) => (n < seq.messages().count()).then_some(Item::Edge(n)),
            Owner::Cluster(_) | Owner::Diagram => None,
        }
    }

    /// The scene owner of `item`, while it exists, on a sequence diagram.
    pub(crate) fn sequence_owner(&self, item: &Item) -> Option<Owner> {
        self.scene_items()?.owner(item)
    }

    /// The source of `item`, on a sequence diagram.
    pub(crate) fn sequence_range(&self, item: &Item) -> Option<Range<usize>> {
        let src = &self.doc.source;
        if self.doc.items().is_some() {
            let (list, i) = self.list_item(item)?;
            return list.range(src, i);
        }
        if self.doc.timeline().is_some() {
            return match item {
                Item::Node(_) => timeline::edit::period_range(src, self.timeline_period(item)?),
                Item::Edge(n) => timeline::edit::event_range(src, *n),
            };
        }
        if self.doc.mindmap().is_some() {
            return mindmap::edit::node_range(src, self.mindmap_node(item)?);
        }
        match item {
            Item::Node(id) => edit::participant_range(src, id),
            Item::Edge(n) => edit::message_range(src, *n),
        }
    }

    /// The text the label field starts with for `item`, on a sequence diagram.
    pub(crate) fn sequence_label(&self, item: &Item) -> Option<String> {
        if self.doc.items().is_some() {
            let (list, i) = self.list_item(item)?;
            return list.label(&self.doc.source, i);
        }
        if let Some((periods, events)) = self.timeline_parts() {
            let lines = match item {
                Item::Node(_) => periods[self.timeline_period(item)?],
                Item::Edge(n) => *events.get(*n)?,
            };
            return Some(lines.join("\n"));
        }
        if let Some(map) = self.doc.mindmap() {
            return Some(map.nodes[self.mindmap_node(item)?].label.text.clone());
        }
        let seq = self.doc.sequence()?;
        let lines = match item {
            Item::Node(id) => &seq.participants.iter().find(|p| p.id == *id)?.label,
            Item::Edge(n) => &seq.messages().nth(*n)?.text,
        };
        Some(lines.join("\n"))
    }

    /// The edit giving `item` the label `text`, on a sequence diagram.
    pub(crate) fn sequence_rename(&self, item: &Item, text: &str) -> Option<TextEdit> {
        let src = &self.doc.source;
        if self.doc.items().is_some() {
            let (list, i) = self.list_item(item)?;
            return list.set_label(src, i, text);
        }
        if self.doc.timeline().is_some() {
            return match item {
                Item::Node(_) => {
                    timeline::edit::set_period_label(src, self.timeline_period(item)?, text)
                }
                Item::Edge(n) => timeline::edit::set_event_text(src, *n, text),
            };
        }
        if self.doc.mindmap().is_some() {
            return mindmap::edit::set_label(src, self.mindmap_node(item)?, text);
        }
        match item {
            Item::Node(id) => edit::set_participant_label(src, id, text),
            Item::Edge(n) => edit::set_message_text(src, *n, text),
        }
    }

    /// Adds a participant, with a message to it from `from` when given, as one change; then
    /// selects it and opens its label.
    pub(crate) fn add_participant(
        &mut self,
        from: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let src = self.doc.source.clone();
        // On a list of items: after `from` or the one selected item, or at the end.
        if let Some(list) = self.doc.items() {
            let selected = match self.selection.as_slice() {
                [item] => self.list_item(item),
                _ => None,
            };
            let after = (from.and_then(|f| self.list_item(&Item::Node(f))))
                .or(selected)
                .map(|(_, i)| i);
            let Some((i, e)) = list.add(&src, after, list.new_label()) else {
                return;
            };
            self.record(e, window, cx);
            let item = Item::Node(i.to_string());
            self.select(vec![item.clone()], cx);
            self.edit_label(item, window, cx);
            return;
        }
        // On a timeline: an event of `from` or the one selected period, or a period at the end.
        if self.doc.timeline().is_some() {
            let selected = match self.selection.as_slice() {
                [item] => self.timeline_period(item),
                _ => None,
            };
            let period = from
                .and_then(|f| self.timeline_period(&Item::Node(f)))
                .or(selected);
            let added = match period {
                Some(i) => {
                    timeline::edit::add_event(&src, i, NEW_EVENT).map(|(n, e)| (Item::Edge(n), e))
                }
                None => timeline::edit::add_period(&src, None, NEW_PERIOD)
                    .map(|(i, e)| (Item::Node(i.to_string()), e)),
            };
            let Some((item, e)) = added else {
                return;
            };
            self.record(e, window, cx);
            self.select(vec![item.clone()], cx);
            self.edit_label(item, window, cx);
            return;
        }
        // On a mindmap: a child of `from`, of the one selected node, or of the root.
        if let Some(map) = self.doc.mindmap() {
            let selected = match self.selection.as_slice() {
                [item] => self.mindmap_node(item),
                _ => None,
            };
            let parent = from
                .and_then(|f| self.mindmap_node(&Item::Node(f)))
                .or(selected)
                .or((!map.nodes.is_empty()).then_some(0));
            let Some((i, e)) = mindmap::edit::add_node(&src, parent, NEW_NODE) else {
                return;
            };
            self.record(e, window, cx);
            let item = Item::Node(i.to_string());
            self.select(vec![item.clone()], cx);
            self.edit_label(item, window, cx);
            return;
        }
        let (id, add) = edit::add_participant(&src, NEW_NODE);
        let mut out = add.apply(&src);
        if let Some(from) = &from {
            out = edit::add_message(&out, from, &id, "").apply(&out);
        }
        if let Some(e) = TextEdit::between(&src, &out) {
            self.record(e, window, cx);
        }
        let item = Item::Node(id);
        self.select(vec![item.clone()], cx);
        self.edit_label(item, window, cx);
    }

    /// Adds a message from `from` to `to` after the last statement; then selects it and opens
    /// its text.
    pub(crate) fn add_message(
        &mut self,
        from: &str,
        to: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.doc.sequence().is_none() {
            return;
        }
        let e = edit::add_message(&self.doc.source, from, to, "");
        self.record(e, window, cx);
        let Some(seq) = self.doc.sequence() else {
            return;
        };
        let Some(n) = seq.messages().count().checked_sub(1) else {
            return;
        };
        let item = Item::Edge(n);
        self.select(vec![item.clone()], cx);
        self.edit_label(item, window, cx);
    }

    /// Deletes the selected participants and messages.
    pub(crate) fn sequence_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.doc.items() {
            let items: Vec<usize> = (self.selection.iter())
                .filter_map(|i| self.list_item(i).map(|(_, i)| i))
                .collect();
            let e = list.delete(&self.doc.source, &items);
            self.select(Vec::new(), cx);
            if let Some(e) = e {
                self.record(e, window, cx);
            }
            return;
        }
        if self.doc.timeline().is_some() {
            let periods: Vec<usize> = (self.selection.iter())
                .filter_map(|i| self.timeline_period(i))
                .collect();
            let events = self.selected_edges();
            let e = timeline::edit::delete(&self.doc.source, &periods, &events);
            self.select(Vec::new(), cx);
            if let Some(e) = e {
                self.record(e, window, cx);
            }
            return;
        }
        if self.doc.mindmap().is_some() {
            let nodes: Vec<usize> = (self.selection.iter())
                .filter_map(|i| self.mindmap_node(i))
                .collect();
            let e = mindmap::edit::delete(&self.doc.source, &nodes);
            self.select(Vec::new(), cx);
            if let Some(e) = e {
                self.record(e, window, cx);
            }
            return;
        }
        let participants = self.selected_nodes();
        let participants: Vec<&str> = participants.iter().map(String::as_str).collect();
        let messages = self.selected_edges();
        let e = edit::delete(&self.doc.source, &participants, &messages);
        self.select(Vec::new(), cx);
        if let Some(e) = e {
            self.record(e, window, cx);
        }
    }
}
