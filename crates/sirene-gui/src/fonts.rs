//! The fonts panel: the family and text size of the source pane and of the drawing (GUISHE-14).

use gpui::component::button::{Button, ButtonVariants};
use gpui::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui::component::{ActiveTheme, IndexPath};
use gpui::{
    AppContext, Context, Entity, IntoElement, Render, SharedString, Subscription, Window, div,
    prelude::*,
};
use sirene_core::scene::{Theme, font};

use crate::settings::{self, FONT_SIZES, FontChoice, Settings};

/// The list entry that keeps the default family.
pub const DEFAULT: &str = "Default";

/// Which text a font applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Editor,
    Diagram,
}

pub const TARGETS: [Target; 2] = [Target::Editor, Target::Diagram];

impl Target {
    fn title(self) -> &'static str {
        match self {
            Target::Editor => "Editor",
            Target::Diagram => "Diagram",
        }
    }

    /// Prefix of the panel's element ids.
    fn id(self) -> &'static str {
        match self {
            Target::Editor => "editor",
            Target::Diagram => "diagram",
        }
    }

    pub fn choice(self, settings: &Settings) -> &FontChoice {
        match self {
            Target::Editor => &settings.editor_font,
            Target::Diagram => &settings.diagram_font,
        }
    }

    fn choice_mut(self, settings: &mut Settings) -> &mut FontChoice {
        match self {
            Target::Editor => &mut settings.editor_font,
            Target::Diagram => &mut settings.diagram_font,
        }
    }
}

/// `size` moved by `step` pixels from `default` when unset, kept within [`FONT_SIZES`].
pub fn stepped(size: Option<f32>, default: f32, step: f32) -> f32 {
    (size.unwrap_or(default).round() + step).clamp(*FONT_SIZES.start(), *FONT_SIZES.end())
}

type Families = SelectState<SearchableVec<SharedString>>;

pub struct FontPanel {
    /// One list per [`TARGETS`] entry.
    families: Vec<Entity<Families>>,
    _subscriptions: Vec<Subscription>,
}

impl FontPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let names: Vec<SharedString> = std::iter::once(DEFAULT.to_owned())
            .chain(font::families())
            .map(SharedString::from)
            .collect();
        let mut subscriptions = Vec::new();
        let families: Vec<_> = TARGETS
            .into_iter()
            .map(|target| {
                let chosen = target.choice(settings::get(cx)).family.as_deref();
                let row = chosen.map_or(Some(0), |f| names.iter().position(|n| n == f));
                let state = cx.new(|cx| {
                    SelectState::new(
                        SearchableVec::new(names.clone()),
                        row.map(|row| IndexPath::default().row(row)),
                        window,
                        cx,
                    )
                    .searchable(true)
                });
                subscriptions.push(cx.subscribe(
                    &state,
                    move |_, _, e: &SelectEvent<SearchableVec<SharedString>>, cx| {
                        let SelectEvent::Confirm(Some(name)) = e else {
                            return;
                        };
                        let family = (name.as_ref() != DEFAULT).then(|| name.to_string());
                        log::debug!("{} font: {family:?}", target.id());
                        settings::update(cx, |s| target.choice_mut(s).family = family);
                    },
                ));
                state
            })
            .collect();
        // Another window's panel changed a font.
        subscriptions.push(
            cx.observe_global_in::<Settings>(window, |panel, window, cx| {
                for (target, state) in TARGETS.into_iter().zip(&panel.families) {
                    let family = target.choice(settings::get(cx)).family.clone();
                    let name = SharedString::from(family.unwrap_or_else(|| DEFAULT.to_owned()));
                    if state.read(cx).selected_value() != Some(&name) {
                        state.update(cx, |s, cx| s.set_selected_value(&name, window, cx));
                    }
                }
                cx.notify();
            }),
        );
        FontPanel {
            families,
            _subscriptions: subscriptions,
        }
    }

    fn size_row(&self, target: Target, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let size = target.choice(settings::get(cx)).size;
        let default = match target {
            Target::Editor => f32::from(cx.theme().mono_font_size),
            Target::Diagram => Theme::LIGHT.font_size,
        };
        let button = |what: &'static str, label: &'static str, next: Option<f32>| {
            let id = SharedString::from(format!("{}-size-{what}", target.id()));
            let selector = id.to_string();
            div().debug_selector(move || selector).child(
                Button::new(id)
                    .ghost()
                    .compact()
                    .label(label)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        settings::update(cx, |s| target.choice_mut(s).size = next);
                    })),
            )
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .child(format!("Size {}", size.unwrap_or(default)))
            .child(button("smaller", "-", Some(stepped(size, default, -1.0))))
            .child(button("larger", "+", Some(stepped(size, default, 1.0))))
            .child(button("reset", "Reset", None))
    }
}

impl Render for FontPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = TARGETS
            .into_iter()
            .zip(self.families.clone())
            .map(|(target, state)| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(format!("{} font", target.title()))
                    .child(Select::new(&state))
                    .child(self.size_row(target, cx))
            })
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_2()
            .text_sm()
            .children(rows)
    }
}
