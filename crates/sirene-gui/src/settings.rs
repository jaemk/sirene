//! The settings file and the state file: what the user chose, and what the app remembers between
//! launches (GUISHE-10, GUISHE-11, GUISHE-14, GUISHE-16).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Global};
use sirene_core::scene::png::Quality;
use sirene_core::{Error, Result};

/// How many recent files are kept.
pub const RECENT: usize = 10;
/// The source pane's width when none is remembered.
pub const SOURCE_WIDTH: f32 = 480.0;
/// The source pane's least width.
pub const SOURCE_MIN: f32 = 160.0;
/// The width a new window leaves the drawing beside a remembered source pane.
pub const DRAWING_MIN: f32 = 240.0;
/// The largest remembered window side or source pane width, in pixels; past it a hand-edited
/// value is skipped, as a window that large can't be shown when no display size is known.
pub const MAX_SIDE: f32 = 32_768.0;
/// The text sizes a font setting may have, in pixels.
pub const FONT_SIZES: std::ops::RangeInclusive<f32> = 6.0..=72.0;
/// The widths a tab may have, in spaces.
pub const TAB_SIZES: std::ops::RangeInclusive<usize> = 1..=8;
/// How often the settings file is checked for changes.
const POLL: Duration = Duration::from_secs(1);

/// The remembered window size `want`, shrunk to fit a screen of `screen` (when known).
pub fn fit_window(want: (f32, f32), screen: Option<(f32, f32)>) -> (f32, f32) {
    match screen {
        Some((sw, sh)) => (want.0.min(sw), want.1.min(sh)),
        None => want,
    }
}

/// The remembered source pane `width`, narrowed so a window `window_width` wide keeps
/// `DRAWING_MIN` for the drawing, but no narrower than `SOURCE_MIN`.
pub fn source_width_in(width: f32, window_width: f32) -> f32 {
    width.min(window_width - DRAWING_MIN).max(SOURCE_MIN)
}

/// A setting with a few named values.
pub trait Named: Copy + PartialEq + 'static {
    /// Each value with its name in the file and its label in the Settings window.
    const ALL: &'static [(Self, &'static str, &'static str)];

    fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(v, ..)| *v == self)
            .map_or("", |(_, name, _)| name)
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, n, _)| *n == name)
            .map(|(v, ..)| *v)
    }
}

/// Which theme windows draw with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    /// Follow the system's light or dark appearance.
    #[default]
    System,
    Light,
    Dark,
}

impl Named for Appearance {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Appearance::System, "system", "Follow System"),
        (Appearance::Light, "light", "Light"),
        (Appearance::Dark, "dark", "Dark"),
    ];
}

impl Appearance {
    /// Whether to draw dark, given whether the system is dark.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }
}

/// What scrolling over the drawing does; with the secondary modifier it does the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scroll {
    #[default]
    Pan,
    Zoom,
}

impl Named for Scroll {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Scroll::Pan, "pan", "Pans"),
        (Scroll::Zoom, "zoom", "Zooms"),
    ];
}

/// The colors of exports and copied images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportTheme {
    /// As the window draws.
    #[default]
    Window,
    Light,
    Dark,
}

impl Named for ExportTheme {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (ExportTheme::Window, "window", "Same as Window"),
        (ExportTheme::Light, "light", "Light"),
        (ExportTheme::Dark, "dark", "Dark"),
    ];
}

/// What exports and copied images are drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportBackground {
    /// The background of their colors, or of the diagram.
    #[default]
    Theme,
    Transparent,
}

impl Named for ExportBackground {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (ExportBackground::Theme, "theme", "From Colors"),
        (ExportBackground::Transparent, "transparent", "Transparent"),
    ];
}

impl Named for Quality {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Quality::Draft, "draft", "Draft"),
        (Quality::Normal, "normal", "Normal"),
        (Quality::Fine, "fine", "Fine"),
    ];
}

/// A switch, `on` or `off` in the file.
impl Named for bool {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(true, "on", "On"), (false, "off", "Off")];
}

/// A chosen font family and text size; `None` keeps the default.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FontChoice {
    pub family: Option<String>,
    pub size: Option<f32>,
}

impl FontChoice {
    fn set_family(&mut self, value: &str) -> bool {
        self.family = Some(value.to_owned());
        true
    }

    fn set_size(&mut self, value: &str) -> bool {
        let size = value.parse().ok().filter(|s| FONT_SIZES.contains(s));
        self.size = size.or(self.size);
        size.is_some()
    }

    /// The family, unless it could not be read back from one line.
    fn family(&self) -> Option<String> {
        let family = self.family.as_ref()?;
        (!family.contains(['\n', '\r']) && family.trim() == family).then(|| family.clone())
    }

    fn size(&self) -> Option<String> {
        self.size.map(|s| s.to_string())
    }
}

