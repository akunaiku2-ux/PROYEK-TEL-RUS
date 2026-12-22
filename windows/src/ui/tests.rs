//! Interface tests on a headless egui context.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::dialogs::{Dialog, KeyTask};
use super::*;
use crate::engine::live::{LiveGateway, config};
use crate::engine::preview::PreviewGateway;
use crate::model::{Encryption, RatePreset, UiError};
use crate::state::i18n::LanguageChoice;

const WIDE: [f32; 2] = [1120.0, 720.0];

struct Bench {
    harness: Harness<'static, App>,
    _dir: tempfile::TempDir,
}

fn bench(size: [f32; 2], live: bool, setup: impl FnOnce(&mut App)) -> Bench {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = DataPaths { root: dir.path().join("data"), cache: dir.path().join("cache"), portable: true };
    paths.prepare().expect("folders");
    let gateway: Arc<dyn Gateway> = if live { Arc::new(LiveGateway::open(config(&paths, "test".into())).expect("engine")) } else { Arc::new(PreviewGateway::new(system::now())) };
    let mut app = App::new(&egui::Context::default(), paths, gateway, Vec::new());
    app.config.language = LanguageChoice::En;
    app.config.reduce_motion = true;
    app.config.onboarding_seen = true;
    app.go(Screen::Files);
    setup(&mut app);
    let mut ready = false;
    let harness = Harness::builder().with_size(size).wgpu().build_ui_state(
        move |ui, app: &mut App| {
            let ctx = ui.ctx().clone();
            // Fonts take effect on the frame after they are installed.
            if !std::mem::replace(&mut ready, true) {
                palette::install_fonts(&ctx);
                ctx.request_repaint();
                return;
            }
            app.tick(&ctx);
            app.draw(ui);
        },
        app,
    );
    let mut bench = Bench { harness, _dir: dir };
    bench.settle();
    bench
}

