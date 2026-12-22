//! Watches backup folders and reports when they have been quiet for a while.
//!
//! This is a hint, not a guarantee. Windows may drop events for busy folders, so a rescan
//! runs from time to time and the engine decides what really needs uploading.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// A folder counts as settled after this much quiet time.
pub const QUIET: Duration = Duration::from_secs(5);
/// Continuous writing cannot postpone a backup longer than this.
pub const LONGEST_WAIT: Duration = Duration::from_secs(300);
/// Catches events the system dropped.
pub const RESCAN: Duration = Duration::from_secs(30 * 60);
const MAX_TRACKED: usize = 256;

/// Files that programs create while they are still writing.
pub fn is_temporary(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    name.starts_with("~$") || name == "thumbs.db" || name == "desktop.ini" || [".tmp", ".part", ".partial", ".crdownload", ".download", ".swp"].iter().any(|e| name.ends_with(e))
}

/// Merges bursts of changes per folder. Time is passed in, so it can be tested.
#[derive(Debug, Default)]
pub struct Debounce {
    pending: HashMap<String, (Instant, Instant)>,
}

impl Debounce {
    pub fn touch(&mut self, rule: &str, now: Instant) {
        self.pending.entry(rule.to_string()).and_modify(|(_, last)| *last = now).or_insert((now, now));
    }

    pub fn settled(&mut self, now: Instant) -> Vec<String> {
        let is_ready = |(first, last): &(Instant, Instant)| now.duration_since(*last) >= QUIET || now.duration_since(*first) >= LONGEST_WAIT;
        let mut ready: Vec<String> = self.pending.iter().filter(|(_, times)| is_ready(times)).map(|(rule, _)| rule.clone()).collect();
        ready.sort();
        for rule in &ready {
            self.pending.remove(rule);
        }
        ready
    }
}

/// A file that exists but cannot be opened is usually still being written.
fn is_locked(path: &Path) -> bool {
    path.is_file() && std::fs::File::open(path).is_err()
}

pub struct FolderWatch {
    _watcher: RecommendedWatcher,
    _stop: Sender<()>,
}

impl FolderWatch {
    /// `folders` are pairs of rule id and folder. Rules that cannot be watched are returned.
    pub fn start(folders: Vec<(String, PathBuf)>, settled: impl Fn(String) + Send + 'static) -> notify::Result<(Self, Vec<String>)> {
        let (tx, rx) = channel::<notify::Result<notify::Event>>();
        let mut watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })?;
        let mut failed = Vec::new();
        let mut active = Vec::new();
        for (rule, folder) in folders {
            match watcher.watch(&folder, RecursiveMode::Recursive) {
                Ok(()) => active.push((rule, folder)),
                Err(_) => failed.push(rule),
            }
        }
        let (stop, stopped) = channel();
        std::thread::spawn(move || run(&active, &rx, &stopped, &settled));
        Ok((Self { _watcher: watcher, _stop: stop }, failed))
    }
}

fn run(folders: &[(String, PathBuf)], events: &Receiver<notify::Result<notify::Event>>, stopped: &Receiver<()>, settled: &dyn Fn(String)) {
    let mut debounce = Debounce::default();
    let mut changed: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut last_scan = Instant::now();
    while !matches!(stopped.try_recv(), Err(TryRecvError::Disconnected)) {
        let event = events.recv_timeout(Duration::from_secs(1));
        let now = Instant::now();
        match event {
            Ok(Ok(event)) if !matches!(event.kind, EventKind::Access(_)) => {
                for path in event.paths.iter().filter(|p| !is_temporary(p)) {
                    for (rule, _) in folders.iter().filter(|(_, folder)| path.starts_with(folder)) {
                        debounce.touch(rule, now);
                        let list = changed.entry(rule.clone()).or_default();
                        if list.len() < MAX_TRACKED && !list.contains(path) {
                            list.push(path.clone());
                        }
                    }
                }
            }
            Ok(Ok(_)) | Err(RecvTimeoutError::Timeout) => {}
            // An error usually means dropped events. Treat every folder as changed.
            Ok(Err(_)) => folders.iter().for_each(|(rule, _)| debounce.touch(rule, now)),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if now.duration_since(last_scan) >= RESCAN {
            last_scan = now;
            folders.iter().for_each(|(rule, _)| debounce.touch(rule, now));
        }
        for rule in debounce.settled(now) {
            let files = changed.remove(&rule).unwrap_or_default();
            if files.iter().any(|f| is_locked(f)) {
                debounce.touch(&rule, now);
                changed.insert(rule, files);
            } else {
                settled(rule);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_is_reported_once_after_quiet_time() {
        let start = Instant::now();
        let mut d = Debounce::default();
        d.touch("a", start);
        d.touch("a", start + Duration::from_secs(3));
        assert!(d.settled(start + Duration::from_secs(6)).is_empty());
        assert_eq!(d.settled(start + Duration::from_secs(8)), ["a"]);
        assert!(d.settled(start + Duration::from_secs(60)).is_empty());
    }

    #[test]
    fn constant_changes_cannot_block_forever() {
        let start = Instant::now();
        let mut d = Debounce::default();
        for s in 0..=300 {
            d.touch("a", start + Duration::from_secs(s));
        }
        assert_eq!(d.settled(start + LONGEST_WAIT), ["a"]);
    }

    #[test]
    fn temporary_files_are_ignored() {
        for name in ["~$report.docx", "video.mp4.part", "a.TMP", "x.crdownload", "Thumbs.db"] {
            assert!(is_temporary(Path::new(name)), "{name}");
        }
        assert!(!is_temporary(Path::new("template.docx")));
    }

    #[test]
    fn real_changes_reach_the_callback() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (tx, rx) = channel();
        let folders = vec![("rule".to_string(), dir.path().to_path_buf()), ("gone".to_string(), dir.path().join("missing"))];
        let (_watch, failed) = FolderWatch::start(folders, move |rule| {
            let _ = tx.send(rule);
        })
        .expect("watch");
        assert_eq!(failed, ["gone"]);
        std::fs::write(dir.path().join("photo.jpg"), "x").expect("write");
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).expect("settled"), "rule");
    }
}
