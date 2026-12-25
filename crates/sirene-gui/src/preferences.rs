//! The Settings window: the keys of the settings file as controls (GUISHE-14, GUISHE-16).

use gpui::component::button::Button;
use gpui::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui::component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
    Settings as SettingPages, SettingsState,
};
use gpui::component::{ActiveTheme, IndexPath};
use gpui::{
    App, AppContext, Axis, Bounds, Context, Entity, Focusable, IntoElement, Render, SharedString,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use sirene_core::Error;
use sirene_core::scene::{Theme, font};

use crate::settings::{self, Config, FONT_SIZES, FontChoice, Named, Settings, TAB_SIZES};
use crate::{About, CloseWindow};

/// The list entry that keeps the default font family.
const DEFAULT: &str = "Default";
/// The window's size when the screen has room for it.
const SIZE: (f32, f32) = (720.0, 520.0);
/// How many of the file's problems are listed.
const PROBLEMS: usize = 3;

/// Which text a font applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Editor,
    Diagram,
}

const TARGETS: [Target; 2] = [Target::Editor, Target::Diagram];

impl Target {
    fn choice(self, config: &Config) -> &FontChoice {
        match self {
            Target::Editor => &config.editor_font,
            Target::Diagram => &config.diagram_font,
        }
    }

    fn choice_mut(self, config: &mut Config) -> &mut FontChoice {
        match self {
            Target::Editor => &mut config.editor_font,
            Target::Diagram => &mut config.diagram_font,
        }
    }

    fn default_size(self, cx: &App) -> f32 {
        match self {
            Target::Editor => f32::from(cx.theme().mono_font_size),
            Target::Diagram => Theme::LIGHT.font_size,
        }
    }
}

type Families = SelectState<SearchableVec<SharedString>>;

pub struct Preferences {
    /// The page shown and the search.
    pages: Entity<SettingsState>,
    /// The font lists, one per [`TARGETS`] entry.
    families: Vec<Entity<Families>>,
    /// Why the settings file could not be opened.
    error: Option<Error>,
    _subscriptions: Vec<Subscription>,
}

/// Whether the Settings window is being opened, when no window shows it yet.
#[derive(Default)]
struct Opening(bool);
impl gpui::Global for Opening {}

/// Whether `window` is the Settings window.
fn is_shown_in(window: &Window, cx: &App) -> bool {
    let view = gpui::base::Root::read(window, cx).view().clone();
    view.downcast::<Preferences>().is_ok()
}

/// Opens the Settings window, or brings it forward.
pub fn open(cx: &mut App) {
    for handle in cx.windows() {
        let shown = handle.update(cx, |_, window, cx| {
            let shown = is_shown_in(window, cx);
            if shown {
                window.activate_window();
            }
            shown
        });
        if shown.unwrap_or(false) {
            return;
        }
    }
    if std::mem::replace(&mut cx.default_global::<Opening>().0, true) {
        return;
    }
    let (w, h) = settings::fit_window(SIZE, crate::screen(cx));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(w), px(h)),
            cx,
        ))),
        window_min_size: Some(size(px(360.0), px(240.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("sirene Settings".into()),
            ..Default::default()
        }),
        app_id: Some("sirene".into()),
        ..Default::default()
    };
    let opening = gpui::open_window(options, cx, |window, cx| {
        cx.new(|cx| Preferences::new(window, cx))
    });
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| {
            cx.default_global::<Opening>().0 = false;
            if let Err(e) = opened {
                let source = e.reallocate_into_boxed_dyn_error_without_backtrace();
                let error = Error::with_boxed_source("cannot open the Settings window", source);
                crate::report_app_error(error, cx);
            }
        });
    })
    .detach();
}

/// Closes the Settings window once no diagram's window is left, so that the app can end.
pub fn close_with_last_viewer(cx: &mut App) {
    cx.on_window_closed(|cx, _| {
        let mut settings = None;
        for handle in cx.windows() {
            let is_settings = handle.update(cx, |_, window, cx| is_shown_in(window, cx));
            match is_settings {
                Ok(true) => settings = Some(handle),
                _ => return,
            }
        }
        if let Some(settings) = settings {
            let _ = settings.update(cx, |_, window, _| window.remove_window());
        }
    })
    .detach();
}

/// A setting with a few named values, as a list of them.
fn choice<T: Named>(
    title: &'static str,
    get: fn(&Config) -> T,
    set: fn(&mut Config, T),
) -> SettingItem {
    let options = (T::ALL.iter())
        .map(|(_, name, label)| ((*name).into(), (*label).into()))
        .collect();
    let field = SettingField::dropdown(
        options,
        move |cx| get(settings::config(cx)).name().into(),
        move |name: SharedString, cx| {
            if let Some(value) = T::named(&name) {
                settings::update(cx, |c| set(c, value));
            }
        },
    );
    SettingItem::new(title, field.default_value(get(&Config::default()).name()))
}

