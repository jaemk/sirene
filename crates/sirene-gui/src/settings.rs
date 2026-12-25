//! Settings kept between launches: the appearance, fonts, recent files, the window size, and the
//! source pane (GUISHE-10, GUISHE-11, GUISHE-14).

use std::io::Write;
use std::path::{Path, PathBuf};

use gpui::{App, Global};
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

/// Which theme windows draw with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    /// Follow the system's light or dark appearance.
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    fn name(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    fn parse(s: &str) -> Option<Appearance> {
        match s {
            "system" => Some(Appearance::System),
            "light" => Some(Appearance::Light),
            "dark" => Some(Appearance::Dark),
            _ => None,
        }
    }

    /// Whether to draw dark, given whether the system is dark.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }
}

/// The text sizes a font setting may have, in pixels.
pub const FONT_SIZES: std::ops::RangeInclusive<f32> = 6.0..=72.0;

/// A chosen font family and text size; `None` keeps the default.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FontChoice {
    pub family: Option<String>,
    pub size: Option<f32>,
}

impl FontChoice {
    /// Reads a `NAME_font` value (`key` is empty) or a `NAME_font_size` one.
    fn read(&mut self, key: &str, value: &str) {
        match key {
            "" if !value.is_empty() => self.family = Some(value.to_owned()),
            "_size" => {
                if let Ok(size) = value.parse::<f32>()
                    && FONT_SIZES.contains(&size)
                {
                    self.size = Some(size);
                }
            }
            _ => {}
        }
    }

    fn write(&self, name: &str, out: &mut String) {
        if let Some(family) = &self.family
            && !family.contains(['\n', '\r'])
            && family.trim() == family
        {
            out.push_str(&format!("{name}_font = {family}\n"));
        }
        if let Some(size) = self.size {
            out.push_str(&format!("{name}_font_size = {size}\n"));
        }
    }
}

/// The settings, and the file they are kept in (none keeps them in memory only).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub appearance: Appearance,
    /// The source pane's font.
    pub editor_font: FontChoice,
    /// The drawing's and its exports' font.
    pub diagram_font: FontChoice,
    /// Most recent first.
    pub recent: Vec<PathBuf>,
    /// The last window size, in pixels.
    pub window: Option<(f32, f32)>,
    pub show_source: bool,
    pub source_width: f32,
    pub file: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            appearance: Appearance::System,
            editor_font: FontChoice::default(),
            diagram_font: FontChoice::default(),
            recent: Vec::new(),
            window: None,
            show_source: true,
            source_width: SOURCE_WIDTH,
            file: None,
        }
    }
}

impl Global for Settings {}

/// The settings file: `SIRENE_CONFIG_DIR/settings`, else `settings` in the platform's
/// configuration directory for sirene.
pub fn default_file() -> Option<PathBuf> {
    file_from(|k| std::env::var_os(k))
}

