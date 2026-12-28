use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage, Rgba, RgbaImage};
use resizer_core::engine::{self, Config, Event, Job};
use resizer_core::export::{self, Entry};
use resizer_core::metadata;
use resizer_core::names::Allocator;
use resizer_core::pipeline::{process_file, ProcessError};
use resizer_core::scan::{discover, inspect};
use resizer_core::session::Session;
use resizer_core::{thumbs, FileResult, OutputFormat, ProcessOptions, ResizeMode, Status};
use tempfile::tempdir;

fn gradient(w: u32, h: u32) -> DynamicImage {
    RgbImage::from_fn(w, h, |x, y| Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 90])).into()
}

fn save(dir: &Path, name: &str, img: &DynamicImage) -> PathBuf {
    let p = dir.join(name);
    img.save(&p).unwrap();
    p
}

fn fit(w: u32, h: u32) -> ProcessOptions {
    ProcessOptions { width: Some(w), height: Some(h), ..Default::default() }
}

fn dims(p: &Path) -> (u32, u32) {
    ImageReader::open(p).unwrap().with_guessed_format().unwrap().into_dimensions().unwrap()
}

fn open(p: &Path) -> DynamicImage {
    ImageReader::open(p).unwrap().with_guessed_format().unwrap().decode().unwrap()
}

fn format_of(p: &Path) -> ImageFormat {
    image::guess_format(&fs::read(p).unwrap()).unwrap()
}

/// Minimal little-endian EXIF block holding an orientation and an Artist string.
fn exif_block(orientation: u16) -> Vec<u8> {
    let mut e = b"II\x2a\0\x08\0\0\0\x02\0".to_vec();
    e.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0]);
    e.extend(orientation.to_le_bytes());
    e.extend([0, 0]);
    e.extend([0x3b, 0x01, 2, 0, 8, 0, 0, 0, 38, 0, 0, 0]);
    e.extend([0, 0, 0, 0]);
    e.extend(b"tester!\0");
    e
}

fn fake_icc() -> Vec<u8> {
    let mut icc = vec![0u8; 132];
    icc[3] = 132;
    icc[16..20].copy_from_slice(b"RGB ");
    icc
}

fn jpeg_with_meta(dir: &Path, name: &str, w: u16, h: u16, orientation: u16) -> PathBuf {
    let img = gradient(w as u32, h as u32).to_rgb8();
    let mut out = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut out, 90);
    enc.add_icc_profile(&fake_icc()).unwrap();
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(exif_block(orientation));
    enc.add_app_segment(1, &app1).unwrap();
    enc.encode(img.as_raw(), w, h, jpeg_encoder::ColorType::Rgb).unwrap();
    let p = dir.join(name);
    fs::write(&p, out).unwrap();
    p
}

fn read_meta(p: &Path) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let mut d = ImageReader::open(p).unwrap().with_guessed_format().unwrap().into_decoder().unwrap();
    (d.exif_metadata().unwrap(), d.icc_profile().unwrap())
}

#[test]
fn every_input_format_resizes_and_keeps_its_format() {
    let dir = tempdir().unwrap();
    for name in ["a.jpg", "a.jpeg", "a.png", "a.webp", "a.bmp", "a.tif", "a.tiff"] {
        let src = save(dir.path(), name, &gradient(400, 300));
        let before = fs::read(&src).unwrap();
        let dst = dir.path().join(format!("{name}.out"));
        let out = process_file(&src, &dst, &fit(200, 200)).unwrap();
        assert_eq!((out.width, out.height), (200, 150), "{name}");
        assert_eq!(dims(&dst), (200, 150), "{name}");
        assert_eq!(format_of(&src), format_of(&dst), "{name}");
        assert_eq!(fs::read(&src).unwrap(), before, "source modified: {name}");
    }
}