/// What the user chose: the keys of the settings file.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub appearance: Appearance,
    /// What scrolling over the drawing does.
    pub scroll: Scroll,
    /// The source pane's font.
    pub editor_font: FontChoice,
    pub line_numbers: bool,
    /// Whether the source pane wraps long lines.
    pub wrap: bool,
    pub tab_size: usize,
    /// Whether completions show as you type.
    pub completion: bool,
    /// The drawing's and its exports' font.
    pub diagram_font: FontChoice,
    pub export_theme: ExportTheme,
    pub export_background: ExportBackground,
    /// The detail of exported PNGs.
    pub png_quality: Quality,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            appearance: Appearance::System,
            scroll: Scroll::Pan,
            editor_font: FontChoice::default(),
            line_numbers: true,
            wrap: true,
            tab_size: 2,
            completion: true,
            diagram_font: FontChoice::default(),
            export_theme: ExportTheme::Window,
            export_background: ExportBackground::Theme,
            png_quality: Quality::Fine,
        }
    }
}

/// A key of the settings file.
struct Key {
    name: &'static str,
    /// The values it takes, for messages and the file's first text.
    takes: &'static str,
    /// The value as written in the file; `None` for the default, which has no line.
    get: fn(&Config) -> Option<String>,
    /// Sets the value. False when the key does not take it.
    set: fn(&mut Config, &str) -> bool,
}

/// The name of `value`, unless it is the default.
fn chosen<T: Named>(value: T, default: T) -> Option<String> {
    (value != default).then(|| value.name().to_owned())
}

/// Sets `to` to the value named `name`, if there is one.
fn choose<T: Named>(to: &mut T, name: &str) -> bool {
    T::named(name).map(|v| *to = v).is_some()
}

static KEYS: [Key; 13] = [
    Key {
        name: "appearance",
        takes: "system, light, or dark",
        get: |c| chosen(c.appearance, Appearance::System),
        set: |c, v| choose(&mut c.appearance, v),
    },
    Key {
        name: "scroll",
        takes: "pan or zoom",
        get: |c| chosen(c.scroll, Scroll::Pan),
        set: |c, v| choose(&mut c.scroll, v),
    },
    Key {
        name: "editor_font",
        takes: "an installed font family",
        get: |c| c.editor_font.family(),
        set: |c, v| c.editor_font.set_family(v),
    },
    Key {
        name: "editor_font_size",
        takes: "a number from 6 to 72",
        get: |c| c.editor_font.size(),
        set: |c, v| c.editor_font.set_size(v),
    },
    Key {
        name: "line_numbers",
        takes: "on or off",
        get: |c| chosen(c.line_numbers, true),
        set: |c, v| choose(&mut c.line_numbers, v),
    },
    Key {
        name: "wrap",
        takes: "on or off",
        get: |c| chosen(c.wrap, true),
        set: |c, v| choose(&mut c.wrap, v),
    },
    Key {
        name: "tab_size",
        takes: "a whole number from 1 to 8",
        get: |c| (c.tab_size != 2).then(|| c.tab_size.to_string()),
        set: |c, v| {
            let size = v.parse().ok().filter(|s| TAB_SIZES.contains(s));
            c.tab_size = size.unwrap_or(c.tab_size);
            size.is_some()
        },
    },
    Key {
        name: "completion",
        takes: "on or off",
        get: |c| chosen(c.completion, true),
        set: |c, v| choose(&mut c.completion, v),
    },
    Key {
        name: "diagram_font",
        takes: "an installed font family",
        get: |c| c.diagram_font.family(),
        set: |c, v| c.diagram_font.set_family(v),
    },
    Key {
        name: "diagram_font_size",
        takes: "a number from 6 to 72",
        get: |c| c.diagram_font.size(),
        set: |c, v| c.diagram_font.set_size(v),
    },
    Key {
        name: "export_theme",
        takes: "window, light, or dark",
        get: |c| chosen(c.export_theme, ExportTheme::Window),
        set: |c, v| choose(&mut c.export_theme, v),
    },
    Key {
        name: "export_background",
        takes: "theme or transparent",
        get: |c| chosen(c.export_background, ExportBackground::Theme),
        set: |c, v| choose(&mut c.export_background, v),
    },
    Key {
        name: "png_quality",
        takes: "draft, normal, or fine",
        get: |c| chosen(c.png_quality, Quality::Fine),
        set: |c, v| choose(&mut c.png_quality, v),
    },
];

/// The key and value of a `key = value` line; `None` for a blank line, a comment, and a line
/// without `=`.
fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

impl Config {
    /// Reads the settings file's text, and says what is wrong with it. A line that cannot be
    /// used leaves the setting as it was.
    pub fn read(text: &str) -> (Config, Vec<String>) {
        let mut config = Config::default();
        let mut problems = Vec::new();
        for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let n = n + 1;
            let Some((name, value)) = entry(line) else {
                let line = line.trim();
                if !line.is_empty() && !line.starts_with('#') {
                    problems.push(format!("line {n}: expected 'key = value'"));
                }
                continue;
            };
            // Versions up to 0.13 kept the state in this file too.
            if STATE_KEYS.contains(&name) {
                continue;
            }
            match KEYS.iter().find(|k| k.name == name) {
                None => problems.push(format!("line {n}: unknown key '{name}'")),
                Some(key) if value.is_empty() || !(key.set)(&mut config, value) => {
                    problems.push(format!("line {n}: {name} takes {}", key.takes));
                }
                Some(_) => {}
            }
        }
        (config, problems)
    }

    /// The first text of a settings file: every key in a comment, with what it takes.
    pub fn template() -> String {
        let mut out = format!(
            "# sirene's settings, one 'key = value' a line. See\n# {}\n#\n",
            crate::SETTINGS_URL
        );
        for key in &KEYS {
            out.push_str(&format!("# {}: {}\n", key.name, key.takes));
        }
        out.push('\n');
        out
    }
}