/// A setting that is on or off.
fn switch(
    title: &'static str,
    get: fn(&Config) -> bool,
    set: fn(&mut Config, bool),
) -> SettingItem {
    let field = SettingField::switch(
        move |cx| get(settings::config(cx)),
        move |on, cx| settings::update(cx, |c| set(c, on)),
    );
    SettingItem::new(title, field.default_value(get(&Config::default())))
}

fn tab_size() -> SettingItem {
    let options = NumberFieldOptions {
        min: *TAB_SIZES.start() as f64,
        max: *TAB_SIZES.end() as f64,
        step: 1.0,
    };
    let field = SettingField::number_input(
        options,
        |cx| settings::config(cx).tab_size as f64,
        // A fraction typed is cut off.
        |size, cx| settings::update(cx, |c| c.tab_size = size as usize),
    );
    SettingItem::new(
        "Tab Size",
        field.default_value(Config::default().tab_size as f64),
    )
}

fn font_size(target: Target, cx: &App) -> SettingItem {
    /// `size` with the digits it is written with, as `f64::from` would add more.
    fn exact(size: f32) -> f64 {
        size.to_string().parse().unwrap_or_else(|_| f64::from(size))
    }
    let default = target.default_size(cx);
    let options = NumberFieldOptions {
        min: f64::from(*FONT_SIZES.start()),
        max: f64::from(*FONT_SIZES.end()),
        step: 1.0,
    };
    let field = SettingField::number_input(
        options,
        move |cx| exact(target.choice(settings::config(cx)).size.unwrap_or(default)),
        move |size, cx| {
            let size = Some(size as f32).filter(|s| *s != default);
            settings::update(cx, |c| target.choice_mut(c).size = size);
        },
    );
    SettingItem::new("Text Size", field.default_value(exact(default)))
}

fn font_family(target: Target, families: Entity<Families>) -> SettingItem {
    let field = SettingField::render(move |options, _, _| {
        let list = div().child(Select::new(&families));
        match options.layout() {
            Axis::Horizontal => list.w(px(220.0)),
            Axis::Vertical => list.w_full(),
        }
    });
    let field = field.on_reset(
        move |cx| target.choice(settings::config(cx)).family.is_some(),
        move |_, cx| settings::update(cx, |c| target.choice_mut(c).family = None),
    );
    SettingItem::new("Font", field).description(match target {
        Target::Editor => "The font of the source pane.",
        Target::Diagram => "The font of the drawing and its exports.",
    })
}

/// The window's pages, each a title and its settings, with `families` the font lists.
fn pages(families: &[Entity<Families>], cx: &App) -> Vec<(&'static str, Vec<SettingItem>)> {
    let fonts = |target: Target| {
        let list = TARGETS.iter().zip(families).find(|(t, _)| **t == target);
        list.map(|(_, list)| font_family(target, list.clone()))
            .into_iter()
            .chain([font_size(target, cx)])
    };
    let other = if cfg!(target_os = "macos") {
        "What scrolling does to the drawing. With Cmd held it does the other."
    } else {
        "What scrolling does to the drawing. With Ctrl held it does the other."
    };
    let mut editor: Vec<_> = fonts(Target::Editor).collect();
    editor.extend([
        switch(
            "Line Numbers",
            |c| c.line_numbers,
            |c, on| c.line_numbers = on,
        ),
        switch("Wrap Long Lines", |c| c.wrap, |c, on| c.wrap = on),
        tab_size().description("The spaces the Tab key indents by."),
        switch(
            "Complete While Typing",
            |c| c.completion,
            |c, on| c.completion = on,
        )
        .description("Ctrl+Space completes either way."),
    ]);
    vec![
        (
            "General",
            vec![
                choice(
                    "Appearance",
                    |c| c.appearance,
                    |c, appearance| c.appearance = appearance,
                )
                .description("The colors of windows and drawings."),
                choice("Scrolling", |c| c.scroll, |c, scroll| c.scroll = scroll).description(other),
            ],
        ),
        ("Editor", editor),
        ("Diagram", fonts(Target::Diagram).collect()),
        (
            "Export",
            vec![
                choice(
                    "Colors",
                    |c| c.export_theme,
                    |c, theme| c.export_theme = theme,
                )
                .description("The colors of exported files and copied images."),
                choice(
                    "Background",
                    |c| c.export_background,
                    |c, background| c.export_background = background,
                )
                .description("What exported files and copied images are drawn on."),
                choice(
                    "PNG Quality",
                    |c| c.png_quality,
                    |c, quality| c.png_quality = quality,
                )
                .description("The detail of exported PNG files."),
            ],
        ),
    ]
}

