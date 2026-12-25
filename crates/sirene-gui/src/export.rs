//! Exporting the drawing as PNG, SVG, or PDF, and copying it as an image (GUISHE-9).

use std::path::{Path, PathBuf};

use sirene_core::{Error, Result};

use gpui::{App, ClipboardItem, Context, Image, ImageFormat, Task, Window};
use sirene_core::scene::font::Font;
use sirene_core::scene::png::{self, FontMetrics, Quality};
use sirene_core::scene::{Approx, Color, Theme, pdf, svg};

use crate::document::Document;
use crate::settings::{self, ExportBackground, ExportTheme};
use crate::viewer::Viewer;
use crate::{CopyImage, ExportPdf, ExportPng, ExportSvg};

/// A file format the drawing can be exported as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Svg,
    Pdf,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Svg => "svg",
            Format::Pdf => "pdf",
        }
    }

    /// `doc`'s diagram in this format, as `sirene png`, `sirene svg`, and `sirene pdf` write it,
    /// at `quality` for PNG.
    #[cfg(test)]
    pub fn render(self, doc: &Document, theme: &Theme, quality: Quality) -> Result<Vec<u8>> {
        let (bytes, _) = self.render_with_font(doc, theme, quality, None)?;
        Ok(bytes)
    }

    /// [`render`](Self::render), with text in the font family `font` when one is given, and
    /// the characters no font has, which a PNG and a PDF show as empty boxes.
    pub fn render_with_font(
        self,
        doc: &Document,
        theme: &Theme,
        quality: Quality,
        font: Option<&str>,
    ) -> Result<(Vec<u8>, Vec<char>)> {
        let font = font.map(Font::load).transpose()?;
        let font = font.as_ref();
        let scene = match (font, self) {
            (Some(font), _) => doc.scene(font, theme)?,
            (None, Format::Svg) => doc.scene(&Approx, theme)?,
            (None, Format::Png | Format::Pdf) => doc.scene(&FontMetrics, theme)?,
        };
        let bytes = match self {
            Format::Svg => {
                let svg = match font {
                    Some(font) => svg::write_with_font(&scene, font.family()),
                    None => svg::write(&scene),
                };
                return Ok((svg.into_bytes(), Vec::new()));
            }
            Format::Png => {
                let options =
                    png::Options::new(quality).with_scale(png::fit(&scene, quality.scale()));
                match font {
                    Some(font) => png::write_with_font(&scene, options, font)?,
                    None => png::write(&scene, options)?,
                }
            }
            Format::Pdf => match font {
                Some(font) => pdf::write_with_font(&scene, font)?,
                None => pdf::write(&scene)?,
            },
        };
        Ok((bytes, png::missing_glyphs(&scene, font)))
    }
}

/// `done`, and which characters the picture shows as empty boxes.
fn outcome(done: String, missing: &[char]) -> String {
    /// How many characters are named before `...`.
    const NAMED: usize = 8;
    if missing.is_empty() {
        return done;
    }
    let mut chars: Vec<String> = (missing.iter().take(NAMED))
        .map(|&c| format!("U+{:04X}", u32::from(c)))
        .collect();
    if missing.len() > NAMED {
        chars.push("...".to_owned());
    }
    let chars = chars.join(", ");
    log::warn!("no installed font has {chars}");
    format!("{done}; no installed font has {chars}")
}

/// Writes `doc`'s diagram to `path` in `format`, at `quality` for PNG. A path that is the
/// document's own file is refused, so an export never replaces the diagram's source.
/// Gives the characters no font has.
fn export_file(
    doc: &Document,
    format: Format,
    theme: &Theme,
    quality: Quality,
    font: Option<&str>,
    path: &Path,
) -> Result<Vec<char>> {
    if doc
        .path
        .as_deref()
        .is_some_and(|own| crate::document::same_path(own, path))
    {
        return Err(Error::new(format!(
            "cannot export to {}: it is the diagram's own file",
            path.display()
        )));
    }
    let (bytes, missing) = format.render_with_font(doc, theme, quality, font)?;
    crate::document::write_atomic(path, &bytes)
        .map_err(|e| Error::with_source(format!("cannot write {}", path.display()), e))?;
    Ok(missing)
}