/// `default_file`, reading environment variables with `var`.
pub fn file_from(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let env = |k| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if let Some(dir) = env("SIRENE_CONFIG_DIR") {
        dir
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support/sirene")
    } else if cfg!(windows) {
        env("APPDATA")?.join("sirene")
    } else {
        env("XDG_CONFIG_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".config")))?
            .join("sirene")
    };
    Some(dir.join("settings"))
}

impl Settings {
    /// Parses `key = value` lines; unknown keys and bad values are skipped.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "appearance" => {
                    if let Some(a) = Appearance::parse(value) {
                        s.appearance = a;
                    }
                }
                "editor_font" | "editor_font_size" => {
                    s.editor_font.read(&key["editor_font".len()..], value);
                }
                "diagram_font" | "diagram_font_size" => {
                    s.diagram_font.read(&key["diagram_font".len()..], value);
                }
                "recent" if !value.is_empty() && s.recent.len() < RECENT => {
                    s.recent.push(PathBuf::from(value));
                }
                "window" => {
                    let size = value.split_once('x').and_then(|(w, h)| {
                        let (w, h) = (w.parse::<f32>().ok()?, h.parse::<f32>().ok()?);
                        let side = 100.0..=MAX_SIDE;
                        (side.contains(&w) && side.contains(&h)).then_some((w, h))
                    });
                    if size.is_some() {
                        s.window = size;
                    }
                }
                "source" => match value {
                    "shown" => s.show_source = true,
                    "hidden" => s.show_source = false,
                    _ => {}
                },
                "source_width" => {
                    if let Ok(w) = value.parse::<f32>()
                        && (100.0..=MAX_SIDE).contains(&w)
                    {
                        s.source_width = w;
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// The settings as `parse` reads them. Paths that cannot be written on one line are left
    /// out.
    pub fn to_text(&self) -> String {
        let mut out = format!("appearance = {}\n", self.appearance.name());
        self.editor_font.write("editor", &mut out);
        self.diagram_font.write("diagram", &mut out);
        if let Some((w, h)) = self.window {
            out.push_str(&format!("window = {w:.0}x{h:.0}\n"));
        }
        let source = if self.show_source { "shown" } else { "hidden" };
        out.push_str(&format!("source = {source}\n"));
        out.push_str(&format!("source_width = {:.0}\n", self.source_width));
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

    /// Reads `file`, or the defaults when it is missing or unreadable. Later saves go to it,
    /// unless it exists but could not be read, so that it is never overwritten with defaults.
    pub fn load(file: PathBuf) -> Settings {
        match std::fs::read_to_string(&file) {
            Ok(text) => {
                log::debug!("read settings from {}", file.display());
                Settings {
                    file: Some(file),
                    ..Settings::parse(&text)
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                log::debug!("no settings at {}", file.display());
                Settings {
                    file: Some(file),
                    ..Settings::default()
                }
            }
            Err(e) => {
                log::warn!("cannot read settings from {}: {e}", file.display());
                Settings::default()
            }
        }
    }

    /// Writes the settings to their file, if they have one.
    pub fn save(&self) -> Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let written = (|| -> std::io::Result<()> {
            // A symlink is followed, so the link stays and its target changes; a dangling one is
            // never replaced.
            let target = match std::fs::canonicalize(file) {
                Ok(target) => target,
                Err(e) if std::fs::symlink_metadata(file).is_ok_and(|m| m.is_symlink()) => {
                    return Err(e);
                }
                Err(_) => file.clone(),
            };
            // Create an exclusive temporary file beside the destination, then atomically
            // replace it, keeping the destination's permissions.
            let parent = target
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            std::fs::create_dir_all(parent)?;
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            if let Ok(meta) = std::fs::metadata(&target) {
                temp.as_file().set_permissions(meta.permissions())?;
            }
            temp.write_all(self.to_text().as_bytes())?;
            temp.persist(&target).map_err(|e| e.error)?;
            Ok(())
        })();
        written.map_err(|e| {
            Error::with_source(format!("cannot write settings to {}", file.display()), e)
        })?;
        log::debug!("wrote settings to {}", file.display());
        Ok(())
    }

    /// Puts `path` first in the recent files, once.
    pub fn add_recent(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(RECENT);
    }
}

/// The app's settings (the defaults before `init` sets them).
pub fn get(cx: &App) -> &Settings {
    static DEFAULT: std::sync::OnceLock<Settings> = std::sync::OnceLock::new();
    cx.try_global::<Settings>()
        .unwrap_or_else(|| DEFAULT.get_or_init(Settings::default))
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
    let error = get(cx).save().err();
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

/// Changes the settings and saves them.
pub fn update(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    remember(cx, f);
    save(cx);
}

/// Changes the settings without saving them yet (they are saved on the next `update`, closing
/// a window, or quitting). Observers are told only when something changed.
pub fn remember(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    if !cx.has_global::<Settings>() {
        cx.set_global(Settings::default());
    }
    let mut next = cx.global::<Settings>().clone();
    f(&mut next);
    if next != *cx.global::<Settings>() {
        cx.set_global(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let s = Settings {
            appearance: Appearance::Dark,
            editor_font: FontChoice {
                family: Some("Fira Code".to_owned()),
                size: Some(16.0),
            },
            diagram_font: FontChoice {
                family: None,
                size: Some(12.5),
            },
            recent: vec![PathBuf::from("/a b/c.mmd"), PathBuf::from("/d.mmd")],
            window: Some((900.0, 600.0)),
            show_source: false,
            source_width: 300.0,
            file: None,
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        assert_eq!(
            Settings::parse(&Settings::default().to_text()),
            Settings::default()
        );
    }

    #[test]
    fn skips_what_it_cannot_read() {
        let s = Settings::parse(
            "appearance = purple\nwindow = 10x10\nwindow = axb\nwindow = 1e30x900\n\
             source = maybe\nsource_width = NaN\nsource_width = inf\nsource_width = 1e9\nrecent =\nnonsense\nfuture = 1\n\
             editor_font =\neditor_font_size = 0\ndiagram_font_size = NaN\n",
        );
        assert_eq!(s, Settings::default());
        let many: String = (0..20).map(|i| format!("recent = /f{i}.mmd\n")).collect();
        assert_eq!(Settings::parse(&many).recent.len(), RECENT);
        let odd = Settings {
            recent: vec![PathBuf::from("/a\nb"), PathBuf::from(" /pad")],
            ..Settings::default()
        };
        assert!(Settings::parse(&odd.to_text()).recent.is_empty());
    }

    #[test]
    fn settings_file() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| *name == k)
                    .map(|(_, v)| std::ffi::OsString::from(v))
            }
        };
        assert_eq!(
            file_from(env(&[("SIRENE_CONFIG_DIR", "/c"), ("HOME", "/h")])),
            Some(PathBuf::from("/c/settings"))
        );
        let home = file_from(env(&[("SIRENE_CONFIG_DIR", ""), ("HOME", "/h")]));
        let want = if cfg!(target_os = "macos") {
            Some(PathBuf::from(
                "/h/Library/Application Support/sirene/settings",
            ))
        } else if cfg!(windows) {
            None
        } else {
            Some(PathBuf::from("/h/.config/sirene/settings"))
        };
        assert_eq!(home, want);
        if cfg!(all(unix, not(target_os = "macos"))) {
            assert_eq!(
                file_from(env(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")])),
                Some(PathBuf::from("/x/sirene/settings"))
            );
        }
        if !cfg!(windows) {
            assert_eq!(file_from(env(&[])), None);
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
    }

    #[test]
    fn recent_files() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.mmd");
        std::fs::write(&a, "").unwrap();
        let mut s = Settings::default();
        for i in 0..12 {
            s.add_recent(&dir.path().join(format!("{i}.mmd")));
        }
        s.add_recent(&a);
        s.add_recent(&dir.path().join(".").join("a.mmd"));
        assert_eq!(s.recent.len(), RECENT);
        assert_eq!(s.recent[0], std::fs::canonicalize(&a).unwrap());
        assert_eq!(s.recent[1], dir.path().join("11.mmd"));
    }

    #[test]
    fn loads_and_saves() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("conf").join("settings");
        let mut s = Settings::load(file.clone());
        assert_eq!(s.file.as_deref(), Some(file.as_path()));
        s.appearance = Appearance::Light;
        s.save().unwrap();
        assert_eq!(Settings::load(file.clone()).appearance, Appearance::Light);
        // An unwritable file returns an error with its I/O cause.
        let blocked = Settings {
            file: Some(file.join("under-a-file")),
            ..Settings::default()
        };
        assert!(blocked.save().is_err());
        Settings::default().save().unwrap();
        // Nothing is left beside the file.
        let names: Vec<_> = std::fs::read_dir(file.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["settings"]);
        assert!(Appearance::System.is_dark(true) && !Appearance::Light.is_dark(true));
        assert!(Appearance::Dark.is_dark(false));
    }

    #[test]
    fn unreadable_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings");
        std::fs::write(&file, b"appearance = light\n\xff\n").unwrap();
        let mut s = Settings::load(file.clone());
        assert_eq!(s.file, None);
        s.appearance = Appearance::Dark;
        s.save().unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"appearance = light\n\xff\n");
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
        let link = conf.join("settings");
        symlink(&target, &link).unwrap();
        let mut s = Settings::load(link.clone());
        assert_eq!(s.appearance, Appearance::Dark);
        s.appearance = Appearance::Light;
        s.save().unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(Settings::load(target.clone()).appearance, Appearance::Light);
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
        assert_eq!(std::fs::read_dir(&conf).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(&dotfiles).unwrap().count(), 1);

        let dangling = conf.join("dangling");
        symlink(dir.path().join("missing"), &dangling).unwrap();
        let s = Settings {
            file: Some(dangling.clone()),
            ..Settings::default()
        };
        assert!(s.save().is_err());
        assert!(std::fs::symlink_metadata(&dangling).unwrap().is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn save_does_not_follow_old_temporary_symlink() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        let old_temp = dir.path().join("settings.tmp");
        std::fs::write(&victim, "keep this").unwrap();
        symlink(&victim, &old_temp).unwrap();
        let settings = Settings {
            file: Some(dir.path().join("settings")),
            ..Settings::default()
        };
        settings.save().unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep this");
        assert!(
            std::fs::symlink_metadata(old_temp)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn concurrent_saves_use_independent_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings");
        let workers: Vec<_> = (0..8)
            .map(|i| {
                let file = file.clone();
                std::thread::spawn(move || {
                    let settings = Settings {
                        file: Some(file),
                        source_width: 200.0 + i as f32,
                        ..Settings::default()
                    };
                    for _ in 0..20 {
                        settings.save().unwrap();
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        let saved = std::fs::read_to_string(file).unwrap();
        let candidates: Vec<_> = (0..8)
            .map(|i| {
                Settings {
                    source_width: 200.0 + i as f32,
                    ..Settings::default()
                }
                .to_text()
            })
            .collect();
        assert!(
            candidates.contains(&saved),
            "unexpected settings: {saved:?}"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_replace_cleans_up_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("settings");
        std::fs::create_dir(&destination).unwrap();
        let settings = Settings {
            file: Some(destination),
            ..Settings::default()
        };
        assert!(settings.save().is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn exit_reports_the_full_settings_error_without_logging() {
        use std::error::Error as _;
        let dir = tempfile::tempdir().unwrap();
        let obstruction = dir.path().join("not-a-directory");
        std::fs::write(&obstruction, b"keep").unwrap();
        let settings = Settings {
            file: Some(obstruction.join("settings")),
            ..Settings::default()
        };
        let error = settings.save().unwrap_err();
        let mut output = Vec::new();
        super::report_exit_error(Some(&error), &mut output);
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("cannot write settings"));
        assert!(output.contains(&obstruction.display().to_string()));
        assert!(output.contains(&error.source().unwrap().to_string()));
    }
}