/// `text` with `key` set to `value`. Its last line is changed where it is, and others of the same
/// key go; a new key goes at the end; `None` removes the key. Every other line stays as it was.
fn with_key(text: &str, key: &str, value: Option<&str>) -> String {
    let has =
        |line: &str| entry(line.trim_start_matches('\u{feff}')).is_some_and(|(k, _)| k == key);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let last = lines.iter().rposition(|l| has(l));
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(text.len() + 32);
    for (i, line) in lines.iter().enumerate() {
        match value {
            _ if !has(line) => out.push_str(line),
            Some(value) if Some(i) == last => {
                let end = &line[line.trim_end_matches(['\r', '\n']).len()..];
                out.push_str(&format!("{key} = {value}{end}"));
            }
            _ => {}
        }
    }
    if let (Some(value), None) = (value, last) {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(&format!("{key} = {value}{eol}"));
    }
    out
}

/// The keys of the state file.
const STATE_KEYS: [&str; 4] = ["window", "source", "source_width", "recent"];

/// What the app remembers by itself: the keys of the state file.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// The last window size, in pixels.
    pub window: Option<(f32, f32)>,
    pub show_source: bool,
    pub source_width: f32,
    /// Most recent first.
    pub recent: Vec<PathBuf>,
}

impl Default for State {
    fn default() -> State {
        State {
            window: None,
            show_source: true,
            source_width: SOURCE_WIDTH,
            recent: Vec::new(),
        }
    }
}

impl State {
    /// Reads `key = value` lines; unknown keys and bad values are skipped.
    pub fn read(text: &str) -> State {
        let mut s = State::default();
        for (key, value) in text.lines().filter_map(entry) {
            match key {
                "recent" if !value.is_empty() && s.recent.len() < RECENT => {
                    s.recent.push(PathBuf::from(value));
                }
                "window" => {
                    let size = value.split_once('x').and_then(|(w, h)| {
                        let (w, h) = (w.parse::<f32>().ok()?, h.parse::<f32>().ok()?);
                        let side = 100.0..=MAX_SIDE;
                        (side.contains(&w) && side.contains(&h)).then_some((w, h))
                    });
                    s.window = size.or(s.window);
                }
                "source" => match value {
                    "shown" => s.show_source = true,
                    "hidden" => s.show_source = false,
                    _ => {}
                },
                "source_width" => {
                    let width = value.parse().ok();
                    let width = width.filter(|w| (100.0..=MAX_SIDE).contains(w));
                    s.source_width = width.unwrap_or(s.source_width);
                }
                _ => {}
            }
        }
        s
    }

    /// The state as `read` reads it. Paths that cannot be written on one line are left out.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if let Some((w, h)) = self.window {
            out.push_str(&format!("window = {w:.0}x{h:.0}\n"));
        }
        if !self.show_source {
            out.push_str("source = hidden\n");
        }
        if self.source_width != SOURCE_WIDTH {
            out.push_str(&format!("source_width = {:.0}\n", self.source_width));
        }
        for p in &self.recent {
            if let Some(p) = p.to_str()
                && !p.contains(['\n', '\r'])
                && p.trim() == p
            {
                out.push_str(&format!("recent = {p}\n"));
            }
        }
        out
    }

    /// Puts `path` first in the recent files, once.
    pub fn add_recent(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(RECENT);
    }
}

/// Where the settings and the state are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub settings: PathBuf,
    pub state: PathBuf,
}

impl Files {
    /// Both files in `dir`.
    pub fn in_dir(dir: &Path) -> Files {
        Files {
            settings: dir.join("settings"),
            state: dir.join("state"),
        }
    }

    /// Both files in `SIRENE_CONFIG_DIR`, else `settings` in the platform's configuration
    /// directory for sirene and `state` in the one for state.
    pub fn find() -> Option<Files> {
        Files::from(|k| std::env::var_os(k))
    }