#[test]
fn exact_dimension_modes() {
    let dir = tempdir().unwrap();
    let src = save(dir.path(), "a.png", &gradient(400, 200));
    for mode in [ResizeMode::Exact, ResizeMode::Fill, ResizeMode::Stretch] {
        let dst = dir.path().join("o.out");
        process_file(&src, &dst, &ProcessOptions { mode, ..fit(100, 100) }).unwrap();
        assert_eq!(dims(&dst), (100, 100), "{mode:?}");
        let alpha_at_top = open(&dst).to_rgba8().get_pixel(50, 2).0[3];
        // Only Exact letterboxes; transparent padding on PNG.
        assert_eq!(alpha_at_top, if mode == ResizeMode::Exact { 0 } else { 255 }, "{mode:?}");
    }
}

#[test]
fn transparency_is_preserved_and_jpeg_flattens_with_warning() {
    let dir = tempdir().unwrap();
    let img: DynamicImage = RgbaImage::from_fn(200, 100, |x, _| {
        if x < 100 { Rgba([255, 0, 0, 0]) } else { Rgba([0, 0, 255, 255]) }
    })
    .into();
    for name in ["t.png", "t.webp", "t.tiff", "t.bmp"] {
        let src = save(dir.path(), name, &img);
        let dst = dir.path().join("o.out");
        process_file(&src, &dst, &fit(100, 100)).unwrap();
        let out = open(&dst).to_rgba8();
        assert_eq!(out.get_pixel(5, 25).0[3], 0, "{name}");
        assert_eq!(out.get_pixel(95, 25).0[3], 255, "{name}");
    }
    let src = save(dir.path(), "t.png", &img);
    let dst = dir.path().join("o.out");
    let options = ProcessOptions { format: OutputFormat::Jpeg, ..fit(100, 100) };
    let out = process_file(&src, &dst, &options).unwrap();
    assert!(out.warnings.iter().any(|w| w.contains("flattened")));
    assert!(open(&dst).to_rgb8().get_pixel(5, 25).0.iter().all(|&c| c > 245));
}

#[test]
fn exif_orientation_is_applied_and_metadata_survives() {
    let dir = tempdir().unwrap();
    // Stored 80x40, orientation 6 => displayed 40x80.
    let src = jpeg_with_meta(dir.path(), "rot.jpg", 80, 40, 6);
    let item = inspect(1, &discover(&[src.clone()], false).files[0]);
    assert_eq!((item.width, item.height), (40, 80));

    for format in [OutputFormat::Same, OutputFormat::Webp, OutputFormat::Png] {
        let dst = dir.path().join("o.out");
        let out = process_file(&src, &dst, &ProcessOptions { format, ..fit(20, 40) }).unwrap();
        assert_eq!((out.width, out.height), (20, 40), "{format:?}");
        let (exif, icc) = read_meta(&dst);
        let exif = exif.expect("exif kept");
        assert_eq!(
            image::metadata::Orientation::from_exif_chunk(&exif),
            Some(image::metadata::Orientation::NoTransforms),
            "{format:?}"
        );
        assert!(exif.windows(7).any(|w| w == b"tester!"));
        assert_eq!(icc, Some(fake_icc()), "{format:?}");
    }

    let dst = dir.path().join("s.out");
    let strip = ProcessOptions { preserve_metadata: false, preserve_icc: false, ..fit(20, 40) };
    process_file(&src, &dst, &strip).unwrap();
    assert_eq!(read_meta(&dst), (None, None));
}

#[test]
fn unchanged_images_are_not_recompressed() {
    let dir = tempdir().unwrap();
    let src = jpeg_with_meta(dir.path(), "same.jpg", 100, 60, 1);
    let dst = dir.path().join("o.out");
    let out = process_file(&src, &dst, &fit(1920, 1080)).unwrap();
    assert!(out.copied);
    assert_eq!(fs::read(&src).unwrap(), fs::read(&dst).unwrap());
    let options = ProcessOptions { copy_unchanged: false, jpeg_quality: 20, ..fit(1920, 1080) };
    let out = process_file(&src, &dst, &options).unwrap();
    assert!(!out.copied && out.size < fs::metadata(&src).unwrap().len());
}