impl Preferences {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let names: Vec<SharedString> = std::iter::once(DEFAULT.to_owned())
            .chain(font::families())
            .map(SharedString::from)
            .collect();
        let mut subscriptions = Vec::new();
        let families: Vec<_> = TARGETS
            .into_iter()
            .map(|target| {
                let chosen = target.choice(settings::config(cx)).family.as_deref();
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
                        log::debug!("{target:?} font: {family:?}");
                        settings::update(cx, |c| target.choice_mut(c).family = family);
                    },
                ));
                state
            })
            .collect();
        // The file, a menu, or Reset All changed a setting.
        subscriptions.push(
            cx.observe_global_in::<Settings>(window, |this, window, cx| {
                for (target, state) in TARGETS.into_iter().zip(&this.families) {
                    let family = target.choice(settings::config(cx)).family.clone();
                    let name = SharedString::from(family.unwrap_or_else(|| DEFAULT.to_owned()));
                    if state.read(cx).selected_value() != Some(&name) {
                        state.update(cx, |s, cx| s.set_selected_value(&name, window, cx));
                    }
                }
                cx.notify();
            }),
        );
        let pages = cx.new(|cx| SettingsState::new(window, cx));
        // The keys of the window work once something in it has the keyboard.
        let focus = pages.focus_handle(cx);
        window.focus(&focus, cx);
        Preferences {
            pages,
            families,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    /// Opens the settings file with the system's editor for it, writing one first when there is
    /// none.
    pub fn open_file(&mut self, cx: &mut Context<Self>) {
        self.error = match settings::file_to_edit(cx) {
            Ok(file) => {
                log::debug!("opening {}", file.display());
                cx.open_with_system(&file);
                None
            }
            Err(error) => {
                log::error!("{}", error.report());
                Some(error)
            }
        };
        cx.notify();
    }

    /// What is wrong with the settings file, a line each: what in it cannot be used, and a
    /// failure to save or open it.
    pub fn problems(&self, cx: &App) -> Vec<String> {
        let found = settings::get(cx).problems();
        let mut lines: Vec<String> = found.iter().take(PROBLEMS).cloned().collect();
        if found.len() > PROBLEMS {
            lines.push(format!("and {} more", found.len() - PROBLEMS));
        }
        let errors = settings::last_error(cx).into_iter().chain(&self.error);
        lines.extend(errors.map(Error::report));
        lines
    }

    /// The file the settings are kept in, what is wrong with it, and a button that opens it.
    fn file_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let file = settings::get(cx).file().map(|f| f.display().to_string());
        let can_open = file.is_some();
        let theme = cx.theme();
        let problems = self.problems(cx).into_iter().map(SharedString::from);
        div()
            .id("settings-file")
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_4()
            .p_2()
            .text_sm()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .children(file.map(|file| {
                        div()
                            .w_full()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(theme.muted_foreground)
                            .child(file)
                    }))
                    .children(problems.map(|p| div().text_color(theme.danger).child(p))),
            )
            .children(can_open.then(|| {
                div()
                    .debug_selector(|| "open-settings-file".to_owned())
                    .child(
                        Button::new("open-settings-file")
                            .label("Open Settings File")
                            .on_click(cx.listener(|this, _, _, cx| this.open_file(cx))),
                    )
            }))
    }
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = pages(&self.families, cx)
            .into_iter()
            .map(|(title, items)| SettingPage::new(title).group(SettingGroup::new().items(items)));
        let pages = SettingPages::new("settings")
            .state(&self.pages)
            .sidebar_width(px(180.0))
            .pages(pages);
        div()
            .key_context("Preferences")
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &About, window, cx| crate::show_about(window, cx))
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(div().flex_1().min_h_0().w_full().child(pages))
            .child(self.file_bar(cx))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gpui::AnyWindowHandle;

    /// The Settings window, if one is open.
    pub fn shown(cx: &mut App) -> Option<(AnyWindowHandle, Entity<Preferences>)> {
        cx.windows().into_iter().find_map(|handle| {
            let view = handle.update(cx, |_, window, cx| {
                let view = gpui::base::Root::read(window, cx).view().clone();
                view.downcast::<Preferences>().ok()
            });
            Some((handle, view.ok()??))
        })
    }

    impl Preferences {
        /// Every setting the window shows.
        pub fn items(&self, cx: &App) -> Vec<SettingItem> {
            let pages = pages(&self.families, cx);
            pages.into_iter().flat_map(|(_, items)| items).collect()
        }
    }
}
