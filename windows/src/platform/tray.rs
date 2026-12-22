//! Tray icon with Open, Pause all, Resume all and Exit.

use std::sync::Arc;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::engine::Msg;
use crate::state::i18n::Lang;

const ICON: &[u8] = include_bytes!("../../assets/app-32.rgba");

pub struct Tray {
    icon: TrayIcon,
    open: MenuItem,
    pause: MenuItem,
    resume: MenuItem,
    exit: MenuItem,
    shown: Option<Status>,
}

/// What the menu shows. Items are enabled only when the action would do something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub active: usize,
    pub can_pause: bool,
    pub can_resume: bool,
    pub lang: Lang,
}

impl Tray {
    pub fn new(send: impl Fn(Msg) + Send + Sync + Clone + 'static) -> Option<Self> {
        let item = || MenuItem::new("", true, None);
        let (open, pause, resume, exit) = (item(), item(), item(), item());
        let menu = Menu::new();
        menu.append_items(&[&open, &PredefinedMenuItem::separator(), &pause, &resume, &PredefinedMenuItem::separator(), &exit]).ok()?;
        let image = Icon::from_rgba(ICON.to_vec(), 32, 32).ok()?;
        let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_icon(image).build().ok()?;

        let ids = [(open.id().clone(), Msg::TrayOpen), (pause.id().clone(), Msg::TrayPauseAll), (resume.id().clone(), Msg::TrayResumeAll), (exit.id().clone(), Msg::TrayExit)];
        let on_menu = send.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some((_, msg)) = ids.iter().find(|(id, _)| *id == event.id) {
                on_menu(msg.clone());
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                send(Msg::TrayOpen);
            }
        }));
        Some(Self { icon, open, pause, resume, exit, shown: None })
    }

    pub fn update(&mut self, status: Status) {
        if self.shown == Some(status) {
            return;
        }
        self.shown = Some(status);
        let lang = status.lang;
        self.open.set_text(lang.t("desk_tray_open"));
        self.pause.set_text(lang.t("transfer_pause_all"));
        self.resume.set_text(lang.t("transfer_resume_all"));
        self.exit.set_text(lang.t("desk_tray_exit"));
        self.pause.set_enabled(status.can_pause);
        self.resume.set_enabled(status.can_resume);
        let state = lang.tf("desk_status_active", &[&status.active.to_string()]);
        let _ = self.icon.set_tooltip(Some(format!("{}\n{state}", crate::APP_NAME)));
    }
}
