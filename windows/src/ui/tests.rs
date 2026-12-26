//! Interface tests on a headless egui context.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::dialogs::{Dialog, KeyTask};
use super::*;
use crate::engine::live::{LiveGateway, config};
use crate::engine::preview::PreviewGateway;
use crate::model::{Encryption, RatePreset, Transfer, TransferSource, TransferState, UiError};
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
fn setup_browser_failure_is_announced_without_blocking_setup() {
    let mut b = bench(WIDE, false, |app| app.go(Screen::Setup));
    b.app().open_api_site(|_| Ok(()));
    assert!(b.app().store.toasts.is_empty());

    b.app().open_api_site(|_| Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no browser")));
    b.settle();
    assert_eq!(b.app().screen, Screen::Setup);
    assert!(b.app().store.toasts.iter().any(|toast| toast.key == "setup_browser_unavailable"));
    assert!(b.sees("No browser can open my.telegram.org"));
    b.save("setup-browser-unavailable");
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
    assert!(b.sees("Failed"));
    assert!(b.sees("Telegram connection"));
    assert!(!b.sees("mtproto"));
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
fn moving_a_selected_folder_uses_the_folder_move_flow() {
    let mut b = bench(WIDE, false, |_| {});
    b.app().selection.click("d1", &["d1", "d2", "f1", "f2", "f3", "f4", "f5"], false, false);
    b.settle();

    b.harness.get_by_label("Move").click();
    b.settle();
    assert_eq!(b.app().carrying, Some((vec!["d1".into()], false, true)));
    assert!(b.sees("Move here"));

    b.harness.get_by_label("Move here").click();
    b.settle();
    assert!(b.app().carrying.is_none());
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
fn empty_transfer_filter_explains_and_returns_to_all_transfers() {
    let mut b = bench(WIDE, false, |app| app.go(Screen::Transfers));
    b.app().store.transfers.data = Some(vec![Transfer {
        id: "upload".into(),
        source: TransferSource::Upload,
        name: "sample-upload.bin".into(),
        state: TransferState::Queued,
        done: 0,
        total: Some(100),
        speed: 0,
        error: None,
    }]);
    b.app().transfer_filter = TransferFilter::Downloads;
    b.settle();

    assert!(b.sees("No transfers match this filter"));
    assert!(b.sees("Try another filter or show all transfers."));
    b.harness.get_by_role_and_label(egui::Role::Button, "Show all transfers").click();
    b.settle();
    assert_eq!(b.app().transfer_filter, TransferFilter::All);
    assert!(b.sees("sample-upload.bin"));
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
fn adding_an_account_opens_the_mock_only_phone_auth_flow() {
    let mut b = bench(WIDE, true, |app| app.go(Screen::Accounts));
    assert!(b.sees("Add account"));
    b.harness.get_by_label("Add account").click();
    b.settle();
    assert_eq!(b.app().screen, Screen::SignIn);
    assert!(b.sees("Phone sign-in is experimental and only mock-server tested."));
    assert!(b.sees("Send code"));
}

#[test]
fn engine_log_is_shown_apart_from_the_app_log() {
    let mut b = bench(WIDE, false, |app| app.go(Screen::Diagnostics));
    assert!(b.app().store.engine_log.data.as_ref().is_some_and(|lines| lines.len() == 2));
    assert!(b.app().store.log.iter().all(|(_, line)| !line.contains("sample engine line")));
}

#[test]
fn offline_is_announced_and_files_stay_visible() {
    // The smallest window also carries the preview banner, so only the top of the list fits.
    for (size, visible) in [([760.0, 480.0], "Sample folder"), (WIDE, "sample-photo.jpg")] {
        let mut b = bench(size, false, |_| {});
        assert!(!b.sees("You are offline"));
        b.app().store.apply(Msg::Network(false), 0);
        b.settle();
        assert!(b.sees("You are offline"));
        assert!(b.sees(visible), "{visible} at {size:?}");
        b.save(&format!("offline-Files-{}", size[0]));
    }
}

#[test]
fn a_temporary_link_is_copied_from_the_file_menu() {
    let mut b = bench(WIDE, false, |_| {});
    b.harness.query_all_by_label_contains("sample-photo.jpg").next().expect("row").click_secondary();
    b.settle();
    b.save("file-menu");
    b.harness.get_by_label("Copy temporary link").click();
    let mut copied = None;
    let end = Instant::now() + Duration::from_secs(5);
    while copied.is_none() && Instant::now() < end {
        b.harness.step();
        copied = b.harness.output().platform_output.commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        });
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(copied.as_deref(), Some("http://127.0.0.1:9/sample"));
    b.settle();
    assert!(b.sees("The link works only on this device"));
}

#[test]
fn several_trash_items_are_restored_together() {
    let mut b = bench(WIDE, false, |app| app.go(Screen::Trash));
    b.harness.get_by_role_and_label(egui::Role::CheckBox, "old-photo.jpg").click();
    b.settle();
    assert!(b.sees("1 selected"));
    b.harness.get_by_role_and_label(egui::Role::CheckBox, "old-sample.txt").click();
    b.settle();
    assert!(b.sees("2 selected"));
    b.save("trash-selection");
    b.harness.get_by_label("Delete permanently").click();
    b.settle();
    assert!(b.sees("This cannot be undone"));
    b.press(Shortcut::Close);
    b.harness.get_by_label("Restore").click();
    b.settle();
    assert!(b.sees("Restored: 2"));
    assert!(b.app().trash_chosen.is_empty());
}

#[test]
fn a_very_long_list_draws_only_the_visible_rows() {
    let mut b = bench(WIDE, false, |_| {});
    let sample = b.app().store.files.data.as_ref().and_then(|d| d.last()).cloned().expect("sample");
    let many = (0..10_000).map(|i| crate::model::Entry { id: format!("b{i}"), name: format!("bulk-{i:05}.jpg"), ..sample.clone() }).collect();
    b.app().store.files.data = Some(many);
    b.settle();
    let drawn = b.harness.query_all_by_label_contains("bulk-").count();
    assert!((5..60).contains(&drawn), "{drawn} rows");
}
