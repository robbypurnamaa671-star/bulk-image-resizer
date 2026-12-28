//! Output names. Original file names are never altered; collisions are resolved
//! by placing later files in a `duplicate-N` folder.

use std::collections::HashSet;

use crate::pipeline::extension_format;
use crate::types::Item;

/// The original name, unless the user chose to convert to another format.
pub fn output_name(original: &str, converted_to: Option<&str>) -> String {
    let Some(format) = converted_to else { return original.to_string() };
    if extension_format(original) == Some(format) {
        return original.to_string();
    }
    let stem = original.rsplit_once('.').map(|(s, _)| s).unwrap_or(original);
    let ext = if format == "jpeg" { "jpg" } else { format };
    format!("{stem}.{ext}")
}

fn clean_dir(dir: &str) -> String {
    dir.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .map(|p| p.replace(':', "_"))
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Default)]
pub struct Allocator {
    files: HashSet<String>,
    dirs: HashSet<String>,
    pub collisions: usize,
}

impl Allocator {
    fn free(&self, path: &str) -> bool {
        let lower = path.to_lowercase();
        if self.files.contains(&lower) || self.dirs.contains(&lower) {
            return false;
        }
        lower.match_indices('/').all(|(i, _)| !self.files.contains(&lower[..i]))
    }

    pub fn allocate(&mut self, item: &Item, converted_to: Option<&str>, keep_folders: bool) -> String {
        let name = output_name(&item.name, converted_to);
        let dir = if keep_folders { clean_dir(&item.rel_dir) } else { String::new() };
        let base = if dir.is_empty() { name } else { format!("{dir}/{name}") };
        let mut path = base.clone();
        let mut n = 1;
        while !self.free(&path) {
            n += 1;
            path = format!("duplicate-{n}/{base}");
        }
        if n > 1 {
            self.collisions += 1;
        }
        let lower = path.to_lowercase();
        for (i, _) in lower.match_indices('/') {
            self.dirs.insert(lower[..i].to_string());
        }
        self.files.insert(lower);
        path
    }
}
