//! Import: find images and read their headers without decoding pixels.

use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use crate::pipeline::extension_format;
use crate::types::Item;

pub struct Found {
    pub path: PathBuf,
    pub rel_dir: String,
}

#[derive(Default)]
pub struct Discovery {
    pub files: Vec<Found>,
    pub unsupported: usize,
    pub errors: usize,
}

fn is_image(p: &Path) -> bool {
    p.file_name().and_then(|n| n.to_str()).and_then(extension_format).is_some()
}

/// Expand a mix of files and folders.
pub fn discover(paths: &[PathBuf], recursive: bool) -> Discovery {
    let mut out = Discovery::default();
    for root in paths {
        if root.is_dir() {
            let base = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let walker = walkdir::WalkDir::new(root)
                .max_depth(if recursive { usize::MAX } else { 1 })
                .sort_by_file_name();
            for entry in walker {
                let Ok(entry) = entry else {
                    out.errors += 1;
                    continue;
                };
                if !entry.file_type().is_file() {
                    continue;
                }
                if !is_image(entry.path()) {
                    out.unsupported += 1;
                    continue;
                }
                let mut parts = vec![base.clone()];
                if let Some(parent) = entry.path().strip_prefix(root).ok().and_then(Path::parent) {
                    parts.extend(parent.components().map(|c| c.as_os_str().to_string_lossy().into_owned()));
                }
                parts.retain(|p| !p.is_empty());
                out.files.push(Found { path: entry.path().to_path_buf(), rel_dir: parts.join("/") });
            }
        } else if root.is_file() {
            if is_image(root) {
                out.files.push(Found { path: root.clone(), rel_dir: String::new() });
            } else {
                out.unsupported += 1;
            }
        } else {
            out.errors += 1;
        }
    }
    out
}

fn exif_orientation(path: &Path) -> Option<u32> {
    let mut reader = BufReader::new(fs::File::open(path).ok()?);
    let exif = exif::Reader::new().read_from_container(&mut reader).ok()?;
    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0)
}

pub fn inspect(id: u64, found: &Found) -> Item {
    let path = &found.path;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut item = Item {
        id,
        path: path.to_string_lossy().into_owned(),
        format: extension_format(&name).unwrap_or("unknown").into(),
        name,
        rel_dir: found.rel_dir.clone(),
        width: 0,
        height: 0,
        size: 0,
        error: None,
    };
    match fs::metadata(path) {
        Ok(m) => item.size = m.len(),
        Err(e) => {
            item.error = Some(format!("Cannot read file: {e}"));
            return item;
        }
    }
    match imagesize::size(path) {
        Ok(d) if d.width > 0 && d.height > 0 => {
            item.width = d.width.min(u32::MAX as usize) as u32;
            item.height = d.height.min(u32::MAX as usize) as u32;
            if matches!(exif_orientation(path), Some(5..=8)) {
                std::mem::swap(&mut item.width, &mut item.height);
            }
        }
        _ => item.error = Some("Corrupted or unsupported image header".into()),
    }
    item
}
