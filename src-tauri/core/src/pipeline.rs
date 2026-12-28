//! Process a single image: decode, orient, resample, encode. Never writes to the source.

use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;

use fast_image_resize as fir;
use image::codecs::{png, webp::WebPDecoder};
use image::metadata::Orientation;
use image::{ColorType, DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits, Rgba};

use crate::geometry::{plan, Plan};
use crate::metadata;
use crate::types::{OutputFormat, ProcessOptions};

pub const MAX_PIXELS: u64 = 250_000_000;

#[derive(Debug)]
pub enum ProcessError {
    /// Corrupted or unsupported input: retrying cannot help.
    Skip(String),
    /// I/O or other failure that may succeed on retry.
    Retry(String),
}

impl ProcessError {
    pub fn message(&self) -> &str {
        match self {
            Self::Skip(m) | Self::Retry(m) => m,
        }
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub format: &'static str,
    pub width: u32,
    pub height: u32,
    pub size: u64,
    pub copied: bool,
    pub warnings: Vec<String>,
}

pub fn format_name(f: ImageFormat) -> Option<&'static str> {
    Some(match f {
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::Png => "png",
        ImageFormat::WebP => "webp",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tiff",
        _ => return None,
    })
}

pub fn extension_format(name: &str) -> Option<&'static str> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "jpg" | "jpeg" => "jpeg",
        "png" => "png",
        "webp" => "webp",
        "bmp" => "bmp",
        "tif" | "tiff" => "tiff",
        _ => return None,
    })
}

fn skip(e: impl std::fmt::Display) -> ProcessError {
    ProcessError::Skip(format!("Corrupted or unsupported image: {e}"))
}
fn retry(e: impl std::fmt::Display) -> ProcessError {
    ProcessError::Retry(e.to_string())
}

pub fn parse_color(s: &str) -> [u8; 3] {
    let h = s.trim_start_matches('#');
    match (h.len(), u32::from_str_radix(h, 16)) {
        (6, Ok(v)) => [(v >> 16) as u8, (v >> 8) as u8, v as u8],
        _ => [255, 255, 255],
    }
}

