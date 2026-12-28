//! Pure sizing math.

use crate::types::{ProcessOptions, ResizeMode};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    /// Source region that is sampled: x, y, width, height.
    pub crop: (f64, f64, f64, f64),
    /// Size the cropped region is resampled to.
    pub resized: (u32, u32),
    /// Final canvas size; larger than `resized` only for padded output.
    pub canvas: (u32, u32),
}

impl Plan {
    pub fn is_identity(&self, w: u32, h: u32) -> bool {
        self.resized == (w, h)
            && self.canvas == (w, h)
            && self.crop == (0.0, 0.0, w as f64, h as f64)
    }
}

fn px(v: f64) -> u32 {
    v.round().max(1.0) as u32
}

pub fn plan(sw: u32, sh: u32, o: &ProcessOptions) -> Plan {
    let (fw, fh) = (sw as f64, sh as f64);
    let full = (0.0, 0.0, fw, fh);
    let same = Plan { crop: full, resized: (sw, sh), canvas: (sw, sh) };
    let cap = |s: f64| if o.allow_upscale { s } else { s.min(1.0) };
    let scaled = |s: f64, max: (Option<u32>, Option<u32>)| {
        let mut w = px(fw * s);
        let mut h = px(fh * s);
        if let Some(m) = max.0 {
            w = w.min(m);
        }
        if let Some(m) = max.1 {
            h = h.min(m);
        }
        (w, h)
    };

    match o.mode {
        ResizeMode::Original => same,
        ResizeMode::Percent => {
            let size = scaled(o.percent / 100.0, (None, None));
            Plan { crop: full, resized: size, canvas: size }
        }
        ResizeMode::Fit => {
            let sx = o.width.map(|w| w as f64 / fw).unwrap_or(f64::INFINITY);
            let sy = o.height.map(|h| h as f64 / fh).unwrap_or(f64::INFINITY);
            let s = sx.min(sy);
            if !s.is_finite() {
                return same;
            }
            let size = scaled(cap(s), (o.width, o.height));
            Plan { crop: full, resized: size, canvas: size }
        }
        ResizeMode::Exact => {
            let (Some(w), Some(h)) = (o.width, o.height) else { return same };
            let s = cap((w as f64 / fw).min(h as f64 / fh));
            Plan { crop: full, resized: scaled(s, (Some(w), Some(h))), canvas: (w, h) }
        }
        ResizeMode::Stretch => {
            let (Some(w), Some(h)) = (o.width, o.height) else { return same };
            Plan { crop: full, resized: (w, h), canvas: (w, h) }
        }
        ResizeMode::Fill => {
            let (Some(w), Some(h)) = (o.width, o.height) else { return same };
            let need = (w as f64 / fw).max(h as f64 / fh);
            // Largest centered region of the source with the target's aspect.
            let cw = (w as f64 / need).min(fw);
            let ch = (h as f64 / need).min(fh);
            let crop = ((fw - cw) / 2.0, (fh - ch) / 2.0, cw, ch);
            let size = if need > 1.0 && !o.allow_upscale { (px(cw), px(ch)) } else { (w, h) };
            Plan { crop, resized: size, canvas: size }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(mode: ResizeMode, w: Option<u32>, h: Option<u32>) -> ProcessOptions {
        ProcessOptions { mode, width: w, height: h, ..Default::default() }
    }

    #[test]
    fn fit_preserves_aspect() {
        let p = plan(4000, 3000, &opts(ResizeMode::Fit, Some(1920), Some(1080)));
        assert_eq!(p.canvas, (1440, 1080));
        let p = plan(4000, 3000, &opts(ResizeMode::Fit, Some(1000), None));
        assert_eq!(p.canvas, (1000, 750));
    }

    #[test]
    fn no_upscale_by_default() {
        let p = plan(100, 50, &opts(ResizeMode::Fit, Some(1000), Some(1000)));
        assert!(p.is_identity(100, 50));
    }

    #[test]
    fn exact_pads_instead_of_distorting() {
        let p = plan(4000, 3000, &opts(ResizeMode::Exact, Some(1000), Some(1000)));
        assert_eq!(p.canvas, (1000, 1000));
        assert_eq!(p.resized, (1000, 750));
    }

    #[test]
    fn fill_crops_centered() {
        let p = plan(4000, 3000, &opts(ResizeMode::Fill, Some(1000), Some(1000)));
        assert_eq!(p.resized, (1000, 1000));
        assert_eq!(p.crop, (500.0, 0.0, 3000.0, 3000.0));
    }

    #[test]
    fn stretch_and_percent() {
        assert_eq!(plan(40, 30, &opts(ResizeMode::Stretch, Some(7), Some(9))).canvas, (7, 9));
        let mut o = opts(ResizeMode::Percent, None, None);
        o.percent = 25.0;
        assert_eq!(plan(400, 300, &o).canvas, (100, 75));
    }

    #[test]
    fn extreme_aspect_never_hits_zero() {
        let p = plan(10_000, 1, &opts(ResizeMode::Fit, Some(100), Some(100)));
        assert_eq!(p.canvas, (100, 1));
    }
}
