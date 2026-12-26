use super::*;
use drive_core::CacheCategory;

fn transfer(id: &str, state: TransferState) -> Transfer {
    Transfer { id: id.into(), source: TransferSource::Upload, name: id.into(), state, done: 10, total: Some(100), speed: 5, error: None }
}

fn with_transfers(list: Vec<Transfer>) -> Store {
    let mut store = Store::default();
    store.apply(Msg::Loaded { query: Query::Transfers, result: Ok(Data::Transfers(list)) }, 0);
    store
}

fn reply(store: &mut Store, command: Command, result: Result<Reply, UiError>, now: i64) -> Vec<Effect> {
    store.executing(&command);
    store.apply(Msg::Replied { command, result }, now)
}

fn event(event: EngineEvent) -> Msg {
    Msg::Notice(EngineNotice::Event(event))
}

fn entry(id: &str, kind: FileKind, size: u64) -> Entry {
    Entry {
        id: id.into(),
        name: id.into(),
        path: format!("/{id}"),
        kind,
        mime: String::new(),
        size,
        modified: 0,
        favorite: false,
        pinned: false,
        parts: 1,
        channel: String::new(),
        encrypted: false,
        sha256: None,
    }
}

#[test]
fn sign_in_moves_from_phone_to_code_to_password_to_done() {
    let mut s = Store::default();
    let phone = Command::StartPhone(Secret("+628123456789".into()));
    reply(&mut s, phone, Ok(Reply::CodeSent { phone_masked: "+62 *** 789".into(), resend_after: 60 }), 100);
    assert_eq!((s.auth.resend_in(100), s.auth.resend_in(159), s.auth.resend_in(500)), (60, 1, 0));

    reply(&mut s, Command::SubmitCode(Secret("00000".into())), Err(UiError::new(ErrorCode::AuthCode)), 110);
    assert!(matches!(s.auth.step, AuthStep::Code { .. }), "a wrong code keeps the step");
    assert_eq!(s.auth.error.as_ref().map(|e| e.code), Some(ErrorCode::AuthCode));

    reply(&mut s, Command::SubmitCode(Secret("12345".into())), Ok(Reply::PasswordNeeded), 111);
    assert_eq!(s.auth, Auth::at(AuthStep::Password));

    let effects = reply(&mut s, Command::SubmitPassword(Secret("pw".into())), Ok(Reply::SignedIn), 112);
    assert_eq!(s.auth.step, AuthStep::Done);
    assert!(effects.contains(&Effect::Query(Query::Accounts)));
}

#[test]
fn live_phone_auth_reduces_done_replies_and_engine_state_events() {
    let mut s = Store::default();
    let phone = "+628123456789";
    reply(&mut s, Command::SetApi { id: 1234, hash: Secret("a".repeat(32)) }, Ok(Reply::Done), 99);
    assert!(s.api_saved);

    reply(&mut s, Command::StartPhone(Secret(phone.into())), Ok(Reply::Done), 100);
    let AuthStep::Code { phone_masked, .. } = &s.auth.step else { panic!("code step") };
    assert!(!phone_masked.contains("8123456789"));
    assert!(phone_masked.ends_with("89"));

    s.apply(event(EngineEvent::AuthStateChanged { account_id: "local".into(), state: AuthState::AwaitingPassword }), 101);
    assert_eq!(s.auth.step, AuthStep::Password);
    reply(&mut s, Command::SubmitCode(Secret("12345".into())), Err(UiError::new(ErrorCode::AuthPassword)), 102);
    assert_eq!(s.auth.step, AuthStep::Password);
    assert!(s.auth.error.is_none(), "password-required is a transition, not an error to display");

    let effects = s.apply(event(EngineEvent::AuthStateChanged { account_id: "local".into(), state: AuthState::Authorized }), 103);
    assert_eq!(s.auth.step, AuthStep::Done);
    assert!(effects.contains(&Effect::Query(Query::Accounts)));
    assert!(effects.contains(&Effect::Query(Query::Channels)));
}

