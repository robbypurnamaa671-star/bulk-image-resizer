use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use resizer_core::engine::{self, Config, Event, Job};
use resizer_core::export::{self, Entry};
use resizer_core::names::Allocator;
use resizer_core::{geometry, scan, thumbs, FileResult, Item, ProcessOptions, Status};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::settings::{self, ExportRecord, Settings};
use crate::state::{lock, AppState, RunStatus};

type App<'a> = State<'a, Arc<AppState>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    items: Vec<Item>,
    results: HashMap<u64, FileResult>,
    settings: Settings,
    signature: String,
    run: RunStatus,
    active: Vec<u64>,
    interrupted: bool,
    history: Vec<ExportRecord>,
    default_output_dir: String,
    cpu_count: usize,
}

fn cpu_count() -> usize {
    thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
}

fn default_output_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .document_dir()
        .or_else(|_| app.path().home_dir())
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("Bulk Image Resizer")
}

#[tauri::command]
pub fn get_state(app: AppHandle, state: App) -> Snapshot {
    let settings = lock(&state.settings).clone();
    let (run, active) = {
        let run = lock(&state.run);
        (run.status.clone(), run.active.iter().copied().collect())
    };
    let session = lock(&state.session);
    Snapshot {
        items: session.items.values().cloned().collect(),
        results: session.results.iter().map(|(k, v)| (*k, v.clone())).collect(),
        signature: settings.options.signature(),
        interrupted: session.batch_running && !run.running,
        settings,
        run,
        active,
        history: lock(&state.history).clone(),
        default_output_dir: default_output_dir(&app).to_string_lossy().into_owned(),
        cpu_count: cpu_count(),
    }
}

#[tauri::command]
pub fn take_launch_paths(state: App) -> Vec<String> {
    std::mem::take(&mut *lock(&state.launch_paths))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSummary {
    added: usize,
    duplicates: usize,
    unsupported: usize,
    errors: usize,
}

#[tauri::command(async)]
pub fn add_paths(app: AppHandle, state: App, paths: Vec<String>, recursive: bool) -> Result<AddSummary, String> {
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let found = scan::discover(&paths, recursive);
    let mut summary = AddSummary { added: 0, duplicates: 0, unsupported: found.unsupported, errors: found.errors };

    let key = |p: &str| if cfg!(windows) { p.to_lowercase() } else { p.to_string() };
    let mut known: HashSet<String> = lock(&state.session).items.values().map(|i| key(&i.path)).collect();
    let fresh: Vec<_> = found
        .files
        .into_iter()
        .filter(|f| {
            let new = known.insert(key(&f.path.to_string_lossy()));
            summary.duplicates += usize::from(!new);
            new
        })
        .collect();

    let total = fresh.len();
    for (n, chunk) in fresh.chunks(100).enumerate() {
        // Headers are read without holding the lock.
        let items: Vec<Item> = chunk.iter().map(|f| scan::inspect(0, f)).collect();
        let mut session = lock(&state.session);
        for mut item in items {
            item.id = session.next_id;
            session.next_id += 1;
            session.items.insert(item.id, item);
            summary.added += 1;
        }
        drop(session);
        let _ = app.emit("import-progress", (((n + 1) * 100).min(total), total));
    }
    lock(&state.session).save_library().map_err(|e| e.to_string())?;
    Ok(summary)
}

fn ensure_idle(state: &AppState) -> Result<(), String> {
    if lock(&state.run).status.running || *lock(&state.exporting) {
        Err("Wait for the current batch or export to finish (or cancel it) first".into())
    } else {
        Ok(())
    }
}

#[tauri::command(async)]
pub fn remove_items(state: App, ids: Vec<u64>) -> Result<(), String> {
    ensure_idle(&state)?;
    lock(&state.session).remove(&ids).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn clear_library(state: App) -> Result<(), String> {
    ensure_idle(&state)?;
    let mut session = lock(&state.session);
    let ids: Vec<u64> = session.items.keys().copied().collect();
    session.batch_running = false;
    session.remove(&ids).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&state.thumb_dir);
    Ok(())
}

#[tauri::command]
pub fn save_settings(state: App, settings: Settings) -> Result<String, String> {
    let signature = settings.options.signature();
    settings::save(&state.data_dir.join("settings.json"), &settings)?;
    *lock(&state.settings) = settings;
    Ok(signature)
}

#[tauri::command]
pub fn preview_size(width: u32, height: u32, options: ProcessOptions) -> Result<(u32, u32), String> {
    options.validate()?;
    Ok(geometry::plan(width.max(1), height.max(1), &options).canvas)
}

#[tauri::command(async)]
pub fn get_thumbnail(state: App, id: u64) -> Result<String, String> {
    let path = lock(&state.session).items.get(&id).map(|i| i.path.clone()).ok_or("Unknown image")?;
    state
        .thumbs
        .run(|| thumbs::thumbnail(Path::new(&path), &state.thumb_dir))
        .map(|p| p.to_string_lossy().into_owned())
}

#[derive(Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Everything requested, even if already processed.
    All,
    /// Only images without an up-to-date result.
    Remaining,
    Failed,
}

