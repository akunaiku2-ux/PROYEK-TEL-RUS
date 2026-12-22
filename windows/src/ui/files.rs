//! Drive browser, trash and offline lists.

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Modifiers, Rect, RichText, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo};

use super::dialogs::{Confirm, Dialog};
use super::widgets::{Kind, banner, button, choice, empty, header, heading, icon, icon_button, muted};
use super::{App, LinkUse, Pick};
use crate::model::{Command, Entry, FileKind, Query, func, move_folders};
use crate::state::app_state::{FileFilter, SortKey, arrange};
use crate::theme::icons;
use crate::theme::palette::{icon_font, radius, semibold, space};

const ROW: f32 = 36.0;
const TILE: egui::Vec2 = egui::vec2(148.0, 116.0);

fn glyph(kind: FileKind) -> char {
    match kind {
        FileKind::Folder => icons::FOLDER,
        FileKind::Image => icons::FILE_IMAGE,
        FileKind::Video => icons::FILE_VIDEO,
        FileKind::Audio => icons::FILE_AUDIO,
        FileKind::Document => icons::FILE_TEXT,
        FileKind::Archive => icons::FILE_ARCHIVE,
        FileKind::Other => icons::FILE,
    }
}

/// Clicks a row can produce. Applied after drawing.
enum Act {
    Click { id: String, ctrl: bool, shift: bool },
    Context(String),
    Open(Entry),
}

impl App {
    fn shown(&self) -> Vec<Entry> {
        let slot = if self.store.search.is_empty() { &self.store.files } else { &self.store.found };
        let entries = slot.data.as_deref().unwrap_or_default();
        arrange(entries, self.filter, self.sort, self.descending).into_iter().cloned().collect()
    }

    fn selected(&self) -> Vec<Entry> {
        self.shown().into_iter().filter(|e| self.selection.contains(&e.id)).collect()
    }

    pub(super) fn select_all(&mut self) {
        let shown = self.shown();
        let ids: Vec<&str> = shown.iter().map(|e| e.id.as_str()).collect();
        self.selection.select_all(&ids);
    }

    pub(super) fn ask_trash(&mut self) {
        let selected = self.selected();
        let what = match selected.as_slice() {
            [] => return,
            [one] => format!("\"{}\"", one.name),
            many => self.tf("files_items_shown", &[&many.len().to_string()]),
        };
        self.dialog = Some(Dialog::Confirm(Confirm {
            title: self.tf("file_to_trash_confirm", &[&what]),
            body: "file_to_trash_body",
            action: "file_to_trash",
            danger: false,
            command: Command::Trash(selected.into_iter().map(|e| e.id).collect()),
        }));
    }

    pub(super) fn ask_rename(&mut self) {
        if let [one] = self.selected().as_slice() {
            self.dialog = Some(Dialog::Rename { id: one.id.clone(), folder: one.is_folder(), name: one.name.clone() });
        }
    }

