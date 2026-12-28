//! ZIP bundling and CSV reports.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Year, month, day, hour, minute, second in the user's local time.
pub type Stamp = (u16, u8, u8, u8, u8, u8);

pub struct Entry {
    pub source: PathBuf,
    pub name: String,
    pub size: u64,
}

/// A path in `dir` that does not exist yet: `name.ext`, `name (2).ext`, ...
pub fn unused_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 1;
    while path.exists() || path.with_extension("partial").exists() {
        n += 1;
        path = dir.join(format!("{stem} ({n}).{ext}"));
    }
    path
}

pub fn safe_stem(name: &str) -> String {
    let name = name.trim();
    let name = if name.to_ascii_lowercase().ends_with(".zip") { &name[..name.len() - 4] } else { name };
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']).to_string();
    if cleaned.is_empty() { "images".into() } else { cleaned }
}

/// Write the archive through a `.partial` file. Returns its size in bytes.
pub fn write_zip(
    dest: &Path,
    entries: &[Entry],
    verify: bool,
    modified: Option<Stamp>,
    mut progress: impl FnMut(usize),
) -> Result<u64, String> {
    let partial = dest.with_extension("partial");
    let result = (|| -> Result<u64, String> {
        let file = File::options().write(true).create_new(true).open(&partial)
            .map_err(|e| format!("Cannot create the ZIP file: {e}"))?;
        let mut zip = ZipWriter::new(BufWriter::new(file));
        for (i, entry) in entries.iter().enumerate() {
            let meta = fs::metadata(&entry.source)
                .map_err(|e| format!("Processed file for {} is missing: {e}", entry.name))?;
            if meta.len() != entry.size {
                return Err(format!("Processed file for {} changed on disk; process it again", entry.name));
            }
            // Image data is already compressed; storing is faster and no larger.
            let mut options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .large_file(entry.size >= u32::MAX as u64);
            if let Some((y, mo, d, h, mi, s)) = modified {
                if let Ok(time) = zip::DateTime::from_date_and_time(y, mo, d, h, mi, s) {
                    options = options.last_modified_time(time);
                }
            }
            zip.start_file(entry.name.as_str(), options).map_err(|e| e.to_string())?;
            let mut input = BufReader::new(File::open(&entry.source).map_err(|e| e.to_string())?);
            io::copy(&mut input, &mut zip).map_err(|e| format!("Writing the ZIP failed: {e}"))?;
            progress(i + 1);
        }
        let mut writer = zip.finish().map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        writer.get_ref().sync_all().map_err(|e| e.to_string())?;
        drop(writer);
        if verify {
            verify_zip(&partial, entries.len())?;
        }
        if dest.exists() {
            return Err("A file with the export name already exists".into());
        }
        fs::rename(&partial, dest).map_err(|e| e.to_string())?;
        fs::metadata(dest).map(|m| m.len()).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

/// Re-read every entry so its CRC is checked.
pub fn verify_zip(path: &Path, expected: usize) -> Result<(), String> {
    let file = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let mut zip = ZipArchive::new(file).map_err(|e| format!("ZIP verification failed: {e}"))?;
    if zip.len() != expected {
        return Err(format!("ZIP verification failed: {} entries, expected {expected}", zip.len()));
    }
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("ZIP verification failed: {e}"))?;
        io::copy(&mut entry, &mut io::sink()).map_err(|e| format!("ZIP verification failed: {e}"))?;
    }
    Ok(())
}

fn csv_cell(value: &str) -> String {
    // Stop spreadsheets from treating file names as formulas.
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) && value.parse::<f64>().is_err() {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

pub fn write_csv(dest: &Path, header: &[&str], rows: &[Vec<String>]) -> io::Result<()> {
    let mut file = BufWriter::new(File::options().write(true).create_new(true).open(dest)?);
    file.write_all(b"\xEF\xBB\xBF")?;
    let header: Vec<String> = header.iter().map(|h| h.to_string()).collect();
    for row in std::iter::once(&header).chain(rows) {
        let line: Vec<String> = row.iter().map(|c| csv_cell(c)).collect();
        write!(file, "{}\r\n", line.join(","))?;
    }
    file.flush()
}