    /// `find`, reading environment variables with `var`.
    fn from(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<Files> {
        let env = |k| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        if let Some(dir) = env("SIRENE_CONFIG_DIR") {
            return Some(Files::in_dir(&dir));
        }
        if cfg!(target_os = "macos") {
            let dir = env("HOME")?.join("Library/Application Support/sirene");
            return Some(Files::in_dir(&dir));
        }
        if cfg!(windows) {
            return Some(Files::in_dir(&env("APPDATA")?.join("sirene")));
        }
        let base = |key, under: &str| env(key).or_else(|| Some(env("HOME")?.join(under)));
        Some(Files {
            settings: base("XDG_CONFIG_HOME", ".config")?.join("sirene/settings"),
            state: base("XDG_STATE_HOME", ".local/state")?.join("sirene/state"),
        })
    }
}

/// The text of `file`, or `None` when there is no such file.
fn read(file: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Replaces `file` with `text`, through a temporary file beside it.
fn write(file: &Path, text: &str) -> std::io::Result<()> {
    // A symlink is followed, so the link stays and its target changes; a dangling one is never
    // replaced.
    let target = match std::fs::canonicalize(file) {
        Ok(target) => target,
        Err(e) if std::fs::symlink_metadata(file).is_ok_and(|m| m.is_symlink()) => {
            return Err(e);
        }
        Err(_) => file.to_owned(),
    };
    // Create an exclusive temporary file beside the destination, then atomically replace it,
    // keeping the destination's permissions.
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    if let Ok(meta) = std::fs::metadata(&target) {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.write_all(text.as_bytes())?;
    temp.persist(&target).map_err(|e| e.error)?;
    log::debug!("wrote {}", file.display());
    Ok(())
}

/// The settings and the state, and the files they are kept in (none keeps them in memory only).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub config: Config,
    pub state: State,
    file: Option<PathBuf>,
    state_file: Option<PathBuf>,
    /// The settings file's text when it was last read or written.
    seen: String,
    /// The state file's text, likewise.
    state_seen: String,
    /// The settings file has the state too, as versions up to 0.13 wrote it.
    old_state: bool,
    /// What is wrong with the settings file.
    problems: Vec<String>,
}

impl Global for Settings {}

impl Settings {
    /// Reads `files`; one that is missing gives the defaults. A file that exists and cannot be
    /// read gives them too, and is never written, so that it is not replaced with defaults.
    pub fn load(files: Files) -> Settings {
        let mut s = Settings::default();
        match read(&files.settings) {
            Ok(text) => {
                s.take(text.unwrap_or_default());
                s.file = Some(files.settings);
                s.log_problems();
            }
            Err(e) => {
                let problem = format!("cannot read it, so changes are not saved: {e}");
                log::warn!("{}: {problem}", files.settings.display());
                s.problems = vec![problem];
            }
        }
        match read(&files.state) {
            Ok(Some(text)) => {
                s.state = State::read(&text);
                s.state_seen = text;
                s.state_file = Some(files.state);
            }
            Ok(None) => {
                s.state = State::read(&s.seen);
                s.state_file = Some(files.state);
            }
            Err(e) => log::warn!("cannot read {}: {e}", files.state.display()),
        }
        s
    }

    /// The settings file, unless it cannot be read or there is none.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// What is wrong with the settings file.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    fn log_problems(&self) {
        for (file, problem) in self
            .file
            .iter()
            .flat_map(|f| self.problems.iter().map(move |p| (f, p)))
        {
            log::warn!("{}: {problem}", file.display());
        }
    }

    /// Takes the settings file's text as read or written.
    fn take(&mut self, text: String) {
        (self.config, self.problems) = Config::read(&text);
        self.old_state = (text.lines().filter_map(entry)).any(|(key, _)| STATE_KEYS.contains(&key));
        self.seen = text;
    }

    /// Writes what changed since the files were read. In the settings file only the lines of
    /// changed keys are, over the file as it is now, so that comments and the changes another
    /// program made to it stay.
    pub fn save(&mut self) -> Result<()> {
        // The state first: the settings file's copy of it goes once it is written.
        self.save_state()?;
        self.save_config()
    }

    fn save_state(&mut self) -> Result<()> {
        let Some(file) = &self.state_file else {
            return Ok(());
        };
        let text = self.state.to_text();
        if text != self.state_seen {
            write(file, &text).map_err(|e| {
                Error::with_source(
                    format!("cannot write the window state to {}", file.display()),
                    e,
                )
            })?;
            self.state_seen = text;
        }
        Ok(())
    }

    fn save_config(&mut self) -> Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let (was, _) = Config::read(&self.seen);
        let changed: Vec<(&Key, Option<String>)> = (KEYS.iter())
            .map(|key| (key, (key.get)(&self.config)))
            .filter(|(key, now)| *now != (key.get)(&was))
            .collect();
        // The state is out of the settings file only once it has a file of its own.
        let moved = self.old_state && self.state_file.is_some();
        if changed.is_empty() && !moved {
            return Ok(());
        }
        let cannot =
            |e| Error::with_source(format!("cannot write settings to {}", file.display()), e);
        let disk = read(file).map_err(cannot)?.unwrap_or_default();
        let mut text = disk.clone();
        for (key, now) in changed {
            text = with_key(&text, key.name, now.as_deref());
        }
        for key in STATE_KEYS.iter().filter(|_| moved) {
            text = with_key(&text, key, None);
        }
        if text != disk {
            write(file, &text).map_err(cannot)?;
        }
        self.take(text);
        Ok(())
    }

    /// The settings file's text, when another program changed it. A file that is gone, as while
    /// it is being replaced, or cannot be read has not changed.
    fn changed_on_disk(&self) -> Option<String> {
        let text = read(self.file.as_ref()?).ok()??;
        (text != self.seen).then_some(text)
    }

