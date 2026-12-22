//! One running program per Windows user and data folder.
//!
//! A named mutex decides who is first. Windows releases it when the owner ends, also after a
//! crash. Later starts hand their arguments to the first one through a local named pipe.
#![allow(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
use windows_sys::Win32::System::Threading::CreateMutexW;

use super::system::wide;
use crate::state::validate::incoming_argument;

const MAGIC: &str = "telrus-drive/1";
const MAX_MESSAGE: u64 = 64 * 1024;
const MAX_ITEMS: usize = 64;

pub enum Role {
    /// Keep the guard for the lifetime of the program.
    First(Guard),
    Second,
}

pub struct Guard {
    _mutex: OwnedHandle,
}

/// Names differ per user and data folder, so a portable copy can run next to an installed one.
pub fn instance_name(data_root: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    std::env::var("USERNAME").unwrap_or_default().hash(&mut hasher);
    data_root.to_string_lossy().to_lowercase().hash(&mut hasher);
    format!("TelRusDrive-{:016x}", hasher.finish())
}

pub fn claim(name: &str) -> std::io::Result<Role> {
    let name = wide(&format!("Local\\{name}"));
    // SAFETY: the name is null-terminated. The returned handle is owned by us.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let mutex = OwnedHandle::from_raw_handle(handle.cast());
        Ok(if exists { Role::Second } else { Role::First(Guard { _mutex: mutex }) })
    }
}

pub fn encode(items: &[String]) -> String {
    let mut message = format!("{MAGIC}\n");
    for item in items.iter().take(MAX_ITEMS).filter(|i| !i.contains(['\n', '\r', '\0'])) {
        message.push_str(item);
        message.push('\n');
    }
    message
}

/// Accepts only known formats: existing files and valid magnet links.
pub fn decode(message: &str) -> Option<Vec<String>> {
    let mut lines = message.lines();
    if lines.next() != Some(MAGIC) {
        return None;
    }
    Some(lines.take(MAX_ITEMS).filter(|l| incoming_argument(l).is_some()).map(str::to_string).collect())
}

/// Sends arguments to the first instance. It may still be starting, so this retries.
pub fn forward(name: &str, items: &[String]) -> bool {
    let path = format!(r"\\.\pipe\{name}");
    for _ in 0..25 {
        if let Ok(mut pipe) = OpenOptions::new().write(true).open(&path) {
            return pipe.write_all(encode(items).as_bytes()).is_ok();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

/// Waits for one client and reads its whole message.
fn receive(path: &[u16]) -> Option<Vec<u8>> {
    // SAFETY: the name is null-terminated. The default security descriptor lets only the
    // current user, administrators and the system write. The handle moves into `File`.
    let pipe = unsafe {
        let handle = CreateNamedPipeW(
            path.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            4096,
            0,
            std::ptr::null(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let connected = ConnectNamedPipe(handle, std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED;
        let file = File::from_raw_handle(handle.cast());
        connected.then_some(file)?
    };
    let mut bytes = Vec::new();
    // A broken pipe marks the end of the message.
    let _ = pipe.take(MAX_MESSAGE).read_to_end(&mut bytes);
    Some(bytes)
}

/// Receives messages until the process ends or `deliver` returns false.
pub fn listen(name: &str, deliver: impl Fn(Vec<String>) -> bool + Send + 'static) {
    let path = wide(&format!(r"\\.\pipe\{name}"));
    std::thread::spawn(move || {
        loop {
            let Some(bytes) = receive(&path) else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            if let Some(items) = std::str::from_utf8(&bytes).ok().and_then(decode)
                && !deliver(items)
            {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(tag: &str) -> String {
        format!("TelRusDrive-test-{tag}-{}", std::process::id())
    }

    #[test]
    fn second_claim_sees_the_first_until_it_ends() {
        let name = unique("mutex");
        let first = claim(&name).expect("claim");
        assert!(matches!(first, Role::First(_)));
        assert!(matches!(claim(&name).expect("claim"), Role::Second));
        drop(first);
        assert!(matches!(claim(&name).expect("claim"), Role::First(_)));
    }

    #[test]
    fn messages_are_validated() {
        let magnet = format!("magnet:?xt=urn:btih:{}", "c".repeat(40));
        assert_eq!(decode(&encode(std::slice::from_ref(&magnet))), Some(vec![magnet]));
        assert_eq!(decode("something else\nC:\\x"), None);
        assert_eq!(decode(&encode(&["--flag".into(), "C:\\does\\not\\exist".into()])), Some(vec![]));
        assert_eq!(encode(&["a\nb".into()]), format!("{MAGIC}\n"));
    }

    #[test]
    fn a_message_reaches_the_first_instance() {
        let name = unique("pipe");
        let (tx, rx) = std::sync::mpsc::channel();
        listen(&name, move |items| {
            let _ = tx.send(items);
            false
        });
        let magnet = format!("magnet:?xt=urn:btih:{}", "d".repeat(40));
        assert!(forward(&name, std::slice::from_ref(&magnet)));
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).expect("message"), vec![magnet]);
    }

    #[test]
    fn name_depends_on_the_data_folder() {
        assert_ne!(instance_name(Path::new("C:\\a")), instance_name(Path::new("C:\\b")));
        assert_eq!(instance_name(Path::new("C:\\A")), instance_name(Path::new("C:\\a")));
    }
}