#[test]
fn quality_controls_output_size() {
    let dir = tempdir().unwrap();
    let noisy: DynamicImage = RgbImage::from_fn(300, 300, |x, y| {
        let n = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)) % 256;
        Rgb([n as u8, (x % 256) as u8, (y % 256) as u8])
    })
    .into();
    for name in ["n.jpg", "n.webp"] {
        let src = save(dir.path(), name, &noisy);
        // The WebP test input is lossless, so convert from PNG for a lossy run.
        let src = if name.ends_with("webp") { save(dir.path(), "n.png", &noisy) } else { src };
        let format = if name.ends_with("webp") { OutputFormat::Webp } else { OutputFormat::Jpeg };
        let size = |q: u8| {
            let dst = dir.path().join("q.out");
            let o = ProcessOptions { format, jpeg_quality: q, webp_quality: q, ..fit(200, 200) };
            process_file(&src, &dst, &o).unwrap().size
        };
        assert!(size(10) < size(95), "{name}");
    }
}

#[test]
fn corrupted_and_unsupported_files_are_skipped() {
    let dir = tempdir().unwrap();
    let good = save(dir.path(), "good.jpg", &gradient(300, 300));
    let bytes = fs::read(&good).unwrap();
    for (name, data) in [
        ("garbage.jpg", b"not an image at all".to_vec()),
        ("empty.png", vec![]),
        ("truncated.jpg", bytes[..bytes.len() / 2].to_vec()),
    ] {
        let p = dir.path().join(name);
        fs::write(&p, data).unwrap();
        let dst = dir.path().join("o.out");
        assert!(matches!(process_file(&p, &dst, &fit(50, 50)), Err(ProcessError::Skip(_))), "{name}");
        assert!(!dst.exists());
    }
}

#[test]
fn extension_mismatch_keeps_name_and_content_format() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("really-a-png.jpg");
    gradient(100, 100).save_with_format(&p, ImageFormat::Png).unwrap();
    let dst = dir.path().join("o.out");
    let out = process_file(&p, &dst, &fit(50, 50)).unwrap();
    assert_eq!(out.format, "png");
    assert!(!out.warnings.is_empty());
}

#[test]
fn filenames_are_preserved_and_collisions_never_rename() {
    let dir = tempdir().unwrap();
    for folder in ["shoes", "bags", "hats"] {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
        save(&dir.path().join(folder), "product-001.jpg", &gradient(10, 10));
    }
    // Differs only by case: the same name as far as Windows is concerned.
    fs::rename(dir.path().join("hats/product-001.jpg"), dir.path().join("hats/Product-001.JPG")).unwrap();
    let found = discover(&["shoes", "bags", "hats"].map(|f| dir.path().join(f)), true);
    let items: Vec<_> = found.files.iter().enumerate().map(|(i, f)| inspect(i as u64, f)).collect();

    let mut flat = Allocator::default();
    let names: Vec<_> = items.iter().map(|i| flat.allocate(i, None, false)).collect();
    assert_eq!(names[0], "product-001.jpg");
    assert_eq!(flat.collisions, 2);
    for (name, item) in names.iter().zip(&items) {
        assert_eq!(name.rsplit('/').next().unwrap(), item.name, "file name altered");
    }
    let unique: std::collections::HashSet<_> = names.iter().map(|n| n.to_lowercase()).collect();
    assert_eq!(unique.len(), 3);

    let mut nested = Allocator::default();
    let names: Vec<_> = items.iter().map(|i| nested.allocate(i, None, true)).collect();
    assert!(names.contains(&"shoes/product-001.jpg".to_string()));
    assert_eq!(nested.collisions, 0);

    let mut converted = Allocator::default();
    assert_eq!(converted.allocate(&items[0], Some("webp"), false), "product-001.webp");
}

