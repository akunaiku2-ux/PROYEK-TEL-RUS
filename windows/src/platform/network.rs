//! Reports when Windows gains or loses its network connection.
#![allow(unsafe_code)]

use std::thread;
use std::time::Duration;

use windows_sys::Win32::Networking::WinInet::InternetGetConnectedState;

const INTERVAL: Duration = Duration::from_secs(4);

/// Whether Windows has a network connection. This does not prove that Telegram can be reached.
pub fn connected() -> bool {
    let mut flags = 0;
    // SAFETY: the call writes one u32 to a live variable, and the reserved argument must be zero.
    unsafe { InternetGetConnectedState(&raw mut flags, 0) != 0 }
}

/// Calls `report` once at the start and then after every change.
pub fn watch(report: impl Fn(bool) + Send + 'static) {
    thread::spawn(move || {
        let mut last = None;
        loop {
            let online = connected();
            if last.replace(online) != Some(online) {
                report(online);
            }
            thread::sleep(INTERVAL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_state_is_reported_without_waiting_for_a_change() {
        let (tx, rx) = std::sync::mpsc::channel();
        watch(move |online| {
            let _ = tx.send(online);
        });
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_ok());
    }
}