/// Write through a temporary sibling so a crash never leaves a half file.
pub fn write_atomic(dst: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = dst.with_extension("partial");
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.flush()?;
        drop(f);
        fs::rename(&tmp, dst)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

struct Source {
    image: DynamicImage,
    orientation: Orientation,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
    cmyk: bool,
}

fn decode(data: &[u8], format: ImageFormat) -> Result<Source, ProcessError> {
    match format {
        ImageFormat::Jpeg if !metadata::jpeg_is_complete(data) => {
            return Err(skip("file is truncated"))
        }
        ImageFormat::Png => {
            let d = png::PngDecoder::new(Cursor::new(data)).map_err(skip)?;
            if d.is_apng().map_err(skip)? {
                return Err(ProcessError::Skip("Animated PNG is not supported (frames would be lost)".into()));
            }
        }
        ImageFormat::WebP => {
            let d = WebPDecoder::new(Cursor::new(data)).map_err(skip)?;
            if d.has_animation() {
                return Err(ProcessError::Skip("Animated WebP is not supported (frames would be lost)".into()));
            }
        }
        ImageFormat::Tiff if metadata::tiff_is_multipage(data) => {
            return Err(ProcessError::Skip("Multi-page TIFF is not supported (pages would be lost)".into()));
        }
        _ => {}
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(2 << 30);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(skip)?;
    let (w, h) = decoder.dimensions();
    if w as u64 * h as u64 > MAX_PIXELS {
        return Err(ProcessError::Skip(format!("Image is too large ({w}x{h}); the limit is 250 megapixels")));
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let icc = decoder.icc_profile().ok().flatten();
    let exif = decoder.exif_metadata().ok().flatten();
    let cmyk = matches!(decoder.original_color_type(), ExtendedColorType::Cmyk8 | ExtendedColorType::Cmyk16);
    let image = DynamicImage::from_decoder(decoder).map_err(skip)?;
    Ok(Source { image, orientation, icc, exif, cmyk })
}

pub fn resample(src: &DynamicImage, p: &Plan) -> Result<DynamicImage, String> {
    let mut dst = DynamicImage::new(p.resized.0, p.resized.1, src.color());
    let options = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3))
        .crop(p.crop.0, p.crop.1, p.crop.2, p.crop.3);
    fir::Resizer::new().resize(src, &mut dst, &options).map_err(|e| e.to_string())?;
    Ok(dst)
}

fn has_transparency(img: &DynamicImage) -> bool {
    match img {
        DynamicImage::ImageLumaA8(b) => b.pixels().any(|p| p.0[1] != u8::MAX),
        DynamicImage::ImageRgba8(b) => b.pixels().any(|p| p.0[3] != u8::MAX),
        DynamicImage::ImageLumaA16(b) => b.pixels().any(|p| p.0[1] != u16::MAX),
        DynamicImage::ImageRgba16(b) => b.pixels().any(|p| p.0[3] != u16::MAX),
        _ => false,
    }
}

fn is_16bit(c: ColorType) -> bool {
    matches!(c, ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16)
}

/// Center `img` on a canvas of the requested size.
fn pad(img: DynamicImage, canvas: (u32, u32), bg: [u8; 3], transparent: bool) -> DynamicImage {
    let color = img.color();
    let gray_bg = bg[0] == bg[1] && bg[1] == bg[2];
    let alpha = color.has_alpha() || transparent;
    let gray = !color.has_color() && (gray_bg || transparent);
    let target = match (is_16bit(color), gray, alpha) {
        (false, true, false) => ColorType::L8,
        (false, true, true) => ColorType::La8,
        (false, false, false) => ColorType::Rgb8,
        (false, false, true) => ColorType::Rgba8,
        (true, true, false) => ColorType::L16,
        (true, true, true) => ColorType::La16,
        (true, false, false) => ColorType::Rgb16,
        (true, false, true) => ColorType::Rgba16,
    };
    let fill = Rgba([bg[0], bg[1], bg[2], if transparent { 0 } else { 255 }]);
    let background = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(canvas.0, canvas.1, fill));
    let mut out = convert(&background, target);
    let top = convert(&img, target);
    let x = ((canvas.0 - img.width()) / 2) as i64;
    let y = ((canvas.1 - img.height()) / 2) as i64;
    image::imageops::replace(&mut out, &top, x, y);
    out
}

fn convert(img: &DynamicImage, c: ColorType) -> DynamicImage {
    match c {
        ColorType::L8 => img.to_luma8().into(),
        ColorType::La8 => img.to_luma_alpha8().into(),
        ColorType::Rgb8 => img.to_rgb8().into(),
        ColorType::Rgba8 => img.to_rgba8().into(),
        ColorType::L16 => img.to_luma16().into(),
        ColorType::La16 => img.to_luma_alpha16().into(),
        ColorType::Rgb16 => img.to_rgb16().into(),
        _ => img.to_rgba16().into(),
    }
}

fn flatten(img: &DynamicImage, bg: [u8; 3]) -> DynamicImage {
    let rgba = img.to_rgba8();
    let mut out = image::RgbImage::new(rgba.width(), rgba.height());
    for (s, d) in rgba.pixels().zip(out.pixels_mut()) {
        let a = s.0[3] as u32;
        for c in 0..3 {
            d.0[c] = ((s.0[c] as u32 * a + bg[c] as u32 * (255 - a) + 127) / 255) as u8;
        }
    }
    if img.color().has_color() {
        out.into()
    } else {
        DynamicImage::ImageRgb8(out).to_luma8().into()
    }
}

struct Attach {
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
}

fn optimize_png(data: Vec<u8>, level: u8) -> Vec<u8> {
    let options = oxipng::Options::from_preset(level.min(6));
    match oxipng::optimize_from_memory(&data, &options) {
        Ok(out) if out.len() < data.len() => out,
        _ => data,
    }
}

