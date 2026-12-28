use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard};

use resizer_core::engine::Handle;
use resizer_core::session::Session;
use resizer_core::{FileResult, Status};
use serde::Serialize;

use crate::settings::{ExportRecord, Settings};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct RunStatus {
    pub running: bool,
    pub paused: bool,
    pub cancelled: bool,
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    pub skipped: usize,
    pub cancelled_files: usize,
    pub elapsed_ms: u64,
}

impl RunStatus {
    pub fn count(&mut self, status: Status) {
        match status {
            Status::Done => self.done += 1,
            Status::Failed => self.failed += 1,
            Status::Skipped => self.skipped += 1,
            Status::Cancelled => self.cancelled_files += 1,
            Status::Pending | Status::Processing => {}
        }
    }
}

#[derive(Default)]
pub struct Run {
    pub status: RunStatus,
    pub handle: Option<Handle>,
    pub active: HashSet<u64>,
    /// Results not yet sent to the window.
    pub updates: Vec<(u64, FileResult)>,
}

/// Limits how many thumbnails are decoded at once.
pub struct Gate {
    free: Mutex<usize>,
    released: Condvar,
}

impl Gate {
    pub fn new(n: usize) -> Self {
        Self { free: Mutex::new(n), released: Condvar::new() }
    }
    pub fn run<T>(&self, f: impl FnOnce() -> T) -> T {
        let mut free = lock(&self.free);
        while *free == 0 {
            free = self.released.wait(free).unwrap_or_else(|e| e.into_inner());
        }
        *free -= 1;
        drop(free);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        *lock(&self.free) += 1;
        self.released.notify_one();
        match result {
            Ok(v) => v,
            Err(p) => std::panic::resume_unwind(p),
        }
    }
}

pub struct AppState {
    pub session: Mutex<Session>,
    pub settings: Mutex<Settings>,
    pub history: Mutex<Vec<ExportRecord>>,
    pub run: Mutex<Run>,
    pub data_dir: PathBuf,
    pub thumb_dir: PathBuf,
    pub thumbs: Gate,
    pub launch_paths: Mutex<Vec<String>>,
    pub exporting: Mutex<bool>,
}