    /// Puts `path` first in the recent files, over the state file's as they are now: another
    /// sirene may have opened files since.
    fn add_recent(&mut self, path: &Path) {
        if let Some(Ok(Some(text))) = self.state_file.as_deref().map(read)
            && text != self.state_seen
        {
            self.state.recent = State::read(&text).recent;
        }
        self.state.add_recent(path);
    }
}

/// The app's settings and state (the defaults before `run` loads them).
pub fn get(cx: &App) -> &Settings {
    static DEFAULT: std::sync::OnceLock<Settings> = std::sync::OnceLock::new();
    cx.try_global::<Settings>()
        .unwrap_or_else(|| DEFAULT.get_or_init(Settings::default))
}

/// What the user chose.
pub fn config(cx: &App) -> &Config {
    &get(cx).config
}

/// What the app remembers.
pub fn state(cx: &App) -> &State {
    &get(cx).state
}

/// The last persistence failure, retained for the app's status bar.
#[derive(Default)]
struct PersistenceError(Option<Error>);
impl Global for PersistenceError {}

#[derive(Default)]
struct ExitSaveFailed(bool);
impl Global for ExitSaveFailed {}

pub fn last_error(cx: &App) -> Option<&Error> {
    cx.try_global::<PersistenceError>()
        .and_then(|e| e.0.as_ref())
}

/// Saves and retains any failure so it remains observable even when logging is disabled.
pub fn save(cx: &mut App) {
    cx.set_global(ExitSaveFailed(false));
    let error = persist(cx);
    if let Some(error) = &error {
        log::warn!("{}", error.report());
    }
}

fn persist(cx: &mut App) -> Option<Error> {
    let mut error = None;
    change(cx, |s| error = s.save().err());
    cx.set_global(PersistenceError(error.clone()));
    cx.refresh_windows();
    error
}

/// Keep the window open on the first failure; a second exit accepts losing settings.
pub(crate) fn save_on_exit(cx: &mut App) -> bool {
    let error = persist(cx);
    report_exit_error(error.as_ref(), &mut std::io::stderr().lock());
    let Some(error) = error else {
        cx.set_global(ExitSaveFailed(false));
        return true;
    };
    let retry = cx
        .try_global::<ExitSaveFailed>()
        .is_some_and(|state| state.0);
    cx.set_global(ExitSaveFailed(true));
    if !retry {
        cx.set_global(PersistenceError(Some(error.context(
            "settings were not saved; close again to exit without saving settings",
        ))));
        cx.refresh_windows();
    }
    retry
}

fn report_exit_error(error: Option<&Error>, out: &mut impl Write) {
    if let Some(error) = error {
        let _ = writeln!(out, "error: {}", error.report());
    }
}

/// Changes the settings or the state. Observers are told only when something changed.
fn change(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    let mut next = get(cx).clone();
    f(&mut next);
    if next != *get(cx) || !cx.has_global::<Settings>() {
        cx.set_global(next);
    }
}

/// Changes the settings and saves them.
pub fn update(cx: &mut App, f: impl FnOnce(&mut Config)) {
    change(cx, |s| f(&mut s.config));
    save(cx);
}

/// Changes the state without saving it yet (it is saved on the next `save`, closing a window, or
/// quitting).
pub fn remember(cx: &mut App, f: impl FnOnce(&mut State)) {
    change(cx, |s| f(&mut s.state));
}

/// Puts `path` first in the recent files, and saves them.
pub fn add_recent(path: &Path, cx: &mut App) {
    change(cx, |s| s.add_recent(path));
    save(cx);
}

/// Reads the settings file again if another program changed it.
pub fn poll(cx: &mut App) {
    if let Some(text) = get(cx).changed_on_disk() {
        log::debug!("the settings file changed on disk");
        change(cx, |s| s.take(text));
        get(cx).log_problems();
    }
}

/// Polls the settings file for as long as the app runs.
pub fn watch(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            cx.update(poll);
        }
    })
    .detach();
}

