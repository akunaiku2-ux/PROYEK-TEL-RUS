//! Keyboard shortcuts of the main window.

use eframe::egui::{Key, KeyboardShortcut, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Search,
    Upload,
    NewFolder,
    SelectAll,
    Delete,
    Rename,
    Refresh,
    Close,
    Help,
}

pub struct Binding {
    pub action: Shortcut,
    pub keys: KeyboardShortcut,
    pub label: &'static str,
    /// Plain editing keys must reach a focused text field instead.
    pub yields_to_text: bool,
}

const fn bind(action: Shortcut, modifiers: Modifiers, key: Key, label: &'static str, yields_to_text: bool) -> Binding {
    Binding { action, keys: KeyboardShortcut::new(modifiers, key), label, yields_to_text }
}

const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Longer combinations come first because matching ignores extra Shift.
pub const BINDINGS: &[Binding] = &[
    bind(Shortcut::NewFolder, CTRL_SHIFT, Key::N, "short_new_folder", false),
    bind(Shortcut::Search, Modifiers::COMMAND, Key::F, "short_search", false),
    bind(Shortcut::Upload, Modifiers::COMMAND, Key::U, "short_upload", false),
    bind(Shortcut::SelectAll, Modifiers::COMMAND, Key::A, "short_select_all", true),
    bind(Shortcut::Delete, Modifiers::NONE, Key::Delete, "short_delete", true),
    bind(Shortcut::Rename, Modifiers::NONE, Key::F2, "short_rename", true),
    bind(Shortcut::Refresh, Modifiers::NONE, Key::F5, "short_refresh", false),
    bind(Shortcut::Close, Modifiers::NONE, Key::Escape, "short_close", true),
    bind(Shortcut::Help, Modifiers::NONE, Key::F1, "short_help", false),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_do_not_collide() {
        for (i, a) in BINDINGS.iter().enumerate() {
            for b in &BINDINGS[i + 1..] {
                assert_ne!(a.keys, b.keys, "{:?} and {:?}", a.action, b.action);
                assert_ne!(a.action, b.action);
            }
        }
    }

    #[test]
    fn editing_keys_yield_to_text_fields() {
        for binding in BINDINGS {
            let editing = matches!(binding.keys.logical_key, Key::A | Key::Delete | Key::F2 | Key::Escape);
            assert_eq!(binding.yields_to_text, editing, "{:?}", binding.action);
        }
    }
}