#[tauri::command(async)]
pub fn start_processing(app: AppHandle, state: App, ids: Option<Vec<u64>>, scope: Scope) -> Result<usize, String> {
    let settings = lock(&state.settings).clone();
    settings.options.validate()?;
    // Claim the run before building the job list so two clicks cannot both start.
    {
        let mut run = lock(&state.run);
        if *lock(&state.exporting) {
            return Err("An export is in progress".into());
        }
        if run.status.running {
            return Err("A batch is already running".into());
        }
        *run = Default::default();
        run.status.running = true;
    }

    let signature = settings.options.signature();
    let mut jobs = Vec::new();
    {
        let mut session = lock(&state.session);
        let wanted: Option<HashSet<u64>> = ids.map(|v| v.into_iter().collect());
        let targets: Vec<Item> = session
            .items
            .values()
            .filter(|i| wanted.as_ref().is_none_or(|w| w.contains(&i.id)))
            .filter(|i| {
                let r = session.results.get(&i.id);
                match scope {
                    Scope::All => true,
                    Scope::Remaining => !r.is_some_and(|r| r.status == Status::Done && r.signature == signature),
                    Scope::Failed => r.is_some_and(|r| matches!(r.status, Status::Failed | Status::Skipped)),
                }
            })
            .cloned()
            .collect();
        for item in &targets {
            session.discard_result(item.id);
            jobs.push(Job {
                id: item.id,
                src: PathBuf::from(&item.path),
                dst: session.staged(item.id),
                cost: engine::estimate_cost(item.width, item.height, item.size),
            });
        }
        session.batch_running = !jobs.is_empty();
        session
            .compact()
            .and_then(|_| session.save_library())
            .map_err(|e| {
                lock(&state.run).status.running = false;
                format!("Cannot save the session: {e}")
            })?;
    }

    let total = jobs.len();
    if total == 0 {
        lock(&state.run).status.running = false;
        return Ok(0);
    }
    let auto = cpu_count().saturating_sub(1).clamp(1, 8);
    let config = Config {
        concurrency: if settings.concurrency == 0 { auto } else { settings.concurrency },
        retries: settings.retries.min(5),
        memory_budget: settings.memory_budget_mb.clamp(256, 65_536) << 20,
    };
    let started = Instant::now();
    let shared = state.inner().clone();
    // Holding the lock stores the handle before any worker can report back.
    let mut run = lock(&state.run);
    run.status.total = total;
    let handle = engine::start(jobs, settings.options, config, {
        let shared = shared.clone();
        move |event| match event {
            Event::Started(id) => {
                lock(&shared.run).active.insert(id);
            }
            Event::Finished(id, result) => {
                lock(&shared.session).record(id, result.clone());
                let mut run = lock(&shared.run);
                run.active.remove(&id);
                run.status.count(result.status);
                run.updates.push((id, result));
            }
            Event::Done { cancelled } => {
                {
                    let mut session = lock(&shared.session);
                    session.batch_running = false;
                    let _ = session.compact();
                    let _ = session.save_library();
                }
                let mut run = lock(&shared.run);
                run.status.running = false;
                run.status.paused = false;
                run.status.cancelled = cancelled;
                run.handle = None;
            }
        }
    });
    run.handle = Some(handle);
    drop(run);

    // Progress reaches the window in batches so 10,000 files cannot flood it.
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(150));
        let (updates, status, active) = {
            let mut run = lock(&shared.run);
            run.status.elapsed_ms = started.elapsed().as_millis() as u64;
            let updates = std::mem::take(&mut run.updates);
            (updates, run.status.clone(), run.active.iter().copied().collect::<Vec<_>>())
        };
        let finished = !status.running;
        let _ = app.emit("batch", (updates, status, active));
        if finished {
            break;
        }
    });
    Ok(total)
}

#[tauri::command]
pub fn set_paused(state: App, paused: bool) {
    let mut run = lock(&state.run);
    if let Some(handle) = run.handle.clone() {
        if paused {
            handle.pause();
        } else {
            handle.resume();
        }
        run.status.paused = handle.is_paused();
    }
}

#[tauri::command]
pub fn cancel_processing(state: App) {
    let handle = lock(&state.run).handle.clone();
    if let Some(handle) = handle {
        handle.cancel();
    }
}

