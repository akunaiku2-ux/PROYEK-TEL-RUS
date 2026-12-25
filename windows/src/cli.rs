//! Command line: `--version`, `--self-check`, files and magnet links.

use std::io::Write;
use std::process::ExitCode;

use crate::engine::{Gateway, live};
use crate::platform::{single_instance, system};
use crate::portable::{self, DataPaths};
use crate::{APP_NAME, APP_VERSION};

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Version,
    SelfCheck,
    Run(Vec<String>),
    Unknown(String),
}

pub fn parse(args: &[String]) -> Action {
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => Action::Version,
        Some("--self-check") => Action::SelfCheck,
        _ => match args.iter().find(|a| a.starts_with('-')) {
            Some(flag) => Action::Unknown(flag.clone()),
            None => Action::Run(args.to_vec()),
        },
    }
}

fn print(text: &str) {
    // The parent console may be closed, which is not an error for the program.
    let _ = writeln!(std::io::stdout(), "{text}");
}

pub fn run(args: Vec<String>) -> ExitCode {
    match parse(&args) {
        Action::Version => {
            system::attach_console();
            print(&format!("{APP_NAME} {APP_VERSION} (engine {})", drive_core::CORE_VERSION));
            ExitCode::SUCCESS
        }
        Action::SelfCheck => {
            system::attach_console();
            let (ok, report) = self_check();
            print(&report);
            if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Action::Unknown(flag) => {
            system::attach_console();
            print(&format!("Unknown option: {flag}\nOptions: --version, --self-check"));
            ExitCode::from(2)
        }
        Action::Run(items) => start(items),
    }
}

/// Checks the program and the engine in a temporary folder, so user data stays untouched.
///
/// A pass means the engine starts and can write files. Components the engine reports as
/// `error` remain visible in the report and are not described as healthy.
pub fn self_check() -> (bool, String) {
    let mut ok = true;
    let mut lines = vec![format!("{APP_NAME} {APP_VERSION} self-check"), format!("engine version: {}", drive_core::CORE_VERSION)];
    match portable::detect() {
        Ok(paths) => lines.push(format!("data location: {} ({})", paths.root.display(), if paths.portable { "portable" } else { "profile" })),
        Err(error) => {
            ok = false;
            lines.push(format!("data location: FAILED ({error})"));
        }
    }
    let temp = std::env::temp_dir().join(format!("telrus-self-check-{}", std::process::id()));
    let paths = DataPaths { root: temp.join("data"), cache: temp.join("cache"), portable: true };
    let checked = live::LiveGateway::open(live::config(&paths, system::device_name())).and_then(|gateway| {
        let report = gateway.self_check();
        gateway.shutdown();
        report
    });
    match checked {
        Ok(report) => {
            ok &= report.ok;
            lines.push(format!("engine start: ok, schema {}", report.schema_version));
            lines.extend(report.components.iter().map(|part| format!("  {}: {}", part.name, part.status)));
            let unavailable = report.components.iter().filter(|c| c.status == "error").count();
            if unavailable > 0 {
                lines.push(format!("note: {unavailable} engine components report errors or are unavailable in this version"));
            }
        }
        Err(error) => {
            ok = false;
            lines.push(format!("engine start: FAILED ({:?})", error.code));
        }
    }
    let _ = std::fs::remove_dir_all(&temp);
    lines.push(format!("result: {}", if ok { "passed" } else { "FAILED" }));
    (ok, lines.join("\n"))
}

fn start(items: Vec<String>) -> ExitCode {
    let fail = |text: String| {
        system::error_box(APP_NAME, &text);
        ExitCode::FAILURE
    };
    let paths = match portable::detect().and_then(|p| p.prepare().map(|()| p)) {
        Ok(paths) => paths,
        Err(error) => return fail(format!("The data folder cannot be used.\nFolder data tidak dapat digunakan.\n\n{error}")),
    };
    let name = single_instance::instance_name(&paths.root);
    let guard = match single_instance::claim(&name) {
        Ok(single_instance::Role::First(guard)) => guard,
        Ok(single_instance::Role::Second) if single_instance::forward(&name, &items) => return ExitCode::SUCCESS,
        Ok(single_instance::Role::Second) => return fail("TelRus Drive is already running but does not respond.\nTelRus Drive sudah berjalan tetapi tidak merespons.".into()),
        Err(error) => return fail(error.to_string()),
    };
    let result = crate::ui::run(paths, &name, items);
    drop(guard);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(format!("The window could not be opened.\nJendela tidak dapat dibuka.\n\n{error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn options_are_recognized() {
        assert_eq!(parse(&args(&["--version"])), Action::Version);
        assert_eq!(parse(&args(&["--self-check"])), Action::SelfCheck);
        assert_eq!(parse(&args(&["--nope"])), Action::Unknown("--nope".into()));
        assert_eq!(parse(&args(&["C:\\a.torrent"])), Action::Run(args(&["C:\\a.torrent"])));
        assert_eq!(parse(&[]), Action::Run(vec![]));
    }

    #[test]
    fn self_check_passes_and_reports_unavailable_transport() {
        let (ok, report) = self_check();
        assert!(ok, "{report}");
        assert!(
            report.lines().any(|line| {
                let line = line.trim_start();
                line.starts_with("database: ok") || line.starts_with("database: error")
            }),
            "{report}"
        );
        assert!(report.contains("mtproto: error"), "{report}");
        assert!(report.contains("result: passed"));
    }
}
