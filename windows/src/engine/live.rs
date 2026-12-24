//! Production gateway over `drive-core`.
//!
//! `drive-core` 0.1.0 implements lifecycle, events and the self-check. Every other contract
//! method is documented but absent from the crate, so it is reported as not provided. No
//! result is invented here.

use std::sync::{Arc, Mutex, PoisonError};

use drive_core::{DriveConfig, DriveEngine, EngineEvent, MasterKeyProvider, SelfCheckReport};
use tokio::sync::broadcast::{Receiver, error::RecvError};

use super::{EngineNotice, Gateway};
use crate::model::{Command, Data, Query, Reply, UiError};
use crate::portable::DataPaths;

pub struct LiveGateway {
    engine: Arc<DriveEngine>,
    events: Mutex<Receiver<EngineEvent>>,
}

pub fn config(paths: &DataPaths, device_name: String) -> DriveConfig {
    DriveConfig {
        data_dir: paths.root.join("accounts"),
        cache_dir: paths.cache.clone(),
        device_name,
        app_version: crate::APP_VERSION.to_string(),
        is_portable: paths.portable,
        // The Rust API has no way to hand over a DPAPI key yet, so the engine manages its own.
        master_key_provider: MasterKeyProvider::Internal,
    }
}

impl LiveGateway {
    pub fn open(config: DriveConfig) -> Result<Self, UiError> {
        let engine = pollster::block_on(DriveEngine::initialize(config))?;
        let events = Mutex::new(engine.subscribe_events());
        Ok(Self { engine, events })
    }
}

impl Gateway for LiveGateway {
    fn provides(&self, _function: &str) -> bool {
        false
    }

    fn query(&self, query: &Query) -> Result<Data, UiError> {
        Err(UiError::not_provided(query.function()))
    }

    fn execute(&self, command: Command) -> Result<Reply, UiError> {
        Err(UiError::not_provided(command.function()))
    }

    fn self_check(&self) -> Result<SelfCheckReport, UiError> {
        Ok(pollster::block_on(self.engine.self_check())?)
    }

    fn next_event(&self) -> Option<EngineNotice> {
        let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        match pollster::block_on(events.recv()) {
            Ok(event) => Some(EngineNotice::Event(event)),
            Err(RecvError::Lagged(_)) => Some(EngineNotice::Missed),
            Err(RecvError::Closed) => None,
        }
    }

    fn shutdown(&self) {
        pollster::block_on(self.engine.shutdown());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drive_core::ErrorCode;

    fn gateway(dir: &std::path::Path) -> LiveGateway {
        let paths = DataPaths { root: dir.join("data"), cache: dir.join("cache"), portable: true };
        LiveGateway::open(config(&paths, "test-pc".into())).expect("engine")
    }

    #[test]
    fn self_check_reports_database_state_and_missing_transport_truthfully() {
        let dir = tempfile::tempdir().expect("tempdir");
        let report = gateway(dir.path()).self_check().expect("report");
        assert!(report.data_dir_writable && report.cache_dir_writable);
        let database = report
            .components
            .iter()
            .find(|component| component.name == "database")
            .expect("database status");
        assert_eq!(database.status, if report.db_open { "ok" } else { "not_wired" });
        assert!(report.components.iter().any(|component| {
            component.name == "mtproto" && component.status == "not_wired"
        }));
    }

    #[test]
    fn missing_functions_are_reported_and_never_faked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let live = gateway(dir.path());
        assert!(!live.is_preview());
        let error = live.query(&Query::Folder(None)).expect_err("must fail");
        assert_eq!(error.code, ErrorCode::NotImplemented);
        assert_eq!(error.function, Some("list_folder"));
        assert!(live.execute(Command::PauseAll).is_err());
    }

    #[test]
    fn events_end_after_shutdown() {
        let dir = tempfile::tempdir().expect("tempdir");
        let live = gateway(dir.path());
        live.shutdown();
        assert_eq!(live.next_event(), Some(EngineNotice::Event(EngineEvent::EngineShutdown)));
        assert_eq!(live.next_event(), None);
    }
}
