//! File viewer for images and text. Other types open in an external player.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

use drive_core::ErrorCode;
use eframe::egui::{self, ColorImage, RichText, TextureHandle, TextureOptions, Ui};
use image::RgbaImage;

use super::dialogs::Dialog;
use super::widgets::{Kind, button, empty, header, icon_button, muted};
use super::{App, Pick, Screen};
use crate::model::{Command, Entry, FileKind, UiError, func};
use crate::state::validate::NOTE_MAX;
use crate::theme::icons;
use crate::theme::palette::space;

const TEXT_LIMIT: u64 = 1024 * 1024;
const IMAGE_LIMIT: u64 = 64 * 1024 * 1024;
const LONGEST_SIDE: u32 = 4096;

#[derive(Debug)]
pub enum Content {
    Image(RgbaImage),
    Text(String),
    Unsupported,
}

type Outcome = Result<Content, UiError>;

#[derive(Default)]
pub struct Viewer {
    title: String,
    entry: Option<Entry>,
    content: Option<Outcome>,
    texture: Option<TextureHandle>,
    zoom: f32,
    pending: Option<Receiver<Outcome>>,
}

/// Decodes with limits, so a small file cannot expand to a huge bitmap.
fn decode(bytes: &[u8]) -> Outcome {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|_| UiError::new(ErrorCode::Io))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(400 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader.decode().map_err(|_| UiError::new(ErrorCode::Unsupported))?;
    let picture = if picture.width().max(picture.height()) > LONGEST_SIDE { picture.thumbnail(LONGEST_SIDE, LONGEST_SIDE) } else { picture };
    Ok(Content::Image(picture.to_rgba8()))
}

fn read_local(path: &Path) -> Outcome {
    let failed = |_| UiError::new(ErrorCode::Io);
    let mut bytes = Vec::new();
    File::open(path).map_err(failed)?.take(IMAGE_LIMIT + 1).read_to_end(&mut bytes).map_err(failed)?;
    if image::guess_format(&bytes).is_ok() {
        return if bytes.len() as u64 > IMAGE_LIMIT { Ok(Content::Unsupported) } else { decode(&bytes) };
    }
    if bytes.len() as u64 > TEXT_LIMIT || bytes.contains(&0) {
        return Ok(Content::Unsupported);
    }
    Ok(String::from_utf8(bytes).map_or(Content::Unsupported, Content::Text))
}

impl Viewer {
    fn reset(&mut self, title: String, entry: Option<Entry>) {
        *self = Self { title, entry, zoom: 1.0, ..Self::default() };
    }

    fn work(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Outcome + Send + 'static) {
        let (sender, receiver) = channel();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(job());
            wake.request_repaint();
        });
        self.pending = Some(receiver);
    }

    pub fn open_local(&mut self, ctx: &egui::Context, path: &Path) {
        self.reset(path.file_name().unwrap_or_default().to_string_lossy().into_owned(), None);
        let path = path.to_path_buf();
        self.work(ctx, move || read_local(&path));
    }

    fn rotate(&mut self) {
        if let Some(Ok(Content::Image(picture))) = &mut self.content {
            *picture = image::imageops::rotate90(picture);
            self.texture = None;
        }
    }
}

impl App {
    pub(super) fn preview_drive_file(&mut self, ctx: &egui::Context, entry: &Entry) {
        if matches!(entry.kind, FileKind::Video | FileKind::Audio) {
            self.open_in_player(ctx, entry.id.clone());
            return;
        }
        self.viewer.reset(entry.name.clone(), Some(entry.clone()));
        if entry.kind == FileKind::Image {
            self.run(Command::Thumbnail(entry.id.clone()));
        } else if is_text(entry) {
            self.run(Command::TextPreview(entry.id.clone()));
        } else {
            self.viewer.content = Some(Ok(Content::Unsupported));
        }
        self.screen = Screen::Preview;
    }

    /// Takes over what the engine or the reader thread delivered.
    fn receive_preview(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.viewer.pending.as_ref().and_then(|r| r.try_recv().ok()) {
            self.viewer.content = Some(result);
            self.viewer.pending = None;
        }
        let Some(entry) = &self.viewer.entry else { return };
        if self.viewer.content.is_some() || self.viewer.pending.is_some() {
            return;
        }
        if entry.kind == FileKind::Image {
            if let Some(bytes) = self.store.image.data.take() {
                self.viewer.work(ctx, move || decode(&bytes));
            } else if let Some(error) = self.store.image.error.take() {
                self.viewer.content = Some(Err(error));
            }
        } else if let Some(text) = self.store.text.data.take() {
            self.viewer.content = Some(Ok(Content::Text(text)));
        } else if let Some(error) = self.store.text.error.take() {
            self.viewer.content = Some(Err(error));
        }
    }