#[test]
fn expired_qr_is_not_shown_as_valid() {
    let mut s = Store::default();
    let qr = |expires_at| Ok(Reply::Qr { handle: "h".into(), url: "tg://login?token=x".into(), expires_at });
    reply(&mut s, Command::StartQr, qr(130), 100);
    assert!(!s.auth.qr_expired(129));
    assert!(s.auth.qr_expired(130));
    reply(&mut s, Command::StartQr, qr(200), 140);
    reply(&mut s, Command::PollQr("h".into()), Err(UiError::new(ErrorCode::AuthQr)), 150);
    assert!(s.auth.qr_expired(150));
}

#[test]
fn flood_wait_during_sign_in_sets_a_countdown() {
    let mut s = Store::default();
    let error = UiError { retry_after: Some(30), ..UiError::new(ErrorCode::FloodWait) };
    reply(&mut s, Command::StartPhone(Secret::default()), Err(error), 100);
    assert_eq!(s.auth.retry_at, Some(130));
}

#[test]
fn progress_and_terminal_events() {
    let mut s = with_transfers(vec![transfer("a", TransferState::Running)]);
    let progress = |done| event(EngineEvent::TransferProgress { transfer_id: "a".into(), transferred_bytes: done, total_bytes: 100, bytes_per_sec: 9 });
    s.apply(progress(50), 1);
    assert_eq!(s.transfers.data.as_ref().expect("data")[0].done, 50);
    s.apply(event(EngineEvent::TransferCompleted { transfer_id: "a".into(), file_id: "f".into() }), 2);
    s.apply(progress(60), 3);
    let t = &s.transfers.data.as_ref().expect("data")[0];
    assert_eq!((t.state, t.done, t.speed), (TransferState::Completed, 100, 0));
    assert_eq!(s.active_transfers(), 0);
}

#[test]
fn unknown_transfer_triggers_a_query() {
    let mut s = with_transfers(vec![]);
    let effects = s.apply(event(EngineEvent::TransferPaused { transfer_id: "x".into() }), 1);
    assert_eq!(effects, ask(Query::Transfers));
}

#[test]
fn missed_events_mark_running_work_as_unknown() {
    let mut s = with_transfers(vec![transfer("a", TransferState::Running), transfer("b", TransferState::Completed)]);
    let effects = s.apply(Msg::Notice(EngineNotice::Missed), 1);
    let list = s.transfers.data.as_ref().expect("data");
    assert_eq!((list[0].state, list[1].state), (TransferState::Unknown, TransferState::Completed));
    assert!(effects.contains(&Effect::Query(Query::Transfers)));
}

#[test]
fn a_failed_command_changes_nothing_but_reports() {
    let mut s = with_transfers(vec![transfer("a", TransferState::Running)]);
    let before = s.transfers.clone();
    let effects = reply(&mut s, Command::Pause("a".into()), Err(UiError::new(ErrorCode::Network)), 5);
    assert!(effects.is_empty());
    assert_eq!(s.transfers, before);
    assert_eq!(s.toasts[0].key, "error_network");
    assert!(!s.is_busy("pause_transfer"));
}

#[test]
fn late_folder_answers_are_dropped() {
    let mut s = Store { path: vec![("2".into(), "Two".into())], ..Store::default() };
    let answer = |id: &str, list| Msg::Loaded { query: Query::Folder(Some(id.into())), result: Ok(Data::Entries(list)) };
    s.apply(answer("1", vec![entry("x", FileKind::Other, 1)]), 0);
    assert!(s.files.data.is_none());
    s.apply(answer("2", vec![]), 0);
    assert_eq!(s.files.data, Some(vec![]));
}

