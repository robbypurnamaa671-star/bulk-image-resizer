use std::path::Path;

use resizer_core::pipeline::write_atomic;
use resizer_core::ProcessOptions;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    /// 0 means automatic.
    pub concurrency: usize,
    pub memory_budget_mb: u64,
    pub retries: u32,
    pub output_dir: Option<String>,
    pub recursive: bool,
    pub preserve_structure: bool,
    pub csv_report: bool,
    pub verify_zip: bool,
    pub options: ProcessOptions,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            concurrency: 0,
            memory_budget_mb: 1536,
            retries: 2,
            output_dir: None,
            recursive: false,
            preserve_structure: false,
            csv_report: false,
            verify_zip: true,
            options: ProcessOptions::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExportRecord {
    pub created_at: u64,
    pub zip_path: String,
    pub report_path: Option<String>,
    pub files: usize,
    pub collisions: usize,
    pub original_size: u64,
    pub output_size: u64,
    pub zip_size: u64,
}

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    write_atomic(path, &data).map_err(|e| format!("Cannot save {}: {e}", path.display()))
}
