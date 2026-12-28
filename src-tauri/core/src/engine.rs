//! Worker pool with pause / resume / cancel, retries and a memory budget.

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crate::pipeline::{process_file, ProcessError};
use crate::types::{FileResult, OutputFormat, ProcessOptions, Status};

pub struct Job {
    pub id: u64,
    pub src: PathBuf,
    pub dst: PathBuf,
    /// Estimated peak bytes while processing.
    pub cost: u64,
}

/// Rough peak memory: decoded source, oriented copy and output.
pub fn estimate_cost(width: u32, height: u32, file_size: u64) -> u64 {
    (width as u64 * height as u64).saturating_mul(12).saturating_add(file_size * 2)
}

pub struct Config {
    pub concurrency: usize,
    pub retries: u32,
    pub memory_budget: u64,
}

pub enum Event {
    Started(u64),
    Finished(u64, FileResult),
    /// Emitted exactly once, after the last worker stops.
    Done { cancelled: bool },
}

struct Shared {
    queue: Mutex<VecDeque<Job>>,
    paused: Mutex<bool>,
    resume: Condvar,
    cancelled: AtomicBool,
    used: Mutex<u64>,
    freed: Condvar,
    workers: AtomicUsize,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone)]
pub struct Handle(Arc<Shared>);

impl Handle {
    pub fn pause(&self) {
        *lock(&self.0.paused) = true;
    }
    pub fn resume(&self) {
        *lock(&self.0.paused) = false;
        self.0.resume.notify_all();
    }
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.resume();
        self.0.freed.notify_all();
    }
    pub fn is_paused(&self) -> bool {
        *lock(&self.0.paused)
    }
}

impl Shared {
    fn wait_if_paused(&self) {
        let mut paused = lock(&self.paused);
        while *paused && !self.cancelled.load(Ordering::SeqCst) {
            paused = self.resume.wait(paused).unwrap_or_else(|e| e.into_inner());
        }
    }
}

pub fn start<F>(jobs: Vec<Job>, options: ProcessOptions, config: Config, on_event: F) -> Handle
where
    F: Fn(Event) + Send + Sync + 'static,
{
    let count = config.concurrency.clamp(1, 32).min(jobs.len().max(1));
    let shared = Arc::new(Shared {
        queue: Mutex::new(jobs.into()),
        paused: Mutex::new(false),
        resume: Condvar::new(),
        cancelled: AtomicBool::new(false),
        used: Mutex::new(0),
        freed: Condvar::new(),
        workers: AtomicUsize::new(count),
    });
    let on_event = Arc::new(on_event);
    let options = Arc::new(options);
    let signature = options.signature();
    let budget = config.memory_budget.max(64 << 20);

    for n in 0..count {
        let shared = shared.clone();
        let on_event = on_event.clone();
        let options = options.clone();
        let signature = signature.clone();
        let retries = config.retries;
        thread::Builder::new()
            .name(format!("resize-{n}"))
            .spawn(move || {
                loop {
                    shared.wait_if_paused();
                    if shared.cancelled.load(Ordering::SeqCst) {
                        break;
                    }
                    let Some(job) = lock(&shared.queue).pop_front() else { break };

                    // A job bigger than the whole budget runs alone.
                    let cost = job.cost.min(budget);
                    {
                        let mut used = lock(&shared.used);
                        while *used + cost > budget && !shared.cancelled.load(Ordering::SeqCst) {
                            used = shared.freed.wait_timeout(used, Duration::from_millis(100))
                                .unwrap_or_else(|e| e.into_inner()).0;
                        }
                        *used += cost;
                    }
                    if shared.cancelled.load(Ordering::SeqCst) {
                        *lock(&shared.used) -= cost;
                        lock(&shared.queue).push_front(job);
                        break;
                    }

                    on_event(Event::Started(job.id));
                    let result = run_job(&job, &options, retries, &signature, &shared);
                    *lock(&shared.used) -= cost;
                    shared.freed.notify_all();
                    on_event(Event::Finished(job.id, result));
                }
                if shared.workers.fetch_sub(1, Ordering::SeqCst) == 1 {
                    let cancelled = shared.cancelled.load(Ordering::SeqCst);
                    let rest: Vec<Job> = lock(&shared.queue).drain(..).collect();
                    for job in rest {
                        on_event(Event::Finished(job.id, FileResult::empty(Status::Cancelled)));
                    }
                    on_event(Event::Done { cancelled });
                }
            })
            .expect("cannot start worker thread");
    }
    Handle(shared)
}

fn run_job(job: &Job, options: &ProcessOptions, retries: u32, signature: &str, shared: &Shared) -> FileResult {
    let mut attempts = 0;
    loop {
        attempts += 1;
        let outcome = catch_unwind(AssertUnwindSafe(|| process_file(&job.src, &job.dst, options)))
            .unwrap_or_else(|_| Err(ProcessError::Skip("The image decoder crashed on this file".into())));
        let mut result = match outcome {
            Ok(o) => {
                let mut r = FileResult::empty(Status::Done);
                r.out_format = Some(o.format.into());
                r.out_width = o.width;
                r.out_height = o.height;
                r.out_size = o.size;
                r.copied = o.copied;
                r.converted = options.format != OutputFormat::Same;
                r.warnings = o.warnings;
                r
            }
            Err(ProcessError::Retry(_)) if attempts <= retries && !shared.cancelled.load(Ordering::SeqCst) => {
                thread::sleep(Duration::from_millis(150 * attempts as u64));
                continue;
            }
            Err(e) => {
                let status = match e {
                    ProcessError::Skip(_) => Status::Skipped,
                    ProcessError::Retry(_) => Status::Failed,
                };
                let mut r = FileResult::empty(status);
                r.error = Some(e.message().to_string());
                r
            }
        };
        result.attempts = attempts;
        result.signature = signature.to_string();
        return result;
    }
}
