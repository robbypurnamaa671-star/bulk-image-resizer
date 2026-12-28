//! EXIF / ICC handling and lightweight container checks.

/// Make EXIF safe to attach to re-encoded pixels: orientation becomes 1 (the
/// pixels are already rotated) and the stale embedded thumbnail is unlinked.
pub fn normalize_exif(mut exif: Vec<u8>) -> Vec<u8> {
    let _ = image::metadata::Orientation::remove_from_exif_chunk(&mut exif);
    unlink_thumbnail(&mut exif);
    exif
}

fn unlink_thumbnail(exif: &mut [u8]) -> Option<()> {
    let le = match exif.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |d: &[u8], at: usize| -> Option<u16> {
        let b: [u8; 2] = d.get(at..at + 2)?.try_into().ok()?;
        Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let u32_at = |d: &[u8], at: usize| -> Option<u32> {
        let b: [u8; 4] = d.get(at..at + 4)?.try_into().ok()?;
        Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    };
    let ifd0 = u32_at(exif, 4)? as usize;
    let entries = u16_at(exif, ifd0)? as usize;
    let next = ifd0 + 2 + entries * 12;
    exif.get_mut(next..next + 4)?.fill(0);
    Some(())
}

/// True when an ICC profile's color space matches the pixels being written.
pub fn icc_matches(icc: &[u8], gray: bool) -> bool {
    icc.get(16..20) == Some(if gray { b"GRAY" } else { b"RGB " })
}

/// A truncated JPEG can still "decode" into a half-grey picture, so require an
/// end-of-image marker after the first scan.
pub fn jpeg_is_complete(data: &[u8]) -> bool {
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return false;
        }
        let marker = data[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if marker == 0xDA {
            let start = (i + 2 + len).min(data.len());
            return data[start..].windows(2).any(|w| w == [0xFF, 0xD9]);
        }
        i += 2 + len;
    }
    false
}

/// Classic TIFF with more than one page (saving one page would lose data).
pub fn tiff_is_multipage(d: &[u8]) -> bool {
    let check = || -> Option<bool> {
        let le = d.get(0..2)? == b"II";
        let u16_at = |at: usize| -> Option<u16> {
            let b: [u8; 2] = d.get(at..at.checked_add(2)?)?.try_into().ok()?;
            Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
        };
        let u32_at = |at: usize| -> Option<u32> {
            let b: [u8; 4] = d.get(at..at.checked_add(4)?)?.try_into().ok()?;
            Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
        };
        if u16_at(2)? != 42 {
            return Some(false);
        }
        let ifd0 = u32_at(4)? as usize;
        let n = u16_at(ifd0)? as usize;
        let next = u32_at(ifd0 + 2 + n * 12)? as usize;
        if next == 0 {
            return Some(false);
        }
        // A reduced-resolution page (NewSubfileType bit 0) is only a preview.
        let m = u16_at(next)? as usize;
        for e in 0..m {
            let at = next + 2 + e * 12;
            if u16_at(at)? == 254 && u32_at(at + 8)? & 1 == 1 {
                return Some(false);
            }
        }
        Some(true)
    };
    check().unwrap_or(false)
}

/// Find a chunk inside a WebP RIFF container.
pub fn webp_chunk<'a>(data: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    if data.get(0..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WEBP") {
        return None;
    }
    let mut i = 12;
    while i + 8 <= data.len() {
        let len = u32::from_le_bytes(data[i + 4..i + 8].try_into().ok()?) as usize;
        let end = (i + 8).checked_add(len)?;
        if &data[i..i + 4] == tag {
            return data.get(i + 8..end);
        }
        i = end + (len & 1);
    }
    None
}

/// Rewrite a simple libwebp stream as an extended (VP8X) file carrying ICC/EXIF.
pub fn webp_with_metadata(
    webp: Vec<u8>,
    (width, height): (u32, u32),
    has_alpha: bool,
    icc: Option<&[u8]>,
    exif: Option<&[u8]>,
) -> Vec<u8> {
    if icc.is_none() && exif.is_none() {
        return webp;
    }
    let push = |out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        if body.len() & 1 == 1 {
            out.push(0);
        }
    };
    let mut flags = 0u8;
    if icc.is_some() {
        flags |= 0x20;
    }
    if has_alpha {
        flags |= 0x10;
    }
    if exif.is_some() {
        flags |= 0x08;
    }
    let mut vp8x = vec![flags, 0, 0, 0];
    vp8x.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(height - 1).to_le_bytes()[..3]);

    let mut body = b"WEBP".to_vec();
    push(&mut body, b"VP8X", &vp8x);
    if let Some(icc) = icc {
        push(&mut body, b"ICCP", icc);
    }
    let mut i = 12;
    while i + 8 <= webp.len() {
        let tag: [u8; 4] = webp[i..i + 4].try_into().unwrap();
        let len = u32::from_le_bytes(webp[i + 4..i + 8].try_into().unwrap()) as usize;
        let end = (i + 8 + len).min(webp.len());
        if &tag != b"VP8X" {
            push(&mut body, &tag, &webp[i + 8..end]);
        }
        i = end + (len & 1);
    }
    if let Some(exif) = exif {
        push(&mut body, b"EXIF", exif);
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}