#[test]
fn a_failed_reload_keeps_old_data() {
    let mut s = with_transfers(vec![transfer("a", TransferState::Paused)]);
    s.apply(Msg::Loaded { query: Query::Transfers, result: Err(UiError::new(ErrorCode::Network)) }, 0);
    assert!(s.transfers.data.is_some() && s.transfers.error.is_some());
}

#[test]
fn cache_result_uses_the_engine_figure() {
    let mut s = Store::default();
    s.apply(event(EngineEvent::CacheCleared { category: CacheCategory::Previews, freed_bytes: 2048 }), 0);
    assert_eq!(s.toasts[0].arg, Some(Arg::Bytes(2048)));
}

#[test]
fn log_holds_codes_but_no_input() {
    let mut s = Store::default();
    let token = Secret("123456:very-secret-token".into());
    reply(&mut s, Command::AddBot { channel: "c".into(), token }, Err(UiError::new(ErrorCode::Rpc)), 5);
    assert_eq!(s.log[0].1, "add_bot_to_channel -> Rpc");
}

#[test]
fn bot_cooldown() {
    let mut bot = Bot { id: "1".into(), username: Some("b".into()), state: BotState::Healthy, wait_until: Some(100), interval_ms: 50, burst: 5 };
    assert_eq!(bot_wait(&bot, 70), Some(30));
    assert_eq!(bot_wait(&bot, 100), None);
    bot.state = BotState::Revoked;
    assert_eq!(bot_wait(&bot, 70), None);
}

#[test]
fn arranging_keeps_folders_first() {
    let list = vec![entry("b.zip", FileKind::Archive, 9), entry("Zeta", FileKind::Folder, 0), entry("A.png", FileKind::Image, 5)];
    let names = |f, k, d| arrange(&list, f, k, d).iter().map(|e| e.name.as_str()).collect::<Vec<_>>();
    assert_eq!(names(FileFilter::All, SortKey::Name, false), ["Zeta", "A.png", "b.zip"]);
    assert_eq!(names(FileFilter::All, SortKey::Size, true), ["Zeta", "b.zip", "A.png"]);
    assert_eq!(names(FileFilter::Images, SortKey::Name, false), ["A.png"]);
    assert!(names(FileFilter::Favorites, SortKey::Name, false).is_empty());
}

#[test]
fn transfer_filters_split_by_source() {
    let mut t = transfer("a", TransferState::Running);
    t.source = TransferSource::Torrent;
    assert!(TransferFilter::Torrents.matches(&t) && TransferFilter::All.matches(&t));
    assert!(!TransferFilter::Uploads.matches(&t) && !TransferFilter::Links.matches(&t));
}

#[test]
fn selection_follows_explorer_rules() {
    let order = ["a", "b", "c", "d"];
    let mut s = Selection::default();
    s.click("b", &order, false, false);
    s.click("d", &order, false, true);
    assert_eq!(s.ids(), ["b", "c", "d"]);
    s.click("c", &order, true, false);
    assert_eq!(s.ids(), ["b", "d"]);
    s.context("d");
    assert_eq!(s.len(), 2);
    s.context("a");
    assert_eq!(s.ids(), ["a"]);
    s.select_all(&order);
    s.retain(&["a", "c"]);
    assert_eq!(s.ids(), ["a", "c"]);
    s.clear();
    assert!(s.is_empty());
}

#[test]
fn going_offline_keeps_data_and_coming_back_reads_it_again() {
    let mut s = with_transfers(vec![transfer("a", TransferState::Running)]);
    assert!(s.apply(Msg::Network(true), 0).is_empty(), "the first report is not a reconnect");
    assert!(s.apply(Msg::Network(false), 1).is_empty());
    assert!(s.disconnected);
    assert_eq!(s.transfers.data.as_ref().map(Vec::len), Some(1));
    let effects = s.apply(Msg::Network(true), 2);
    assert!(!s.disconnected);
    assert_eq!(effects, [Effect::Query(Query::Transfers), Effect::Query(Query::Folder(None))]);
}