impl Viewer {
    /// The file name an export suggests: the document's, with the format's extension; for a
    /// Markdown file's block, `STEM-N` as `sirene svg FILE.md` names it.
    pub fn export_name(&self, format: Format) -> String {
        let mut stem = self
            .doc
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(
                || "diagram".to_owned(),
                |s| s.to_string_lossy().into_owned(),
            );
        if let Some((n, _, _)) = self.doc.block_info() {
            stem = format!("{stem}-{n}");
        }
        format!("{stem}.{}", format.extension())
    }

    /// The theme of exports and copied images: the window's, or the one chosen for them, on its
    /// background or none.
    fn export_theme(&self, cx: &App) -> Theme {
        let config = settings::config(cx);
        let dark = match config.export_theme {
            ExportTheme::Window => self.dark,
            ExportTheme::Light => false,
            ExportTheme::Dark => true,
        };
        let theme = self.theme_in(dark);
        match config.export_background {
            ExportBackground::Theme => theme,
            ExportBackground::Transparent => theme.with_page(Color::rgb(0).with_alpha(0)),
        }
    }

    /// Writes the drawing to `path`, reporting the outcome in the status bar.
    pub fn export_to(&mut self, format: Format, path: &Path, cx: &mut Context<Self>) -> bool {
        let written = export_file(
            &self.doc,
            format,
            &self.export_theme(cx),
            settings::config(cx).png_quality,
            self.diagram_font().family.as_deref(),
            path,
        );
        let ok = written.is_ok();
        self.notice = Some(match written {
            Ok(missing) => {
                log::debug!("exported {}", path.display());
                outcome(format!("exported {}", path.display()), &missing)
            }
            Err(e) => {
                log::error!("export failed: {}", e.report());
                e.report()
            }
        });
        cx.notify();
        ok
    }

    /// Asks for a path, beside the document by default, and exports there. Resolves to the path
    /// written, if any.
    pub fn export(
        &mut self,
        format: Format,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<PathBuf>> {
        let dir = crate::dialog_dir(self.doc.path.as_deref());
        let chosen = cx.prompt_for_new_path(&dir, Some(&self.export_name(format)));
        cx.spawn_in(window, async move |this, cx| {
            let path = match crate::dialog_result(chosen.await, "export dialog failed") {
                Ok(Some(path)) => path,
                Ok(None) => {
                    log::debug!("export cancelled");
                    return None;
                }
                Err(error) => {
                    let _ = this.update(cx, |v, cx| v.report_error(error, cx));
                    return None;
                }
            };
            this.update(cx, |v, cx| v.export_to(format, &path, cx).then_some(path))
                .ok()
                .flatten()
        })
    }

    pub(crate) fn export_png(
        &mut self,
        _: &ExportPng,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export(Format::Png, window, cx).detach();
    }

    pub(crate) fn export_svg(
        &mut self,
        _: &ExportSvg,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export(Format::Svg, window, cx).detach();
    }

    pub(crate) fn export_pdf(
        &mut self,
        _: &ExportPdf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export(Format::Pdf, window, cx).detach();
    }

    /// Puts the drawing on the clipboard as a PNG, at normal quality.
    pub(crate) fn copy_image(&mut self, _: &CopyImage, _: &mut Window, cx: &mut Context<Self>) {
        self.notice = Some(
            match Format::Png.render_with_font(
                &self.doc,
                &self.export_theme(cx),
                Quality::Normal,
                self.diagram_font().family.as_deref(),
            ) {
                Ok((bytes, missing)) => {
                    log::debug!("copied a {} byte PNG", bytes.len());
                    cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                        ImageFormat::Png,
                        bytes,
                    )));
                    outcome("copied the drawing as an image".to_owned(), &missing)
                }
                Err(e) => {
                    let error = e.context("cannot copy the drawing");
                    log::error!("{}", error.report());
                    error.report()
                }
            },
        );
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An export to the document's own file is refused and leaves it as it was; another path
    /// gets the drawing.
    #[test]
    fn export_refuses_the_documents_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        std::fs::write(&path, "flowchart LR\nA --> B\n").unwrap();
        let doc = Document::open(&path);
        let export =
            |path| export_file(&doc, Format::Svg, &Theme::LIGHT, Quality::Fine, None, path);
        let err = export(&path).unwrap_err();
        assert_eq!(
            err.report(),
            format!(
                "cannot export to {}: it is the diagram's own file",
                path.display()
            )
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "flowchart LR\nA --> B\n"
        );
        let svg = dir.path().join("a.svg");
        export(&svg).unwrap();
        assert!(std::fs::read_to_string(&svg).unwrap().starts_with("<svg"));
    }
}
