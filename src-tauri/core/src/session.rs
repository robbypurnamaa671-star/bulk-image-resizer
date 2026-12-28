//! Library and results persisted on disk, so an interrupted batch can continue.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::pipeline::write_atomic;
use crate::types::{FileResult, Item, Status};

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Snapshot {
    items: Vec<Item>,
    next_id: u64,
    batch_running: bool,
}

pub struct Session {
    dir: PathBuf,
    pub staging: PathBuf,
    pub items: BTreeMap<u64, Item>,
    pub results: BTreeMap<u64, FileResult>,
    pub next_id: u64,
    /// True when the previous run ended while a batch was still going.
    pub batch_running: bool,
    journal: Option<File>,
}

impl Session {
    pub fn staged(&self, id: u64) -> PathBuf {
        self.staging.join(format!("{id}.out"))
    }

    pub fn load(data_dir: &Path, cache_dir: &Path) -> std::io::Result<Self> {
        let staging = cache_dir.join("staging");
        fs::create_dir_all(data_dir)?;
        fs::create_dir_all(&staging)?;
        let snapshot: Snapshot = fs::read(data_dir.join("library.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut session = Session {
            dir: data_dir.to_path_buf(),
            staging,
            next_id: snapshot.next_id,
            batch_running: snapshot.batch_running,
            items: snapshot.items.into_iter().map(|i| (i.id, i)).collect(),
            results: BTreeMap::new(),
            journal: None,
        };
        if let Ok(file) = File::open(data_dir.join("results.jsonl")) {
            for line in BufReader::new(file).lines().map_while(Result::ok) {
                // A torn last line after a crash is simply ignored.
                if let Ok((id, r)) = serde_json::from_str::<(u64, FileResult)>(&line) {
                    session.results.insert(id, r);
                }
            }
        }
        session.cleanup();
        session.compact()?;
        Ok(session)
    }

    /// Drop results whose output vanished and staging files nothing refers to.
    fn cleanup(&mut self) {
        let staging = self.staging.clone();
        let items = &self.items;
        self.results.retain(|id, r| {
            items.contains_key(id)
                && match r.status {
                    Status::Done => fs::metadata(staging.join(format!("{id}.out")))
                        .map(|m| m.len() == r.out_size)
                        .unwrap_or(false),
                    Status::Processing | Status::Pending => false,
                    _ => true,
                }
        });
        let Ok(entries) = fs::read_dir(&self.staging) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let id = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u64>().ok());
            let keep = path.extension().is_some_and(|e| e == "out")
                && id.is_some_and(|id| self.results.get(&id).is_some_and(|r| r.status == Status::Done));
            if !keep {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub fn save_library(&self) -> std::io::Result<()> {
        let snapshot = Snapshot {
            items: self.items.values().cloned().collect(),
            next_id: self.next_id,
            batch_running: self.batch_running,
        };
        write_atomic(&self.dir.join("library.json"), &serde_json::to_vec(&snapshot)?)
    }

    pub fn record(&mut self, id: u64, result: FileResult) {
        if let (Some(j), Ok(mut line)) = (self.journal.as_mut(), serde_json::to_vec(&(id, &result))) {
            line.push(b'\n');
            let _ = j.write_all(&line);
        }
        self.results.insert(id, result);
    }

    /// Rewrite the journal with just the current results.
    pub fn compact(&mut self) -> std::io::Result<()> {
        self.journal = None;
        let path = self.dir.join("results.jsonl");
        let mut data = Vec::new();
        for entry in &self.results {
            serde_json::to_writer(&mut data, &entry)?;
            data.push(b'\n');
        }
        write_atomic(&path, &data)?;
        self.journal = Some(OpenOptions::new().append(true).open(path)?);
        Ok(())
    }

    pub fn discard_result(&mut self, id: u64) {
        self.results.remove(&id);
        let _ = fs::remove_file(self.staged(id));
    }

    pub fn remove(&mut self, ids: &[u64]) -> std::io::Result<()> {
        for id in ids {
            self.items.remove(id);
            self.discard_result(*id);
        }
        self.compact()?;
        self.save_library()
    }
}
