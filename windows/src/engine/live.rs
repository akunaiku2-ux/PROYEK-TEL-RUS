//! Production gateway over `drive-core`.
//!
//! This UI gateway exposes lifecycle, self-check, local channel settings, bot rate limits, and the
//! core phone/code/2FA login path. QR, resend, cancel, and other Telegram actions remain unavailable
//! through this adapter and are reported as not provided; no result is invented here.

use std::sync::{Arc, Mutex, PoisonError};

use drive_core::{DriveConfig, DriveEngine, EngineEvent, ErrorCode, MasterKeyProvider, SelfCheckReport};
use tokio::sync::broadcast::{Receiver, error::RecvError};

use super::{EngineNotice, Gateway};
use crate::model::{Bot, BotState, Channel, Command, Data, Query, Reply, UiError, func};
use crate::portable::DataPaths;

pub struct LiveGateway {
    engine: Arc<DriveEngine>,
    runtime: tokio::runtime::Runtime,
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
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|_| UiError::new(ErrorCode::Internal))?;
        let engine = runtime.block_on(DriveEngine::initialize(config))?;
        let events = Mutex::new(engine.subscribe_events());
        Ok(Self { engine, runtime, events })
    }
}

impl Gateway for LiveGateway {
    fn provides(&self, function: &str) -> bool {
        matches!(
            function,
            func::SET_API
                | func::START_PHONE
                | func::SUBMIT_CODE
                | func::SUBMIT_PASSWORD
                | func::CREATE_CHANNEL
                | func::SET_PRIMARY
                | func::SET_ROLLOVER
                | func::SET_BOT_RATE
                | "list_channels"
                | "list_bots"
        )
    }

    fn query(&self, query: &Query) -> Result<Data, UiError> {
        match query {
            Query::Channels => {
                let channels = self.engine.list_channels().map_err(UiError::from)?;
                let channels = channels
                    .into_iter()
                    .map(|channel| {
                        let rollover =
                            if channel.rollover_enabled { Some(u8::try_from(channel.rollover_threshold_pct).map_err(|_| UiError::new(ErrorCode::Internal))?) } else { None };
                        Ok(Channel {
                            id: channel.channel_id,
                            title: channel.title,
                            primary: channel.is_primary,
                            used_bytes: channel.used_bytes,
                            capacity_bytes: Some(channel.capacity_bytes),
                            rollover,
                            last_sync: None,
                        })
                    })
                    .collect::<Result<Vec<_>, UiError>>()?;
                Ok(Data::Channels(channels))
            }
            Query::Bots => {
                let bots = self.engine.list_bots().map_err(UiError::from)?;
                let bots = bots
                    .into_iter()
                    .map(|bot| {
                        let state = match bot.state.as_str() {
                            "active" => BotState::Healthy,
                            "revoked" | "banned" => BotState::Revoked,
                            "retired" => BotState::Removing,
                            "pending" | "registering" | "cooldown" | "flood_wait" | "degraded" | "not_admin" | "demoted" | "offline" | "disabled" => BotState::Cold,
                            _ => return Err(UiError::new(ErrorCode::Internal)),
                        };
                        let wait_until = match bot.cooldown_until_ms {
                            0 | u64::MAX => None,
                            millis => i64::try_from(millis / 1000).ok(),
                        };
                        Ok(Bot { id: bot.bot_id, username: bot.username, state, wait_until, interval_ms: bot.rate_interval_ms, burst: bot.rate_burst })
                    })
                    .collect::<Result<Vec<_>, UiError>>()?;
                Ok(Data::Bots(bots))
            }
            _ => Err(UiError::not_provided(query.function())),
        }
    }

    fn execute(&self, command: Command) -> Result<Reply, UiError> {
        match command {
            Command::SetApi { id, hash } => self.engine.set_api_credentials(id, hash.0.clone()).map(|_| Reply::Done).map_err(UiError::from),
            Command::StartPhone(phone) => self.runtime.block_on(self.engine.start_phone_login(phone.0.clone())).map(|_| Reply::Done).map_err(UiError::from),
            Command::SubmitCode(code) => self.runtime.block_on(self.engine.submit_login_code(code.0.clone())).map(|_| Reply::Done).map_err(UiError::from),
            Command::SubmitPassword(password) => self.runtime.block_on(self.engine.submit_2fa_password(password.0.clone())).map(|_| Reply::Done).map_err(UiError::from),
            Command::CreateChannel { title, about } => self.engine.create_storage_channel(title, about).map(|_| Reply::Done).map_err(UiError::from),
            Command::SetPrimary(channel_id) => self.engine.set_primary_channel(channel_id).map(|()| Reply::Done).map_err(UiError::from),
            Command::SetRollover { channel, enabled, percent } => {
                self.engine.update_channel_rollover(channel, enabled, u32::from(percent)).map(|()| Reply::Done).map_err(UiError::from)
            }
            Command::SetBotRate { bot, interval_ms, burst } => self.engine.update_bot_rate_limit(bot, interval_ms, burst).map(|()| Reply::Done).map_err(UiError::from),
            other => Err(UiError::not_provided(other.function())),
        }
    }