#[test]
fn folder_scan_recursion_is_optional() {
    let dir = tempdir().unwrap();
    fs::create_dir_all(dir.path().join("sub/deeper")).unwrap();
    save(dir.path(), "a.jpg", &gradient(5, 5));
    save(&dir.path().join("sub/deeper"), "b.png", &gradient(5, 5));
    fs::write(dir.path().join("notes.txt"), "x").unwrap();
    let flat = discover(&[dir.path().to_path_buf()], false);
    assert_eq!((flat.files.len(), flat.unsupported), (1, 1));
    assert_eq!(discover(&[dir.path().to_path_buf()], true).files.len(), 2);
}

#[test]
fn zip_is_complete_byte_exact_and_never_overwrites() {
    let dir = tempdir().unwrap();
    let mut entries = vec![];
    for i in 0..25 {
        let p = save(dir.path(), &format!("f{i}.png"), &gradient(30 + i, 20));
        entries.push(Entry { size: fs::metadata(&p).unwrap().len(), name: format!("nested/é-{i}.png"), source: p });
    }
    let dest = export::unused_path(dir.path(), "out", "zip");
    export::write_zip(&dest, &entries, true, Some((2026, 5, 4, 13, 30, 0)), |_| {}).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(&dest).unwrap()).unwrap();
    assert_eq!(zip.len(), 25);
    for e in &entries {
        let mut data = vec![];
        zip.by_name(&e.name).unwrap().read_to_end(&mut data).unwrap();
        assert_eq!(data, fs::read(&e.source).unwrap());
    }
    assert_eq!(zip.by_index(0).unwrap().last_modified().unwrap().year(), 2026);
    assert!(export::write_zip(&dest, &entries, true, None, |_| {}).is_err());
    assert_eq!(export::unused_path(dir.path(), "out", "zip"), dir.path().join("out (2).zip"));
    assert!(!dest.with_extension("partial").exists());

    // Damage a stored byte: verification must notice.
    let mut bytes = fs::read(&dest).unwrap();
    bytes[80] ^= 0xFF;
    let bad = dir.path().join("bad.zip");
    fs::write(&bad, bytes).unwrap();
    assert!(export::verify_zip(&bad, 25).is_err());
}

#[test]
fn csv_is_escaped() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("r.csv");
    export::write_csv(&p, &["file", "n"], &[vec!["=HYPERLINK(1),\"x\"".into(), "-5".into()]]).unwrap();
    let text = fs::read_to_string(&p).unwrap();
    assert!(text.contains("\"'=HYPERLINK(1),\"\"x\"\"\",-5"));
}

fn run(jobs: Vec<Job>, options: ProcessOptions, concurrency: usize) -> (engine::Handle, mpsc::Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let config = Config { concurrency, retries: 2, memory_budget: 256 << 20 };
    let handle = engine::start(jobs, options, config, move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    (handle, rx)
}

fn collect(rx: &mpsc::Receiver<Event>) -> (Vec<(u64, FileResult)>, bool) {
    let mut results = vec![];
    loop {
        match rx.recv_timeout(Duration::from_secs(300)).expect("engine stalled") {
            Event::Finished(id, r) => results.push((id, r)),
            Event::Done { cancelled } => return (results, cancelled),
            Event::Started(_) => {}
        }
    }
}

#[test]
fn large_batch_with_failures_completes() {
    let dir = tempdir().unwrap();
    let src = save(dir.path(), "a.jpg", &gradient(320, 240));
    let bad = dir.path().join("bad.jpg");
    fs::write(&bad, b"nope").unwrap();
    let count: u64 = std::env::var("BATCH").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
    let jobs: Vec<Job> = (0..count)
        .map(|id| Job {
            id,
            src: match id % 100 {
                7 => bad.clone(),
                9 => dir.path().join("missing.jpg"),
                _ => src.clone(),
            },
            dst: dir.path().join(format!("{id}.out")),
            cost: 320 * 240 * 12,
        })
        .collect();
    let (_h, rx) = run(jobs, fit(100, 100), 8);
    let (results, cancelled) = collect(&rx);
    assert!(!cancelled);
    assert_eq!(results.len() as u64, count);
    let n = |s: Status| results.iter().filter(|r| r.1.status == s).count() as u64;
    assert_eq!(n(Status::Skipped), count / 100);
    assert_eq!(n(Status::Failed), count / 100);
    assert_eq!(n(Status::Done), count - 2 * (count / 100));
    // Unreadable files were retried; corrupted ones were not.
    assert!(results.iter().all(|r| r.1.status != Status::Failed || r.1.attempts == 3));
    assert!(results.iter().all(|r| r.1.status != Status::Skipped || r.1.attempts == 1));
}

#[test]
fn pause_resume_and_cancel() {
    let dir = tempdir().unwrap();
    let src = save(dir.path(), "a.png", &gradient(600, 400));
    let jobs = |n: u64| -> Vec<Job> {
        (0..n).map(|id| Job { id, src: src.clone(), dst: dir.path().join(format!("{id}.out")), cost: 1 }).collect()
    };
    let (h, rx) = run(jobs(200), fit(300, 300), 2);
    h.pause();
    std::thread::sleep(Duration::from_millis(1500));
    while rx.try_recv().is_ok() {}
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "work continued while paused");
    h.resume();
    assert!(rx.recv_timeout(Duration::from_secs(60)).is_ok());
    h.cancel();
    let (results, cancelled) = collect(&rx);
    assert!(cancelled);
    assert!(results.iter().any(|r| r.1.status == Status::Cancelled));
}

