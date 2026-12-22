//! Boundary between the interface and `drive-core`.
//!
//! Calls run on worker threads. Results come back as [`Msg`] values that the reducer in
//! `state::app_state` applies on the UI thread.

pub mod live;
#[cfg(any(test, all(feature = "preview", debug_assertions)))]
pub mod preview;

#[cfg(all(feature = "preview", not(debug_assertions)))]
compile_error!("the preview adapter must not be part of a release build");

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use drive_core::{EngineEvent, SelfCheckReport};

use crate::model::{Command, Data, Query, Reply, UiError};

pub trait Gateway: Send + Sync {
    /// Whether this engine build provides the named contract method.
    fn provides(&self, function: &str) -> bool;
    fn query(&self, query: &Query) -> Result<Data, UiError>;
    fn execute(&self, command: Command) -> Result<Reply, UiError>;
    fn self_check(&self) -> Result<SelfCheckReport, UiError>;
    /// Blocks until the next event. `None` once the engine is shut down.
    fn next_event(&self) -> Option<EngineNotice>;
    fn shutdown(&self);
    fn is_preview(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineNotice {
    Event(EngineEvent),
    /// Events were dropped, state must be queried again.
    Missed,
}

/// Input for the reducer.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Loaded {
        query: Query,
        result: Result<Data, UiError>,
    },
    Replied {
        command: Command,
        result: Result<Reply, UiError>,
    },
    Notice(EngineNotice),
    SelfCheck(Result<SelfCheckReport, UiError>),
    /// Windows gained or lost its network connection.
    Network(bool),
    TrayOpen,
    TrayPauseAll,
    TrayResumeAll,
    TrayExit,
    /// Paths or links handed over by a second program start.
    Forwarded(Vec<String>),
    /// Files in a watched backup folder stopped changing.
    FolderSettled(String),
}

enum Request {
    Query(Query),
    Execute(Command),
    SelfCheck,
}

/// Handle used by the UI thread. Never blocks.
pub struct Engine {
    gateway: Arc<dyn Gateway>,
    queries: Sender<Request>,
    commands: Sender<Request>,
}

impl Engine {
    pub fn start(gateway: Arc<dyn Gateway>, out: Sender<Msg>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        // Reads and writes use separate threads so a slow command does not freeze lists.
        let queries = worker(Arc::clone(&gateway), out.clone(), Arc::clone(&wake));
        let commands = worker(Arc::clone(&gateway), out.clone(), Arc::clone(&wake));
        let events = Arc::clone(&gateway);
        thread::spawn(move || {
            while let Some(notice) = events.next_event() {
                if out.send(Msg::Notice(notice)).is_err() {
                    break;
                }
                wake();
            }
        });
        Self { gateway, queries, commands }
    }

    pub fn provides(&self, function: &str) -> bool {
        self.gateway.provides(function)
    }

    pub fn is_preview(&self) -> bool {
        self.gateway.is_preview()
    }

    pub fn query(&self, query: Query) {
        let _ = self.queries.send(Request::Query(query));
    }

    pub fn execute(&self, command: Command) {
        let _ = self.commands.send(Request::Execute(command));
    }

    pub fn self_check(&self) {
        let _ = self.queries.send(Request::SelfCheck);
    }

    pub fn shutdown(&self) {
        self.gateway.shutdown();
    }
}

fn worker(gateway: Arc<dyn Gateway>, out: Sender<Msg>, wake: Arc<dyn Fn() + Send + Sync>) -> Sender<Request> {
    let (tx, rx): (Sender<Request>, Receiver<Request>) = channel();
    thread::spawn(move || {
        for request in rx {
            let msg = match request {
                Request::Query(query) => {
                    let result = gateway.query(&query);
                    Msg::Loaded { query, result }
                }
                Request::Execute(command) => {
                    let result = gateway.execute(command.clone());
                    Msg::Replied { command, result }
                }
                Request::SelfCheck => Msg::SelfCheck(gateway.self_check()),
            };
            if out.send(msg).is_err() {
                break;
            }
            wake();
        }
    });
    tx
}