impl Bench {
    /// Steps until the worker threads have answered.
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_millis(250);
        while Instant::now() < end {
            self.harness.step();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn app(&mut self) -> &mut App {
        self.harness.state_mut()
    }

    fn go(&mut self, screen: Screen) {
        self.app().go(screen);
        self.settle();
    }

    fn press(&mut self, action: Shortcut) {
        let ctx = self.harness.ctx.clone();
        self.app().shortcut(&ctx, action);
        self.settle();
    }

    fn sees(&self, label: &str) -> bool {
        self.harness.query_all_by_label_contains(label).next().is_some()
    }

    /// Saves an image when CI asks for screenshots.
    fn save(&mut self, name: &str) {
        let Some(folder) = std::env::var_os("UI_SHOTS") else { return };
        let image = self.harness.render().expect("render");
        std::fs::create_dir_all(&folder).expect("folder");
        image.save(PathBuf::from(folder).join(format!("{name}.png"))).expect("save");
    }
}

#[test]
fn every_screen_draws_in_both_languages_at_the_smallest_size() {
    for language in [LanguageChoice::En, LanguageChoice::Id] {
        let mut b = bench([760.0, 480.0], false, |app| app.config.language = language);
        for screen in Screen::EVERY {
            b.go(screen);
            b.save(&format!("small-{language:?}-{screen:?}"));
        }
    }
}

#[test]
fn every_screen_draws_in_every_theme() {
    for theme in [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::Black] {
        let mut b = bench(WIDE, false, |app| app.config.theme = theme);
        for screen in Screen::EVERY {
            b.go(screen);
            b.save(&format!("{theme:?}-{screen:?}"));
        }
        b.app().config.grid = true;
        b.go(Screen::Files);
        b.save(&format!("{theme:?}-FilesGrid"));
        b.app().dialog = Some(Dialog::key(KeyTask::Enable));
        b.settle();
        b.save(&format!("{theme:?}-DialogKey"));
    }
}

#[test]
fn live_engine_shows_missing_functions_instead_of_data() {
    let mut b = bench(WIDE, true, |_| {});
    assert!(b.sees("Not available in this version"));
    assert!(b.sees("Needs engine function: list_folder"));
    assert!(!b.sees("Preview build"));
    assert!(!b.sees("sample-photo.jpg"));
    b.save("live-Files");
    b.go(Screen::Diagnostics);
    assert!(b.sees("Not connected yet"));
    b.save("live-Diagnostics");
}

#[test]
fn preview_data_is_labelled_as_preview() {
    let b = bench(WIDE, false, |_| {});
    assert!(b.sees("Preview build with sample data"));
    assert!(b.sees("sample-photo.jpg"));
}

#[test]
fn search_without_results_can_be_cleared() {
    let mut b = bench(WIDE, false, |_| {});
    b.app().store.search = "nothing-like-this".into();
    b.app().load(Query::Search("nothing-like-this".into()));
    b.settle();
    assert!(b.sees("No files match"));
    b.app().clear_search();
    b.settle();
    assert!(b.sees("sample-photo.jpg"));
}

#[test]
fn moving_to_trash_asks_first() {
    let mut b = bench(WIDE, false, |_| {});
    b.press(Shortcut::SelectAll);
    assert_eq!(b.app().selection.len(), 7);
    b.press(Shortcut::Delete);
    assert!(b.sees("Move 7 items to trash?"));
    b.press(Shortcut::Close);
    assert!(b.app().dialog.is_none());
}

#[test]
fn locked_drive_hides_files() {
    let mut b = bench(WIDE, false, |_| {});
    b.app().store.encryption.data = Some(Encryption { enabled: true, locked: true, backup_exists: true });
    b.harness.step();
    assert!(b.sees("This drive is locked"));
    assert!(!b.sees("sample-photo.jpg"));
}

#[test]
fn sign_in_walks_through_code_and_password() {
    let mut b = bench(WIDE, false, |_| {});
    b.go(Screen::SignIn);
    b.app().run(Command::StartPhone(Default::default()));
    b.settle();
    assert!(b.sees("Telegram sent a code to"));
    assert!(b.sees("You can request another code in"));
    b.app().run(Command::SubmitCode(Default::default()));
    b.settle();
    assert!(b.sees("Two-step verification password"));
    b.app().run(Command::SubmitPassword(Default::default()));
    b.settle();
    assert!(b.sees("You are signed in"));
}

#[test]
fn a_failed_reload_keeps_old_data() {
    let mut b = bench(WIDE, false, |_| {});
    b.app().store.files.error = Some(UiError::new(drive_core::ErrorCode::Network));
    b.harness.step();
    assert!(b.sees("Could not reach Telegram"));
    assert!(b.sees("sample-photo.jpg"));
}

#[test]
fn dropped_items_open_the_torrent_dialog_and_name_what_was_refused() {
    let mut b = bench(WIDE, false, |_| {});
    let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    b.app().receive(vec![Incoming::Magnet(magnet.into())], &["bad.lnk".into()]);
    b.settle();
    assert!(b.sees("Sample torrent"));
    assert!(b.app().store.toasts.iter().any(|t| t.key == "desk_drop_rejected"));
}

#[test]
fn navigation_works_by_accessible_name() {
    let mut b = bench(WIDE, false, |_| {});
    b.harness.get_by_role_and_label(egui::Role::Button, "Bots").click();
    b.settle();
    assert_eq!(b.app().screen, Screen::Bots);
    assert!(b.sees("Channel admins: 48 of 50"));
}

#[test]
fn engine_settings_are_shown_and_changed_through_the_engine() {
    let mut b = bench(WIDE, false, |app| app.go(Screen::Channels));
    b.harness.get_by_label("Sync the index automatically").click();
    b.settle();
    assert_eq!(b.app().store.settings.data.map(|s| s.auto_sync), Some(false));
    b.app().run(Command::SetPreset(RatePreset::Fast));
    b.settle();
    assert_eq!(b.app().store.settings.data.map(|s| s.preset), Some(RatePreset::Fast));
}

#[test]
fn download_limit_is_marked_after_the_engine_accepted_it() {
    let mut b = bench(WIDE, false, |app| app.go(Screen::Transfers));
    b.harness.get_by_label("Download limit").click();
    b.settle();
    b.save("DialogLimit");
    b.harness.get_by_label("2.0 MB/s").click();
    b.settle();
    assert_eq!(b.app().store.speed_limit, None);
    b.harness.get_by_label("Save").click();
    b.settle();
    assert_eq!(b.app().store.speed_limit, Some(2 << 20));
    assert!(b.app().dialog.is_none());
}

#[test]
fn engine_log_is_shown_apart_from_the_app_log() {
    let mut b = bench(WIDE, false, |app| app.go(Screen::Diagnostics));
    assert!(b.app().store.engine_log.data.as_ref().is_some_and(|lines| lines.len() == 2));
    assert!(b.app().store.log.iter().all(|(_, line)| !line.contains("sample engine line")));
}