/// The settings file, for another program to edit: written with [`Config::template`] when there
/// is none yet.
pub fn file_to_edit(cx: &mut App) -> Result<PathBuf> {
    let Some(file) = get(cx).file().map(Path::to_owned) else {
        return Err(Error::new("there is no settings file to open"));
    };
    let made = match read(&file) {
        Ok(None) => write(&file, &Config::template()),
        Ok(Some(_)) => Ok(()),
        Err(e) => Err(e),
    };
    made.map_err(|e| Error::with_source(format!("cannot open {}", file.display()), e))?;
    poll(cx);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A config with no setting at its default.
    fn all_changed() -> Config {
        Config {
            appearance: Appearance::Dark,
            scroll: Scroll::Zoom,
            editor_font: FontChoice {
                family: Some("Fira Code".to_owned()),
                size: Some(16.0),
            },
            line_numbers: false,
            wrap: false,
            tab_size: 4,
            completion: false,
            diagram_font: FontChoice {
                family: Some("Inter".to_owned()),
                size: Some(12.5),
            },
            export_theme: ExportTheme::Light,
            export_background: ExportBackground::Transparent,
            png_quality: Quality::Draft,
        }
    }

    fn read_file(file: &Path) -> String {
        std::fs::read_to_string(file).unwrap()
    }

    #[test]
    fn a_config_is_read_as_written() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::in_dir(dir.path());
        let mut s = Settings::load(files.clone());
        assert_eq!(s.config, Config::default());
        s.config = all_changed();
        s.save().unwrap();
        assert_eq!(
            read_file(&files.settings),
            "appearance = dark\nscroll = zoom\neditor_font = Fira Code\neditor_font_size = 16\n\
             line_numbers = off\nwrap = off\ntab_size = 4\ncompletion = off\n\
             diagram_font = Inter\ndiagram_font_size = 12.5\nexport_theme = light\n\
             export_background = transparent\npng_quality = draft\n"
        );
        let read = Settings::load(files.clone());
        assert_eq!(read.config, all_changed());
        assert_eq!(read.problems(), [""; 0]);
        // The defaults have no lines.
        s.config = Config::default();
        s.save().unwrap();
        assert_eq!(read_file(&files.settings), "");
        // Nothing is left beside the file, and a state at its defaults is not written.
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["settings"]);
    }

    /// A save changes the lines of changed keys and no others.
    #[test]
    fn saves_keep_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::in_dir(dir.path());
        let text =
            "# Mine\n\nappearance = light\n  wrap=off  \nfuture = 1\nappearance = dark\n# end";
        std::fs::write(&files.settings, text).unwrap();
        let mut s = Settings::load(files.clone());
        assert_eq!(s.config.appearance, Appearance::Dark);
        s.save().unwrap();
        assert_eq!(read_file(&files.settings), text);
        // The last line of a key is the one that counts; the others go.
        s.config.appearance = Appearance::Light;
        s.config.tab_size = 4;
        s.save().unwrap();
        assert_eq!(
            read_file(&files.settings),
            "# Mine\n\n  wrap=off  \nfuture = 1\nappearance = light\n# end\ntab_size = 4\n"
        );
        s.config.appearance = Appearance::System;
        s.save().unwrap();
        assert_eq!(
            read_file(&files.settings),
            "# Mine\n\n  wrap=off  \nfuture = 1\n# end\ntab_size = 4\n"
        );
        // Another program's edit since the last read stays, and is taken.
        std::fs::write(&files.settings, "scroll = zoom\r\ntab_size = 4\r\n").unwrap();
        s.config.completion = false;
        s.save().unwrap();
        assert_eq!(
            read_file(&files.settings),
            "scroll = zoom\r\ntab_size = 4\r\ncompletion = off\r\n"
        );
        assert_eq!(s.config.scroll, Scroll::Zoom);
        assert!(s.config.wrap);
    }

    #[test]
    fn says_what_it_cannot_use() {
        let (config, problems) = Config::read(
            "\u{feff}appearance = purple\n# a comment\n\nnonsense\nfuture = 1\neditor_font =\n\
             editor_font_size = 0\ndiagram_font_size = NaN\ntab_size = 2.5\nwrap = yes\n\
             recent = /a.mmd\n",
        );
        assert_eq!(config, Config::default());
        assert_eq!(
            problems,
            [
                "line 1: appearance takes system, light, or dark",
                "line 4: expected 'key = value'",
                "line 5: unknown key 'future'",
                "line 6: editor_font takes an installed font family",
                "line 7: editor_font_size takes a number from 6 to 72",
                "line 8: diagram_font_size takes a number from 6 to 72",
                "line 9: tab_size takes a whole number from 1 to 8",
                "line 10: wrap takes on or off",
            ]
        );
        // A bad value leaves the one before it.
        let (config, problems) = Config::read("tab_size = 4\ntab_size = 99\n");
        assert_eq!((config.tab_size, problems.len()), (4, 1));
    }

    /// Each key's named values are the ones its message lists.
    #[test]
    fn keys_take_what_they_say() {
        for key in &KEYS {
            let words = key.takes.replace(" or ", " ").replace(',', "");
            let named: Vec<&str> = words.split(' ').filter(|w| !w.is_empty()).collect();
            if key.takes.starts_with("a ") || key.takes.starts_with("an ") {
                continue;
            }
            for value in &named {
                assert!((key.set)(&mut Config::default(), value), "{}", key.name);
            }
            assert!(!(key.set)(&mut Config::default(), "or"), "{}", key.name);
        }
        let mut names: Vec<_> = KEYS.iter().map(|k| k.name).chain(STATE_KEYS).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), KEYS.len() + STATE_KEYS.len());
    }

    #[test]
    fn the_template_names_every_key_and_sets_none() {
        let text = Config::template();
        assert_eq!(Config::read(&text), (Config::default(), Vec::new()));
        for key in &KEYS {
            assert!(text.contains(&format!("\n# {}: {}\n", key.name, key.takes)));
        }
    }

    /// docs/src/settings.md has a row for every key, and an example that is read without a
    /// problem.
    #[test]
    fn the_docs_list_every_key() {
        let page = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/src/settings.md");
        let page = std::fs::read_to_string(page).unwrap();
        for key in &KEYS {
            assert!(
                page.contains(&format!("\n| `{}` |", key.name)),
                "{}",
                key.name
            );
        }
        let example = page.split("```").nth(1).unwrap();
        let (config, problems) = Config::read(example.strip_prefix("text").unwrap());
        assert_eq!(problems, [""; 0]);
        assert_ne!(config, Config::default());
    }

    #[test]
    fn state_is_read_as_written() {
        let s = State {
            window: Some((900.0, 600.0)),
            show_source: false,
            source_width: 300.0,
            recent: vec![PathBuf::from("/a b/c.mmd"), PathBuf::from("/d.mmd")],
        };
        assert_eq!(State::read(&s.to_text()), s);
        assert_eq!(State::default().to_text(), "");
        let s = State::read(
            "window = 10x10\nwindow = axb\nwindow = 1e30x900\nsource = maybe\nsource_width = NaN\n\
             source_width = inf\nsource_width = 1e9\nrecent =\nnonsense\nfuture = 1\n",
        );
        assert_eq!(s, State::default());
        let many: String = (0..20).map(|i| format!("recent = /f{i}.mmd\n")).collect();
        assert_eq!(State::read(&many).recent.len(), RECENT);
        let odd = State {
            recent: vec![PathBuf::from("/a\nb"), PathBuf::from(" /pad")],
            ..State::default()
        };
        assert_eq!(odd.to_text(), "");
    }

    /// The state that versions up to 0.13 kept in the settings file moves to its own.
    #[test]
    fn old_state_moves_out_of_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::in_dir(dir.path());
        std::fs::write(
            &files.settings,
            "appearance = dark\nwindow = 900x600\nsource = hidden\nrecent = /a.mmd\nrecent = /b.mmd\n",
        )
        .unwrap();
        let mut s = Settings::load(files.clone());
        assert_eq!(s.problems(), [""; 0]);
        assert_eq!(s.state.window, Some((900.0, 600.0)));
        assert_eq!(s.state.recent.len(), 2);
        s.save().unwrap();
        assert_eq!(read_file(&files.settings), "appearance = dark\n");
        assert_eq!(
            read_file(&files.state),
            "window = 900x600\nsource = hidden\nrecent = /a.mmd\nrecent = /b.mmd\n"
        );
        assert_eq!(Settings::load(files.clone()).state, s.state);
        // With a state file, the settings file's is not read.
        std::fs::write(&files.settings, "window = 700x700\n").unwrap();
        assert_eq!(Settings::load(files).state, s.state);
    }

    #[test]
    fn finds_the_files() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| *name == k)
                    .map(|(_, v)| std::ffi::OsString::from(v))
            }
        };
        let files = |settings: &str, state: &str| {
            Some(Files {
                settings: PathBuf::from(settings),
                state: PathBuf::from(state),
            })
        };
        assert_eq!(
            Files::from(env(&[("SIRENE_CONFIG_DIR", "/c"), ("HOME", "/h")])),
            files("/c/settings", "/c/state")
        );
        let home = Files::from(env(&[("SIRENE_CONFIG_DIR", ""), ("HOME", "/h")]));
        let want = if cfg!(target_os = "macos") {
            files(
                "/h/Library/Application Support/sirene/settings",
                "/h/Library/Application Support/sirene/state",
            )
        } else if cfg!(windows) {
            None
        } else {
            files("/h/.config/sirene/settings", "/h/.local/state/sirene/state")
        };
        assert_eq!(home, want);
        if cfg!(all(unix, not(target_os = "macos"))) {
            let xdg = [("XDG_CONFIG_HOME", "/x"), ("XDG_STATE_HOME", "/s")];
            assert_eq!(
                Files::from(move |k| {
                    let found = xdg.iter().find(|(name, _)| *name == k);
                    found.map(|(_, v)| std::ffi::OsString::from(v))
                }),
                files("/x/sirene/settings", "/s/sirene/state")
            );
        }
        if !cfg!(windows) {
            assert_eq!(Files::from(env(&[])), None);
        }
    }

    #[test]
    fn fits_the_screen() {
        assert_eq!(fit_window((900.0, 600.0), None), (900.0, 600.0));
        assert_eq!(
            fit_window((900.0, 600.0), Some((1920.0, 1080.0))),
            (900.0, 600.0)
        );
        assert_eq!(
            fit_window((3000.0, 600.0), Some((1440.0, 875.0))),
            (1440.0, 600.0)
        );
        assert_eq!(source_width_in(300.0, 900.0), 300.0);
        assert_eq!(source_width_in(800.0, 900.0), 660.0);
        assert_eq!(source_width_in(800.0, 300.0), SOURCE_MIN);
        assert!(Appearance::System.is_dark(true) && !Appearance::Light.is_dark(true));
        assert!(Appearance::Dark.is_dark(false));
    }

    #[test]
    fn recent_files() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.mmd");
        std::fs::write(&a, "").unwrap();
        let mut s = State::default();
        for i in 0..12 {
            s.add_recent(&dir.path().join(format!("{i}.mmd")));
        }
        s.add_recent(&a);
        s.add_recent(&dir.path().join(".").join("a.mmd"));
        assert_eq!(s.recent.len(), RECENT);
        assert_eq!(s.recent[0], std::fs::canonicalize(&a).unwrap());
        assert_eq!(s.recent[1], dir.path().join("11.mmd"));
    }

    /// Two sirenes running at once keep each other's recent files.
    #[test]
    fn recent_files_of_two_processes() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::in_dir(dir.path());
        let mut one = Settings::load(files.clone());
        let mut two = Settings::load(files.clone());
        one.add_recent(Path::new("/one.mmd"));
        one.save().unwrap();
        two.add_recent(Path::new("/two.mmd"));
        two.save().unwrap();
        one.add_recent(Path::new("/three.mmd"));
        one.save().unwrap();
        let want = ["/three.mmd", "/two.mmd", "/one.mmd"].map(PathBuf::from);
        assert_eq!(Settings::load(files).state.recent, want);
    }

    #[test]
    fn an_unreadable_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::in_dir(dir.path());
        for file in [&files.settings, &files.state] {
            std::fs::write(file, b"appearance = light\n\xff\n").unwrap();
        }
        let mut s = Settings::load(files.clone());
        assert_eq!(s.file(), None);
        let [problem] = s.problems() else {
            panic!("{:?}", s.problems());
        };
        assert!(problem.starts_with("cannot read it"), "{problem}");
        s.config.appearance = Appearance::Dark;
        s.state.show_source = false;
        s.save().unwrap();
        for file in [&files.settings, &files.state] {
            assert_eq!(std::fs::read(file).unwrap(), b"appearance = light\n\xff\n");
        }
    }

    /// The state stays in the settings file while its own file cannot be used.
    #[test]
    fn old_state_stays_while_there_is_no_place_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::in_dir(dir.path());
        std::fs::write(&files.settings, "window = 900x600\n").unwrap();
        std::fs::create_dir(&files.state).unwrap();
        let mut s = Settings::load(files.clone());
        s.config.wrap = false;
        s.save().unwrap();
        assert_eq!(read_file(&files.settings), "window = 900x600\nwrap = off\n");
    }

    /// A symlinked settings file stays a link: the save writes its target, keeping its mode, and
    /// a dangling link is not replaced.
    #[cfg(unix)]
    #[test]
    fn save_writes_through_a_symlink() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let dotfiles = dir.path().join("dotfiles");
        std::fs::create_dir(&dotfiles).unwrap();
        let target = dotfiles.join("sirene-settings");
        std::fs::write(&target, "appearance = dark\n").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
        let conf = dir.path().join("conf");
        std::fs::create_dir(&conf).unwrap();
        let files = Files::in_dir(&conf);
        symlink(&target, &files.settings).unwrap();
        let mut s = Settings::load(files.clone());
        assert_eq!(s.config.appearance, Appearance::Dark);
        s.config.appearance = Appearance::Light;
        s.save().unwrap();
        let link = std::fs::symlink_metadata(&files.settings).unwrap();
        assert!(link.is_symlink());
        assert_eq!(read_file(&target), "appearance = light\n");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
        assert_eq!(std::fs::read_dir(&conf).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(&dotfiles).unwrap().count(), 1);

        std::fs::remove_file(&target).unwrap();
        s.config.appearance = Appearance::Dark;
        assert!(s.save().is_err());
        let link = std::fs::symlink_metadata(&files.settings).unwrap();
        assert!(link.is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn write_does_not_follow_old_temporary_symlink() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        let old_temp = dir.path().join("settings.tmp");
        std::fs::write(&victim, "keep this").unwrap();
        symlink(&victim, &old_temp).unwrap();
        write(&dir.path().join("settings"), "wrap = off\n").unwrap();
        assert_eq!(read_file(&victim), "keep this");
        let link = std::fs::symlink_metadata(old_temp).unwrap();
        assert!(link.file_type().is_symlink());
    }

    #[test]
    fn concurrent_writes_use_independent_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("state");
        let text = |i: usize| format!("source_width = {}\n", 200 + i);
        let workers: Vec<_> = (0..8)
            .map(|i| {
                let file = file.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        write(&file, &text(i)).unwrap();
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        let saved = read_file(&file);
        assert!((0..8).any(|i| text(i) == saved), "unexpected: {saved:?}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_replace_cleans_up_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("settings");
        std::fs::create_dir(&destination).unwrap();
        assert!(write(&destination, "wrap = off\n").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// The first text written has the keys that changed while there was no file.
    #[test]
    fn an_error_is_reported_and_the_change_saved_later() {
        use std::error::Error as _;
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("conf");
        let files = Files::in_dir(&conf);
        let mut settings = Settings::load(files.clone());
        std::fs::write(&conf, b"keep").unwrap();
        settings.config.appearance = Appearance::Dark;
        let error = settings.save().unwrap_err();
        let mut output = Vec::new();
        super::report_exit_error(Some(&error), &mut output);
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("cannot write settings"));
        assert!(output.contains(&conf.display().to_string()));
        assert!(output.contains(&error.source().unwrap().to_string()));
        assert_eq!(std::fs::read(&conf).unwrap(), b"keep");

        std::fs::remove_file(&conf).unwrap();
        settings.save().unwrap();
        assert_eq!(read_file(&files.settings), "appearance = dark\n");
    }
}