#[tauri::command]
pub fn dismiss_interrupted(state: App) -> Result<(), String> {
    let mut session = lock(&state.session);
    session.batch_running = false;
    session.save_library().map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    ids: Option<Vec<u64>>,
    directory: Option<String>,
    file_name: String,
    preserve_structure: bool,
    csv_report: bool,
    modified: Option<export::Stamp>,
}

#[tauri::command(async)]
pub fn export_zip(app: AppHandle, state: App, request: ExportRequest) -> Result<ExportRecord, String> {
    {
        let run = lock(&state.run);
        let mut exporting = lock(&state.exporting);
        if run.status.running || *exporting {
            return Err("Wait for the current batch or export to finish first".into());
        }
        *exporting = true;
    }
    let result = do_export(&app, &state, request);
    *lock(&state.exporting) = false;
    result
}

fn do_export(app: &AppHandle, state: &AppState, request: ExportRequest) -> Result<ExportRecord, String> {
    let verify = lock(&state.settings).verify_zip;
    let directory = request.directory.map(PathBuf::from).unwrap_or_else(|| default_output_dir(app));
    std::fs::create_dir_all(&directory).map_err(|e| format!("Cannot use the output folder: {e}"))?;

    let mut allocator = Allocator::default();
    let mut entries = Vec::new();
    let mut rows = Vec::new();
    let (mut original_size, mut output_size) = (0, 0);
    {
        let session = lock(&state.session);
        let wanted: Option<HashSet<u64>> = request.ids.map(|v| v.into_iter().collect());
        for item in session.items.values().filter(|i| wanted.as_ref().is_none_or(|w| w.contains(&i.id))) {
            let result = session.results.get(&item.id);
            let done = result.filter(|r| r.status == Status::Done);
            let name = done.map(|r| {
                let converted = if r.converted { r.out_format.as_deref() } else { None };
                let name = allocator.allocate(item, converted, request.preserve_structure);
                entries.push(Entry { source: session.staged(item.id), name: name.clone(), size: r.out_size });
                original_size += item.size;
                output_size += r.out_size;
                name
            });
            if request.csv_report {
                let status = result.map(|r| format!("{:?}", r.status)).unwrap_or_else(|| "Not processed".into());
                let saved = done
                    .filter(|_| item.size > 0)
                    .map(|r| format!("{:.1}", 100.0 * (1.0 - r.out_size as f64 / item.size as f64)))
                    .unwrap_or_default();
                rows.push(vec![
                    item.path.clone(),
                    name.unwrap_or_default(),
                    status,
                    item.width.to_string(),
                    item.height.to_string(),
                    item.size.to_string(),
                    done.map(|r| r.out_width.to_string()).unwrap_or_default(),
                    done.map(|r| r.out_height.to_string()).unwrap_or_default(),
                    done.map(|r| r.out_size.to_string()).unwrap_or_default(),
                    saved,
                    result.map(|r| r.warnings.join("; ")).unwrap_or_default(),
                    result.and_then(|r| r.error.clone()).or_else(|| item.error.clone()).unwrap_or_default(),
                ]);
            }
        }
    }
    if entries.is_empty() {
        return Err("There are no processed images to export. Process the images first.".into());
    }

    let destination = export::unused_path(&directory, &export::safe_stem(&request.file_name), "zip");
    let total = entries.len();
    let mut last = Instant::now();
    let zip_size = export::write_zip(&destination, &entries, verify, request.modified, |n| {
        if n == total || last.elapsed() > Duration::from_millis(100) {
            last = Instant::now();
            let _ = app.emit("export-progress", (n, total));
        }
    })?;

    let mut report_path = None;
    if request.csv_report {
        let stem = destination.file_stem().unwrap_or_default().to_string_lossy();
        let path = export::unused_path(&directory, &format!("{stem}-report"), "csv");
        export::write_csv(
            &path,
            &["source", "zip_entry", "status", "original_width", "original_height", "original_bytes",
              "output_width", "output_height", "output_bytes", "saved_percent", "warnings", "error"],
            &rows,
        )
        .map_err(|e| format!("The ZIP was saved, but the CSV report failed: {e}"))?;
        report_path = Some(path.to_string_lossy().into_owned());
    }

    let record = ExportRecord {
        created_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
        zip_path: destination.to_string_lossy().into_owned(),
        report_path,
        files: total,
        collisions: allocator.collisions,
        original_size,
        output_size,
        zip_size,
    };
    let mut history = lock(&state.history);
    history.insert(0, record.clone());
    history.truncate(200);
    settings::save(&state.data_dir.join("history.json"), &*history)?;
    Ok(record)
}

#[tauri::command]
pub fn clear_history(state: App) -> Result<(), String> {
    let mut history = lock(&state.history);
    history.clear();
    settings::save(&state.data_dir.join("history.json"), &*history)
}

#[tauri::command]
pub fn reveal(app: AppHandle, path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err("That file has been moved or deleted".into());
    }
    app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string())
}
