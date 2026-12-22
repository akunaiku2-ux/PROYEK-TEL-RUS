#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    telrus_drive::cli::run(std::env::args().skip(1).collect())
}