#[test]
fn session_recovers_after_interruption() {
    let dir = tempdir().unwrap();
    let (data, cache) = (dir.path().join("data"), dir.path().join("cache"));
    let src = save(dir.path(), "a.jpg", &gradient(50, 50));
    {
        let mut s = Session::load(&data, &cache).unwrap();
        for id in 0..3 {
            s.items.insert(id, inspect(id, &discover(&[src.clone()], false).files[0]));
            s.items.get_mut(&id).unwrap().id = id;
        }
        s.next_id = 3;
        s.batch_running = true;
        s.save_library().unwrap();
        let mut done = FileResult::empty(Status::Done);
        done.out_size = 4;
        fs::write(s.staged(0), b"data").unwrap();
        s.record(0, done.clone());
        s.record(1, done); // its staged file never made it to disk
        fs::write(s.staging.join("2.partial"), b"half").unwrap();
    }
    fs::OpenOptions::new().append(true).open(data.join("results.jsonl"))
        .and_then(|mut f| std::io::Write::write_all(&mut f, b"[2,{\"status\":\"do"))
        .unwrap();
    let s = Session::load(&data, &cache).unwrap();
    assert!(s.batch_running);
    assert_eq!(s.items.len(), 3);
    assert_eq!(s.results.keys().copied().collect::<Vec<_>>(), vec![0]);
    assert!(!s.staging.join("2.partial").exists());
}

#[test]
fn thumbnails_are_small_oriented_and_cached() {
    let dir = tempdir().unwrap();
    let src = jpeg_with_meta(dir.path(), "rot.jpg", 800, 400, 6);
    let t = thumbs::thumbnail(&src, &dir.path().join("thumbs")).unwrap();
    assert_eq!(dims(&t), (96, 192));
    assert_eq!(t, thumbs::thumbnail(&src, &dir.path().join("thumbs")).unwrap());
}

#[test]
fn webp_metadata_container_is_valid() {
    let base = {
        let mut c = Cursor::new(vec![]);
        gradient(9, 7).write_to(&mut c, ImageFormat::WebP).unwrap();
        c.into_inner()
    };
    let out = metadata::webp_with_metadata(base, (9, 7), false, Some(&fake_icc()), Some(&exif_block(1)));
    assert_eq!(metadata::webp_chunk(&out, b"ICCP").unwrap(), &fake_icc()[..]);
    assert_eq!(image::load_from_memory(&out).unwrap().to_rgb8().dimensions(), (9, 7));
}
