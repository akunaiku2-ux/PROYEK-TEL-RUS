//! Small Win32 queries: locale, local time, computer name and console output.
#![allow(unsafe_code)]

use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};

use crate::state::format::Local;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Seconds since 1970.
pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// Windows locale name such as `id-ID`.
pub fn locale() -> String {
    let mut buffer = [0_u16; 85];
    // SAFETY: the buffer is valid for the length that is passed.
    let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), 85) };
    let end = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(&buffer[..end])
}

pub fn device_name() -> String {
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let name: String = name.trim().chars().take(128).collect();
    if name.is_empty() { "Windows PC".into() } else { name }
}

/// Converts Unix seconds to local time, honoring the rules valid on that date.
pub fn local_time(unix: i64) -> Option<Local> {
    let ticks = u64::try_from(unix.checked_add(11_644_473_600)?.checked_mul(10_000_000)?).ok()?;
    let file = FILETIME { dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let blank = SYSTEMTIME { wYear: 0, wMonth: 0, wDayOfWeek: 0, wDay: 0, wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0 };
    let (mut utc, mut local) = (blank, blank);
    // SAFETY: all pointers refer to live values of the right type.
    let ok = unsafe { FileTimeToSystemTime(&file, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0 };
    ok.then_some(Local { year: local.wYear, month: local.wMonth, day: local.wDay, hour: local.wHour, minute: local.wMinute })
}

/// Whether Windows is set to show animations.
pub fn animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    // SAFETY: this query writes one BOOL.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0) };
    ok == 0 || enabled != 0
}

/// Lets a windowed program print to the terminal that started it.
pub fn attach_console() {
    // SAFETY: no pointers. Failure means there is no parent console, which is fine.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

pub fn error_box(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings are null-terminated and outlive the call.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time_is_within_a_day_of_utc() {
        // 2026-12-22 12:00 UTC.
        let local = local_time(1_797_940_800).expect("time");
        assert_eq!((local.year, local.month), (2026, 12));
        assert!((21..=23).contains(&local.day), "{local:?}");
        assert_eq!(local_time(i64::MAX), None);
    }

    #[test]
    fn names_are_clean() {
        assert!(!locale().contains('\0'));
        assert!(!device_name().is_empty());
    }
}
