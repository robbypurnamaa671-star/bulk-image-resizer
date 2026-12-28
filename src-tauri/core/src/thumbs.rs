//! On-demand thumbnails, cached on disk so originals are decoded once.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

use crate::types::{ProcessOptions, ResizeMode};

pub const SIZE: u32 = 192;

fn cache_name(src: &Path) -> Option<String> {
    let meta = fs::metadata(src).ok()?;
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    let key = format!("{}|{}|{mtime}", src.display(), meta.len());
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    Some(format!("{h:016x}"))
}

pub fn thumbnail(src: &Path, cache_dir: &Path) -> Result<PathBuf, String> {
    let key = cache_name(src).ok_or("File is not readable")?;
    for ext in ["jpg", "png"] {
        let p = cache_dir.join(format!("{key}.{ext}"));
        if p.exists() {
            return Ok(p);
        }
    }
    let mut reader = ImageReader::open(src).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(1 << 30);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    let options = ProcessOptions { mode: ResizeMode::Fit, width: Some(SIZE), height: Some(SIZE), ..Default::default() };
    let plan = crate::geometry::plan(img.width(), img.height(), &options);
    let small = crate::pipeline::resample(&img, &plan)?;
    drop(img);
    let (ext, format, small): (&str, image::ImageFormat, DynamicImage) = if small.color().has_alpha() {
        ("png", image::ImageFormat::Png, small.to_rgba8().into())
    } else {
        ("jpg", image::ImageFormat::Jpeg, small.to_rgb8().into())
    };
    let mut bytes = Cursor::new(Vec::new());
    small.write_to(&mut bytes, format).map_err(|e| e.to_string())?;
    fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let path = cache_dir.join(format!("{key}.{ext}"));
    crate::pipeline::write_atomic(&path, bytes.get_ref()).map_err(|e| e.to_string())?;
    Ok(path)
}