    fn viewer_actions(&mut self, ui: &mut Ui) {
        let p = self.palette;
        if button(ui, &p, Kind::Plain, Some(icons::FILE), self.t("preview_open_local"), true).clicked() {
            self.pick(ui.ctx(), Pick::LocalPreview);
        }
        if self.viewer.entry.is_some() && button(ui, &p, Kind::Quiet, None, self.t("action_back"), true).clicked() {
            self.go(Screen::Files);
        }
        let note = match (&self.viewer.content, &self.viewer.entry) {
            (Some(Ok(Content::Text(text))), Some(entry)) if is_note(entry) && text.len() <= NOTE_MAX => Some((entry.id.clone(), text.clone())),
            _ => None,
        };
        if let Some((id, text)) = note
            && self.command_button(ui, Kind::Plain, Some(icons::PENCIL), "preview_edit_note", func::SAVE_NOTE, true)
        {
            self.dialog = Some(Dialog::Note { id, text });
        }
        if matches!(self.viewer.content, Some(Ok(Content::Image(_)))) {
            if icon_button(ui, &p, icons::ROTATE_CCW, self.t("preview_rotate"), true).clicked() {
                self.viewer.rotate();
            }
            if icon_button(ui, &p, icons::ZOOM_IN, self.t("preview_zoom_in"), self.viewer.zoom < 8.0).clicked() {
                self.viewer.zoom *= 1.25;
            }
            if icon_button(ui, &p, icons::ZOOM_OUT, self.t("preview_zoom_out"), self.viewer.zoom > 0.25).clicked() {
                self.viewer.zoom /= 1.25;
            }
        }
    }

    pub(super) fn preview(&mut self, ui: &mut Ui) {
        let p = self.palette;
        self.receive_preview(ui.ctx());
        let title = if self.viewer.title.is_empty() { self.t("nav_preview").to_string() } else { self.viewer.title.clone() };
        header(ui, &p, &title, |ui| self.viewer_actions(ui));
        let content = self.viewer.content.take();
        match &content {
            Some(Ok(Content::Image(picture))) => self.picture(ui, picture),
            Some(Ok(Content::Text(text))) => {
                egui::ScrollArea::both().id_salt("text").auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).monospace()).selectable(true).extend());
                });
            }
            Some(Ok(Content::Unsupported)) => empty(ui, &p, icons::FILE, self.t("preview_failed"), self.t("preview_unsupported"), |_| {}),
            Some(Err(error)) => self.failed(ui, error, None),
            None if self.viewer.title.is_empty() => empty(ui, &p, icons::FILE_IMAGE, self.t("preview_open_local"), "", |_| {}),
            None => {
                ui.add_space(space::XL);
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(24.0));
                    muted(ui, &p, self.t("state_loading"));
                });
            }
        }
        if self.viewer.content.is_none() {
            self.viewer.content = content;
        }
    }

    fn picture(&mut self, ui: &mut Ui, picture: &RgbaImage) {
        let size = [picture.width() as usize, picture.height() as usize];
        let ctx = ui.ctx().clone();
        let load = || ctx.load_texture("viewer", ColorImage::from_rgba_unmultiplied(size, picture.as_raw()), TextureOptions::LINEAR);
        let texture = self.viewer.texture.get_or_insert_with(load).clone();
        let natural = texture.resolution_vec2();
        let room = ui.available_size();
        let fit = (room.x / natural.x).min(room.y / natural.y).min(1.0);
        let shown = natural * fit * self.viewer.zoom;
        egui::ScrollArea::both().id_salt("picture").auto_shrink([false, false]).show(ui, |ui| {
            ui.centered_and_justified(|ui| {
                ui.add(egui::Image::new((texture.id(), shown)).fit_to_exact_size(shown).alt_text(&self.viewer.title));
            });
        });
    }
}

fn is_note(entry: &Entry) -> bool {
    let extension = entry.name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    extension == "txt" || extension == "md"
}

fn is_text(entry: &Entry) -> bool {
    entry.mime.starts_with("text/") || is_note(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_files_are_sorted_by_content() {
        let dir = tempfile::tempdir().expect("tempdir");
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).expect("write");
            path
        };
        assert!(matches!(read_local(&write("a.txt", "héllo".as_bytes())), Ok(Content::Text(t)) if t == "héllo"));
        assert!(matches!(read_local(&write("b.bin", &[1, 0, 2])), Ok(Content::Unsupported)));
        assert!(matches!(read_local(&write("c.txt", &vec![b'a'; TEXT_LIMIT as usize + 1])), Ok(Content::Unsupported)));
        assert!(read_local(&write("d.png", b"\x89PNG\r\n\x1a\nbroken")).is_err());
        assert!(read_local(&dir.path().join("missing")).is_err());

        let mut png = Vec::new();
        RgbaImage::new(5000, 10).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).expect("png");
        assert!(matches!(read_local(&write("e.dat", &png)), Ok(Content::Image(i)) if i.width() == LONGEST_SIDE));
    }
}