    fn self_check(&self) -> Result<SelfCheckReport, UiError> {
        Ok(self.runtime.block_on(self.engine.self_check())?)
    }

    fn next_event(&self) -> Option<EngineNotice> {
        let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        match self.runtime.block_on(events.recv()) {
            Ok(event) => Some(EngineNotice::Event(event)),
            Err(RecvError::Lagged(_)) => Some(EngineNotice::Missed),
            Err(RecvError::Closed) => None,
        }
    }

    fn shutdown(&self) {
        self.runtime.block_on(self.engine.shutdown());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gateway(dir: &std::path::Path) -> LiveGateway {
        let paths = DataPaths { root: dir.join("data"), cache: dir.join("cache"), portable: true };
        LiveGateway::open(config(&paths, "test-pc".into())).expect("engine")
    }

    #[test]
    fn self_check_reports_database_state_and_missing_transport_truthfully() {
        let dir = tempfile::tempdir().expect("tempdir");
        let report = gateway(dir.path()).self_check().expect("report");
        assert!(report.data_dir_writable && report.cache_dir_writable);
        let database = report.components.iter().find(|component| component.name == "database").expect("database status");
        assert_eq!(database.status, if report.db_open { "ok" } else { "error" });
        assert!(report.components.iter().any(|component| { component.name == "mtproto" && component.status == "error" }));
    }

    #[test]
    fn live_gateway_round_trips_local_channel_settings() {
        let dir = tempfile::tempdir().expect("tempdir");
        let live = gateway(dir.path());
        assert!(live.provides("list_channels"));
        assert!(live.provides(func::CREATE_CHANNEL));
        assert!(!live.provides(func::SYNC_CHANNEL));
        assert_eq!(live.query(&Query::Channels).expect("empty channels"), Data::Channels(vec![]));

        live.execute(Command::CreateChannel { title: "First".into(), about: "local".into() }).expect("create first");
        live.execute(Command::CreateChannel { title: "Second".into(), about: String::new() }).expect("create second");
        let Data::Channels(channels) = live.query(&Query::Channels).expect("channels") else { panic!("channel data") };
        assert_eq!(channels.len(), 2);
        let second = channels.iter().find(|channel| channel.title == "Second").expect("second channel");
        live.execute(Command::SetPrimary(second.id.clone())).expect("set primary");
        live.execute(Command::SetRollover { channel: second.id.clone(), enabled: true, percent: 75 }).expect("set rollover");

        let Data::Channels(channels) = live.query(&Query::Channels).expect("updated channels") else { panic!("channel data") };
        let second = channels.iter().find(|channel| channel.title == "Second").expect("second channel");
        assert!(second.primary);
        assert_eq!(second.rollover, Some(75));
        assert!(second.capacity_bytes.is_some());
        assert_eq!(second.last_sync, None);
    }

    #[test]
    fn live_gateway_reads_bot_dto_and_updates_rate_limit() {
        let dir = tempfile::tempdir().expect("tempdir");
        let live = gateway(dir.path());
        live.engine.bot_add("123456".into(), "balanced".into()).expect("add test worker");
        let Data::Bots(bots) = live.query(&Query::Bots).expect("bot list") else { panic!("bot data") };
        let bot = bots.into_iter().next().expect("bot");
        assert_eq!(bot.id, "123456");
        assert_eq!(bot.username, None);
        assert_eq!(bot.state, BotState::Cold);
        assert!(live.provides(func::SET_BOT_RATE));
        live.execute(Command::SetBotRate { bot: bot.id.clone(), interval_ms: 125, burst: 9 }).expect("rate limit");
        let Data::Bots(bots) = live.query(&Query::Bots).expect("updated bot list") else { panic!("bot data") };
        assert_eq!(bots[0].interval_ms, 125);
        assert_eq!(bots[0].burst, 9);
    }

    #[test]
    fn missing_functions_are_reported_and_never_faked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let live = gateway(dir.path());
        assert!(!live.is_preview());
        assert!(live.provides(func::SET_API));
        assert!(live.provides(func::START_PHONE));
        assert!(live.provides(func::SUBMIT_CODE));
        assert!(live.provides(func::SUBMIT_PASSWORD));
        assert!(!live.provides(func::RESEND_CODE));
        assert!(!live.provides(func::START_QR));
        assert!(!live.provides(func::CANCEL_AUTH));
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