    pub(super) fn files(&mut self, ui: &mut Ui) {
        let p = self.palette;
        if self.store.encryption.data.as_ref().is_some_and(|e| e.enabled && e.locked) {
            empty(ui, &p, icons::LOCK, self.t("state_locked_title"), self.t("state_locked_body"), |ui| {
                if button(ui, &p, Kind::Primary, Some(icons::LOCK_OPEN), self.t("state_unlock_action"), true).clicked() {
                    self.dialog = Some(Dialog::unlock());
                }
            });
            return;
        }
        self.file_actions(ui);
        if let Some((ids, copy, folders)) = self.carrying.clone() {
            let text = self.tf("files_selected", &[&ids.len().to_string()]);
            let to = self.store.folder();
            banner(ui, &p, if copy { icons::COPY } else { icons::MOVE }, p.primary, &text, |ui| {
                if button(ui, &p, Kind::Quiet, None, self.t("action_cancel"), true).clicked() {
                    self.carrying = None;
                }
                let (key, command) = if copy {
                    ("file_copy_here", Command::Copy { ids: ids.clone(), to: to.clone() })
                } else {
                    ("file_move_here", Command::Move { ids: ids.clone(), to: to.clone(), folders })
                };
                if button(ui, &p, Kind::Primary, None, self.t(key), true).clicked() {
                    self.carrying = None;
                    self.run(command);
                }
            });
        }

        let searching = !self.store.search.is_empty();
        let query = if searching { Query::Search(self.store.search.clone()) } else { Query::Folder(self.store.folder()) };
        let slot = std::mem::take(if searching { &mut self.store.found } else { &mut self.store.files });
        let ready = self.slot(ui, &slot, &query);
        let total = slot.data.as_ref().map_or(0, Vec::len);
        *(if searching { &mut self.store.found } else { &mut self.store.files }) = slot;
        if !ready {
            return;
        }

        let mut filter = self.filter;
        let options = FileFilter::ALL.map(|(f, key)| (f, self.t(key)));
        choice(ui, &p, &mut filter, &options);
        self.filter = filter;
        ui.add_space(space::XS);

        let shown = self.shown();
        let ids: Vec<&str> = shown.iter().map(|e| e.id.as_str()).collect();
        self.selection.retain(&ids);
        if shown.is_empty() {
            if searching {
                let title = self.tf("files_search_empty", &[&self.store.search]);
                empty(ui, &p, icons::SEARCH, &title, self.t("files_search_empty_body"), |_| {});
            } else if total == 0 {
                empty(ui, &p, icons::FOLDER, self.t("files_empty_title"), self.t("files_empty_body"), |_| {});
            } else {
                let title = self.tf("files_search_empty", &[self.t(FileFilter::ALL.iter().find(|(f, _)| *f == self.filter).map_or("filter_all", |(_, k)| k))]);
                empty(ui, &p, icons::SEARCH, &title, self.t("files_search_empty_body"), |_| {});
            }
            return;
        }
        let mut acts = Vec::new();
        if self.config.grid {
            self.grid(ui, &shown, &mut acts);
        } else {
            self.table_header(ui);
            egui::ScrollArea::vertical().id_salt("files").auto_shrink([false, false]).show_rows(ui, ROW, shown.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for entry in &shown[range] {
                    self.file_row(ui, entry, &mut acts);
                }
            });
        }
        for act in acts {
            match act {
                Act::Click { id, ctrl, shift } => self.selection.click(&id, &ids, ctrl, shift),
                Act::Context(id) => self.selection.context(&id),
                Act::Open(entry) => self.open_entry(ui.ctx(), &entry),
            }
        }
    }

    pub(super) fn open_entry(&mut self, ctx: &egui::Context, entry: &Entry) {
        if entry.is_folder() {
            let mut path = self.store.path.clone();
            path.push((entry.id.clone(), entry.name.clone()));
            self.open_folder(path);
        } else {
            self.preview_drive_file(ctx, entry);
        }
    }

    fn file_actions(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.horizontal_wrapped(|ui| {
            if self.selection.is_empty() {
                if self.command_button(ui, Kind::Primary, Some(icons::UPLOAD), "files_upload", func::UPLOAD_PATH, true) {
                    self.pick(ui.ctx(), Pick::UploadFiles);
                }
                if self.command_button(ui, Kind::Plain, Some(icons::FOLDER_UP), "files_upload_folder", func::UPLOAD_PATH, true) {
                    self.pick(ui.ctx(), Pick::UploadFolder);
                }
                if self.command_button(ui, Kind::Plain, Some(icons::FOLDER_PLUS), "files_new_folder", func::CREATE_FOLDER, true) {
                    self.dialog = Some(Dialog::NewFolder(String::new()));
                }
                if button(ui, &p, Kind::Plain, Some(icons::LINK), self.t("files_add_http"), true).clicked() {
                    self.store.probe = Default::default();
                    self.dialog = Some(Dialog::link(self.paths.downloads()));
                }
                if button(ui, &p, Kind::Plain, Some(icons::MAGNET), self.t("files_add_torrent"), true).clicked() {
                    self.store.torrent = Default::default();
                    self.dialog = Some(Dialog::torrent(self.paths.downloads(), String::new()));
                }
            } else {
                self.selection_actions(ui);
            }
            ui.separator();
            let (glyph, key) = if self.config.grid { (icons::LIST, "files_view_list") } else { (icons::LAYOUT_GRID, "files_view_grid") };
            if icon_button(ui, &p, glyph, self.t(key), true).clicked() {
                self.config.grid = !self.config.grid;
                self.save_config();
            }
            let label = self.t("files_sort");
            let response = ui.menu_button((icon(icons::SLIDERS_HORIZONTAL, 15.0, p.text), RichText::new(label)), |ui| {
                for (key, text) in SortKey::ALL {
                    ui.radio_value(&mut self.sort, key, self.lang.t(text));
                }
                ui.separator();
                ui.checkbox(&mut self.descending, self.lang.t("sort_descending"));
            });
            response.response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        });
        ui.add_space(space::S);
    }

    fn selection_actions(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.label(RichText::new(self.tf("files_selected", &[&self.selection.len().to_string()])).font(semibold(14.0)));
        if self.command_button(ui, Kind::Plain, Some(icons::DOWNLOAD), "file_download", func::DOWNLOAD_FILE, true) {
            self.pick(ui.ctx(), Pick::DownloadTo);
        }
        let selected = self.selected();
        let move_kind = move_folders(&selected);
        let move_function = if move_kind == Some(true) { func::MOVE_FOLDER } else { func::MOVE_FILE };
        if self.command_button(ui, Kind::Plain, Some(icons::MOVE), "file_move", move_function, move_kind.is_some()) {
            self.carrying = Some((selected.iter().map(|entry| entry.id.clone()).collect(), false, move_kind == Some(true)));
            self.selection.clear();
        }
        if move_kind.is_none() && !selected.is_empty() {
            muted(ui, &self.palette, self.t("file_move_mixed_note"));
        }
        if self.command_button(ui, Kind::Plain, Some(icons::COPY), "file_copy_to", func::COPY_FILE, true) {
            self.carrying = Some((self.selection.ids(), true, false));
            self.selection.clear();
        }
        if self.command_button(ui, Kind::Plain, Some(icons::TRASH_2), "file_to_trash", func::TRASH_FILE, true) {
            self.ask_trash();
        }
        if icon_button(ui, &p, icons::X, self.t("action_clear_selection"), true).clicked() {
            self.selection.clear();
        }
    }

    /// Right-click menu. Actions for one file are off when several are selected.
    fn file_menu(&mut self, ui: &mut Ui, entry: &Entry) {
        let ids = if self.selection.contains(&entry.id) { self.selection.ids() } else { vec![entry.id.clone()] };
        let single = ids.len() == 1;
        let selected = self.selected();
        let selected = if selected.is_empty() { vec![entry.clone()] } else { selected };
        let move_kind = move_folders(&selected);
        let move_function = if move_kind == Some(true) { func::MOVE_FOLDER } else { func::MOVE_FILE };
        let item = |app: &Self, ui: &mut Ui, glyph: char, key: &'static str, function: Option<&str>, ready: bool| {
            let provided = function.is_none_or(|f| app.engine.provides(f));
            let label = app.t(key);
            let response = ui.add_enabled(ready && provided, egui::Button::new((icon(glyph, 14.0, app.palette.text), label)));
            response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, ready && provided, label));
            let clicked = response.clicked();
            let hint = if !provided {
                "engine_missing_short"
            } else if key == "file_move" && !ready {
                "file_move_mixed_note"
            } else {
                "file_multi_note"
            };
            response.on_disabled_hover_text(app.t(hint));
            if clicked {
                ui.close();
            }
            clicked
        };
        ui.set_min_width(220.0);
        if item(self, ui, icons::EXTERNAL_LINK, "action_open", None, single) {
            self.open_entry(ui.ctx(), entry);
        }
        let media = matches!(entry.kind, FileKind::Video | FileKind::Audio);
        // One link at a time, so an answer cannot be used for another file.
        let linkable = single && !self.store.is_busy(func::STREAM_URL);
        if media && item(self, ui, icons::PLAY, "file_external", Some(func::STREAM_URL), linkable) {
            self.open_in_player(ui.ctx(), entry.id.clone());
        }
        if !entry.is_folder() && item(self, ui, icons::LINK, "file_copy_link", Some(func::STREAM_URL), linkable) {
            self.request_link(LinkUse::Copy, entry.id.clone());
        }
        if item(self, ui, icons::DOWNLOAD, "file_download", Some(func::DOWNLOAD_FILE), !entry.is_folder()) {
            self.selection.context(&entry.id);
            self.pick(ui.ctx(), Pick::DownloadTo);
        }
        ui.separator();
        let rename_function = if entry.is_folder() { func::RENAME_FOLDER } else { func::RENAME_FILE };
        if item(self, ui, icons::PENCIL, "file_rename", Some(rename_function), single) {
            self.dialog = Some(Dialog::Rename { id: entry.id.clone(), folder: entry.is_folder(), name: entry.name.clone() });
        }
        if item(self, ui, icons::MOVE, "file_move", Some(move_function), move_kind.is_some()) {
            self.carrying = Some((ids.clone(), false, move_kind == Some(true)));
        }
        if item(self, ui, icons::COPY, "file_copy_to", Some(func::COPY_FILE), !entry.is_folder()) {
            self.carrying = Some((ids.clone(), true, false));
        }
        if !entry.is_folder() {
            let key = if entry.favorite { "file_unfavorite" } else { "file_favorite" };
            if item(self, ui, icons::STAR, key, Some(func::SET_FAVORITE), true) {
                self.run(Command::Favorite { ids: ids.clone(), on: !entry.favorite });
            }
            let key = if entry.pinned { "file_unpin" } else { "file_pin" };
            if item(self, ui, icons::PIN, key, Some(func::SET_PINNED), true) {
                self.run(Command::Pin { ids: ids.clone(), on: !entry.pinned });
            }
        }
        if item(self, ui, icons::INFO, "file_info", None, single) {
            self.selection.context(&entry.id);
            self.details = true;
        }
        ui.separator();
        if item(self, ui, icons::TRASH_2, "file_to_trash", Some(func::TRASH_FILE), true) {
            self.selection.context(&entry.id);
            self.ask_trash();
        }
    }

    /// Name, date and size columns. The date goes first when space runs out.
    fn columns(rect: Rect) -> (f32, Option<f32>, f32) {
        let size = rect.right() - 12.0;
        let date = (rect.width() > 460.0).then_some(size - 110.0);
        let name_end = date.map_or(size - 90.0, |d| d - 140.0);
        (name_end, date, size)
    }

    fn table_header(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::hover());
        let (_, date, size) = Self::columns(rect);
        let font = FontId::proportional(12.5);
        let y = rect.center().y;
        let painter = ui.painter();
        painter.text(egui::pos2(rect.left() + 40.0, y), Align2::LEFT_CENTER, self.t("sort_name"), font.clone(), p.text_muted);
        if let Some(date) = date {
            painter.text(egui::pos2(date, y), Align2::RIGHT_CENTER, self.t("sort_date"), font.clone(), p.text_muted);
        }
        painter.text(egui::pos2(size, y), Align2::RIGHT_CENTER, self.t("sort_size"), font, p.text_muted);
        painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.outline));
    }

    fn describe(&self, entry: &Entry) -> String {
        let kind = if entry.is_folder() { self.t("files_folder").to_string() } else { self.bytes(entry.size) };
        format!("{}, {kind}", entry.name)
    }

    fn react(&mut self, ui: &Ui, response: &egui::Response, entry: &Entry, acts: &mut Vec<Act>) {
        let modifiers = ui.input(|i| i.modifiers);
        let enter = response.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if response.double_clicked() || enter {
            acts.push(Act::Open(entry.clone()));
        } else if response.clicked() {
            acts.push(Act::Click { id: entry.id.clone(), ctrl: modifiers.command, shift: modifiers.shift });
        }
        if response.secondary_clicked() {
            acts.push(Act::Context(entry.id.clone()));
        }
        response.context_menu(|ui| self.file_menu(ui, entry));
    }

    fn file_row(&mut self, ui: &mut Ui, entry: &Entry, acts: &mut Vec<Act>) {
        let p = self.palette;
        let selected = self.selection.contains(&entry.id);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), Sense::click());
        let name = self.describe(entry);
        response.widget_info(|| WidgetInfo::selected(Role::Row, true, selected, &name));
        let fill = if selected {
            p.primary_soft
        } else if response.hovered() {
            p.raised
        } else {
            Color32::TRANSPARENT
        };
        let painter = ui.painter().clone();
        painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), fill);
        if response.has_focus() {
            painter.rect_stroke(rect.shrink(1.0), CornerRadius::same(radius::CONTROL), Stroke::new(2.0, p.primary), StrokeKind::Inside);
        }
        let y = rect.center().y;
        let (name_end, date, size) = Self::columns(rect);
        let secondary = if selected { p.text } else { p.text_muted };
        let tint = if entry.is_folder() { p.primary } else { secondary };
        painter.text(egui::pos2(rect.left() + 20.0, y), Align2::CENTER_CENTER, glyph(entry.kind), icon_font(17.0), tint);
        let mut end = name_end;
        for (on, mark) in [(entry.encrypted, icons::LOCK), (entry.pinned, icons::HARD_DRIVE_DOWNLOAD), (entry.favorite, icons::STAR)] {
            if on {
                painter.text(egui::pos2(end - 8.0, y), Align2::CENTER_CENTER, mark, icon_font(13.0), secondary);
                end -= 20.0;
            }
        }
        let left = rect.left() + 40.0;
        paint_truncated(ui, &entry.name, FontId::proportional(14.0), p.text, egui::pos2(left, y), end - left - 8.0);
        let small = FontId::proportional(13.0);
        if let Some(date) = date {
            painter.text(egui::pos2(date, y), Align2::RIGHT_CENTER, self.when(entry.modified), small.clone(), secondary);
        }
        if !entry.is_folder() {
            painter.text(egui::pos2(size, y), Align2::RIGHT_CENTER, self.bytes(entry.size), small, secondary);
        }
        self.react(ui, &response, entry, acts);
    }

    fn grid(&mut self, ui: &mut Ui, shown: &[Entry], acts: &mut Vec<Act>) {
        let p = self.palette;
        let gap = space::S;
        let columns = (((ui.available_width() + gap) / (TILE.x + gap)).floor() as usize).max(1);
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        egui::ScrollArea::vertical().id_salt("tiles").auto_shrink([false, false]).show_rows(ui, TILE.y, shown.len().div_ceil(columns), |ui, range| {
            for line in range {
                ui.horizontal(|ui| {
                    for entry in shown.iter().skip(line * columns).take(columns) {
                        let selected = self.selection.contains(&entry.id);
                        let (rect, response) = ui.allocate_exact_size(TILE, Sense::click());
                        let name = self.describe(entry);
                        response.widget_info(|| WidgetInfo::selected(Role::Cell, true, selected, &name));
                        let fill = if selected {
                            p.primary_soft
                        } else if response.hovered() {
                            p.hover
                        } else {
                            p.raised
                        };
                        let painter = ui.painter().clone();
                        painter.rect_filled(rect, CornerRadius::same(radius::PANEL), fill);
                        if response.has_focus() {
                            painter.rect_stroke(rect, CornerRadius::same(radius::PANEL), Stroke::new(2.0, p.primary), StrokeKind::Inside);
                        }
                        let tint = if entry.is_folder() { p.primary } else { p.text_muted };
                        painter.text(rect.center_top() + egui::vec2(0.0, 38.0), Align2::CENTER_CENTER, glyph(entry.kind), icon_font(30.0), tint);
                        paint_truncated(ui, &entry.name, FontId::proportional(13.5), p.text, egui::pos2(rect.left() + 12.0, rect.bottom() - 38.0), TILE.x - 24.0);
                        let detail = if entry.is_folder() { self.t("files_folder").to_string() } else { self.bytes(entry.size) };
                        let color = if selected { p.text } else { p.text_muted };
                        painter.text(egui::pos2(rect.left() + 12.0, rect.bottom() - 18.0), Align2::LEFT_CENTER, detail, FontId::proportional(12.5), color);
                        self.react(ui, &response, entry, acts);
                    }
                });
            }
        });
    }

    pub(super) fn details_panel(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            heading(ui, &p, self.t("action_details"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, &p, icons::X, self.t("action_close"), true).clicked() {
                    self.details = false;
                }
            });
        });
        ui.separator();
        let selected = self.selected();
        let [entry] = selected.as_slice() else {
            let text = if selected.is_empty() { self.t("desk_no_selection").to_string() } else { self.tf("files_selected", &[&selected.len().to_string()]) };
            muted(ui, &p, &text);
            return;
        };
        let yes_no = if entry.encrypted { "info_encrypted_yes" } else { "info_encrypted_no" };
        let mut facts = vec![("info_name", entry.name.clone()), ("info_path", entry.path.clone()), ("info_modified", self.when(entry.modified))];
        if !entry.is_folder() {
            facts.push(("info_size", self.bytes(entry.size)));
            facts.push(("info_type", entry.mime.clone()));
            facts.push(("info_parts", entry.parts.to_string()));
            facts.push(("info_encrypted", self.t(yes_no).to_string()));
            facts.push(("info_checksum", entry.sha256.clone().unwrap_or_else(|| self.t("info_checksum_pending").to_string())));
        }
        facts.push(("info_channel", entry.channel.clone()));
        egui::ScrollArea::vertical().id_salt("facts").show(ui, |ui| {
            for (key, value) in facts {
                ui.label(RichText::new(self.t(key)).size(12.5).color(p.text_muted));
                ui.add(egui::Label::new(value).wrap().selectable(true));
                ui.add_space(space::XS);
            }
        });
    }

    pub(super) fn trash(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.trash);
        let has_items = slot.data.as_ref().is_some_and(|d| !d.is_empty());
        header(ui, &p, self.t("trash_title"), |ui| {
            if self.command_button(ui, Kind::Plain, Some(icons::TRASH_2), "trash_empty_action", func::EMPTY_TRASH, has_items) {
                let count = slot.data.as_ref().map_or(0, Vec::len).to_string();
                self.ask_delete(&self.tf("files_items_shown", &[&count]), Command::EmptyTrash);
            }
        });
        if self.slot(ui, &slot, &Query::Trash) {
            if has_items {
                let items = slot.data.as_deref().unwrap_or_default();
                // Items that are gone must not be part of the next action.
                let picked: Vec<String> = items.iter().filter(|e| self.trash_chosen.contains(&e.id)).map(|e| e.id.clone()).collect();
                self.trash_bar(ui, items, &picked);
                ui.add_space(space::S);
                self.simple_list(ui, items, true, |app, ui, entry| {
                    if !picked.is_empty() {
                        return;
                    }
                    if icon_button(ui, &p, icons::TRASH_2, app.t("trash_delete"), app.engine.provides(func::DELETE_FILE)).clicked() {
                        app.ask_delete(&format!("\"{}\"", entry.name), Command::DeleteForever(vec![entry.id.clone()]));
                    }
                    if app.command_button(ui, Kind::Quiet, Some(icons::ROTATE_CCW), "trash_restore", func::RESTORE_FILE, true) {
                        app.run(Command::Restore(vec![entry.id.clone()]));
                    }
                });
            } else {
                empty(ui, &p, icons::TRASH_2, self.t("trash_empty"), self.t("trash_empty_body"), |_| {});
            }
        }
        self.store.trash = slot;
    }

    fn trash_bar(&mut self, ui: &mut Ui, items: &[Entry], picked: &[String]) {
        let p = self.palette;
        ui.horizontal_wrapped(|ui| {
            if picked.is_empty() {
                if button(ui, &p, Kind::Plain, None, self.t("action_select_all"), true).clicked() {
                    self.trash_chosen = items.iter().map(|e| e.id.clone()).collect();
                }
                muted(ui, &p, self.t("trash_no_expiry"));
                return;
            }
            let count = self.tf("files_selected", &[&picked.len().to_string()]);
            ui.label(RichText::new(count).font(semibold(14.0)));
            if self.command_button(ui, Kind::Plain, Some(icons::ROTATE_CCW), "trash_restore", func::RESTORE_FILE, true) {
                self.run(Command::Restore(picked.to_vec()));
                self.trash_chosen.clear();
            }
            if self.command_button(ui, Kind::Plain, Some(icons::TRASH_2), "trash_delete", func::DELETE_FILE, true) {
                self.ask_delete(&self.tf("files_items_shown", &[&picked.len().to_string()]), Command::DeleteForever(picked.to_vec()));
            }
            if icon_button(ui, &p, icons::X, self.t("action_clear_selection"), true).clicked() {
                self.trash_chosen.clear();
            }
        });
    }

    fn ask_delete(&mut self, what: &str, command: Command) {
        self.dialog = Some(Dialog::Confirm(Confirm { title: self.tf("trash_delete_confirm", &[what]), body: "trash_delete_body", action: "trash_delete", danger: true, command }));
    }

    pub(super) fn offline(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.offline);
        header(ui, &p, self.t("offline_title"), |_| {});
        if self.slot(ui, &slot, &Query::Offline) {
            let items = slot.data.as_deref().unwrap_or_default();
            if items.is_empty() {
                empty(ui, &p, icons::HARD_DRIVE_DOWNLOAD, self.t("offline_empty"), self.t("offline_empty_body"), |_| {});
            } else {
                let used = self.bytes(items.iter().map(|e| e.size).sum());
                muted(ui, &p, &self.tf("offline_total", &[&used]));
                ui.add_space(space::S);
                self.simple_list(ui, items, false, |app, ui, entry| {
                    if app.command_button(ui, Kind::Quiet, Some(icons::X), "file_unpin", func::SET_PINNED, true) {
                        app.dialog = Some(Dialog::Confirm(Confirm {
                            title: app.tf("offline_unpin_confirm", &[&format!("\"{}\"", entry.name)]),
                            body: "offline_unpin_body",
                            action: "file_unpin",
                            danger: false,
                            command: Command::Pin { ids: vec![entry.id.clone()], on: false },
                        }));
                    }
                    if button(ui, &p, Kind::Quiet, None, app.t("action_open"), true).clicked() {
                        app.open_entry(ui.ctx(), entry);
                    }
                });
            }
        }
        self.store.offline = slot;
    }

    fn simple_list(&mut self, ui: &mut Ui, items: &[Entry], ticks: bool, actions: impl Fn(&mut Self, &mut Ui, &Entry)) {
        let p = self.palette;
        egui::ScrollArea::vertical().id_salt("list").auto_shrink([false, false]).show_rows(ui, 44.0, items.len(), |ui, range| {
            for entry in &items[range] {
                ui.push_id(&entry.id, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_height(36.0);
                        if ticks {
                            let mut ticked = self.trash_chosen.contains(&entry.id);
                            let response = ui.checkbox(&mut ticked, "");
                            response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, ticked, &entry.name));
                            if response.changed() {
                                if ticked {
                                    self.trash_chosen.insert(entry.id.clone());
                                } else {
                                    self.trash_chosen.remove(&entry.id);
                                }
                            }
                        }
                        ui.label(icon(glyph(entry.kind), 17.0, p.text_muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            actions(self, ui, entry);
                            ui.label(RichText::new(self.bytes(entry.size)).size(13.0).color(p.text_muted));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(&entry.name).truncate()));
                        });
                    });
                });
            }
        });
    }
}

fn paint_truncated(ui: &Ui, text: &str, font: FontId, color: Color32, left_center: egui::Pos2, width: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(10.0));
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(left_center - egui::vec2(0.0, galley.size().y / 2.0), galley, color);
}
