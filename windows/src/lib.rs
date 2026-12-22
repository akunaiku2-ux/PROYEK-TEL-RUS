//! TelRus Drive for Windows: desktop interface on top of `drive-core`.

#[cfg(not(windows))]
compile_error!("telrus-drive-windows targets Windows only");

pub mod cli;
pub mod engine;
pub mod model;
pub mod platform;
pub mod portable;
pub mod state;
pub mod theme;
pub mod ui;

pub const APP_NAME: &str = "TelRus Drive";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