fn encode(
    img: DynamicImage,
    target: &'static str,
    o: &ProcessOptions,
    webp_lossless: bool,
    mut meta: Attach,
    warnings: &mut Vec<String>,
) -> Result<Vec<u8>, ProcessError> {
    let bg = parse_color(&o.background);
    let gray = !img.color().has_color() && target != "webp";
    if let Some(icc) = &meta.icc {
        if !metadata::icc_matches(icc, gray) {
            meta.icc = None;
            warnings.push("Color profile does not match the output color space and was not embedded".into());
        }
    }
    let (w, h) = (img.width(), img.height());
    match target {
        "jpeg" => {
            if w > u16::MAX as u32 || h > u16::MAX as u32 {
                return Err(ProcessError::Skip("JPEG cannot exceed 65535 pixels per side".into()));
            }
            let img = if img.color().has_alpha() {
                if has_transparency(&img) {
                    warnings.push("Transparency flattened onto the background color (JPEG has no alpha)".into());
                }
                flatten(&img, bg)
            } else {
                img
            };
            let quality = o.jpeg_quality.clamp(1, 100);
            let mut out = Vec::new();
            let mut enc = jpeg_encoder::Encoder::new(&mut out, quality);
            enc.set_optimized_huffman_tables(true);
            enc.set_progressive(true);
            enc.set_sampling_factor(if quality >= 90 {
                jpeg_encoder::SamplingFactor::F_1_1
            } else {
                jpeg_encoder::SamplingFactor::F_2_2
            });
            if let Some(icc) = &meta.icc {
                enc.add_icc_profile(icc).map_err(retry)?;
            }
            if let Some(exif) = meta.exif {
                let mut segment = b"Exif\0\0".to_vec();
                segment.extend_from_slice(&exif);
                if segment.len() <= 65533 {
                    enc.add_app_segment(1, &segment).map_err(retry)?;
                } else {
                    warnings.push("EXIF block is too large for JPEG and was dropped".into());
                }
            }
            if img.color().has_color() {
                enc.encode(img.to_rgb8().as_raw(), w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
            } else {
                enc.encode(img.to_luma8().as_raw(), w as u16, h as u16, jpeg_encoder::ColorType::Luma)
            }
            .map_err(retry)?;
            Ok(out)
        }
        "png" => {
            let mut out = Vec::new();
            let mut enc = png::PngEncoder::new(&mut out);
            if let Some(icc) = meta.icc {
                enc.set_icc_profile(icc).map_err(retry)?;
            }
            if let Some(exif) = meta.exif {
                enc.set_exif_metadata(exif).map_err(retry)?;
            }
            let img = match img.color() {
                ColorType::Rgb32F => img.to_rgb16().into(),
                ColorType::Rgba32F => img.to_rgba16().into(),
                _ => img,
            };
            img.write_with_encoder(enc).map_err(retry)?;
            drop(img);
            Ok(optimize_png(out, o.png_level))
        }
        "webp" => {
            if w > 16383 || h > 16383 {
                return Err(ProcessError::Skip("WebP cannot exceed 16383 pixels per side".into()));
            }
            let alpha = img.color().has_alpha();
            let quality = if webp_lossless { 75.0 } else { o.webp_quality.clamp(1, 100) as f32 };
            let memory = if alpha {
                webp::Encoder::from_rgba(img.to_rgba8().as_raw(), w, h).encode_simple(webp_lossless, quality)
            } else {
                webp::Encoder::from_rgb(img.to_rgb8().as_raw(), w, h).encode_simple(webp_lossless, quality)
            }
            .map_err(|e| ProcessError::Retry(format!("WebP encoding failed: {e:?}")))?;
            Ok(metadata::webp_with_metadata(memory.to_vec(), (w, h), alpha, meta.icc.as_deref(), meta.exif.as_deref()))
        }
        "bmp" => {
            let img: DynamicImage = match img.color() {
                c if c.has_alpha() => img.to_rgba8().into(),
                c if c.has_color() => img.to_rgb8().into(),
                _ => img.to_luma8().into(),
            };
            let mut out = Cursor::new(Vec::new());
            img.write_to(&mut out, ImageFormat::Bmp).map_err(retry)?;
            Ok(out.into_inner())
        }
        _ => {
            let mut out = Cursor::new(Vec::new());
            let mut enc = image::codecs::tiff::TiffEncoder::new(&mut out);
            if let Some(icc) = meta.icc {
                enc.set_icc_profile(icc).map_err(retry)?;
            }
            img.write_with_encoder(enc).map_err(retry)?;
            Ok(out.into_inner())
        }
    }
}

/// Process `src` and write the result to `dst` (a staging file, never the source).
pub fn process_file(src: &Path, dst: &Path, o: &ProcessOptions) -> Result<Outcome, ProcessError> {
    let data = fs::read(src).map_err(|e| ProcessError::Retry(format!("Cannot read file: {e}")))?;
    let format = image::guess_format(&data).map_err(skip)?;
    let source_name = format_name(format).ok_or_else(|| skip("unsupported format"))?;
    let target = match o.format {
        OutputFormat::Same => source_name,
        OutputFormat::Jpeg => "jpeg",
        OutputFormat::Png => "png",
        OutputFormat::Webp => "webp",
    };
    let mut warnings = Vec::new();
    let file_name = src.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if o.format == OutputFormat::Same && extension_format(file_name) != Some(source_name) {
        warnings.push(format!(
            "The file extension does not match its content; it stays {} under the original name",
            source_name.to_uppercase()
        ));
    }

    let mut source = decode(&data, format)?;
    let webp_lossless =
        o.webp_lossless || (format == ImageFormat::WebP && metadata::webp_chunk(&data, b"VP8L").is_some());
    source.image.apply_orientation(source.orientation);
    let (sw, sh) = (source.image.width(), source.image.height());
    let p = plan(sw, sh, o);
    if p.canvas.0 as u64 * p.canvas.1 as u64 > MAX_PIXELS {
        return Err(ProcessError::Skip("Output would exceed 250 megapixels".into()));
    }

    let unchanged = o.copy_unchanged
        && target == source_name
        && source.orientation == Orientation::NoTransforms
        && p.is_identity(sw, sh)
        && (o.preserve_metadata || source.exif.is_none())
        && (o.preserve_icc || source.icc.is_none());

    let finish = |bytes: &[u8], w, h, copied, warnings| -> Result<Outcome, ProcessError> {
        write_atomic(dst, bytes).map_err(|e| ProcessError::Retry(format!("Cannot write output: {e}")))?;
        Ok(Outcome { format: target, width: w, height: h, size: bytes.len() as u64, copied, warnings })
    };

    if unchanged {
        drop(source);
        // PNG can still shrink losslessly without touching a single pixel.
        let data = if target == "png" { optimize_png(data, o.png_level) } else { data };
        return finish(&data, sw, sh, true, warnings);
    }
    drop(data);

    if source.cmyk {
        warnings.push("CMYK image converted to RGB without color management; check the colors".into());
        source.icc = None;
    }
    let mut img = source.image;
    if p.resized != (sw, sh) || p.crop != (0.0, 0.0, sw as f64, sh as f64) {
        img = resample(&img, &p).map_err(ProcessError::Retry)?;
    }
    if p.canvas != p.resized {
        let transparent = o.transparent_padding && target != "jpeg";
        img = pad(img, p.canvas, parse_color(&o.background), transparent);
    }
    let (w, h) = (img.width(), img.height());

    let meta = Attach {
        icc: if o.preserve_icc { source.icc } else { None },
        exif: if o.preserve_metadata { source.exif.map(metadata::normalize_exif) } else { None },
    };
    if matches!(target, "bmp" | "tiff") && meta.exif.is_some() {
        warnings.push(format!("EXIF metadata is not written to {} output", target.to_uppercase()));
    }
    let bytes = encode(img, target, o, webp_lossless, meta, &mut warnings)?;
    finish(&bytes, w, h, false, warnings)
}
