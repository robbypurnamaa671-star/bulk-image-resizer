use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ResizeMode {
    /// Keep dimensions (optimize / convert only).
    Original,
    /// Fit inside the box, aspect preserved; one side may be smaller.
    Fit,
    /// Output canvas is exactly W x H; image is fitted and padded.
    Exact,
    /// Fill W x H and crop the overflow from the center.
    Fill,
    /// Force W x H, distorting if needed. Only ever used when chosen explicitly.
    Stretch,
    Percent,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Same,
    Jpeg,
    Png,
    Webp,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProcessOptions {
    pub mode: ResizeMode,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub percent: f64,
    pub allow_upscale: bool,
    /// `#rrggbb`, used for padding and for flattening transparency into JPEG.
    pub background: String,
    pub transparent_padding: bool,
    pub format: OutputFormat,
    pub jpeg_quality: u8,
    pub webp_quality: u8,
    pub webp_lossless: bool,
    /// oxipng preset, 0..=6
    pub png_level: u8,
    pub preserve_metadata: bool,
    pub preserve_icc: bool,
    /// Copy the source bytes when nothing about the image would change.
    pub copy_unchanged: bool,
}

impl Default for ProcessOptions {
    fn default() -> Self {
        Self {
            mode: ResizeMode::Fit,
            width: Some(1920),
            height: Some(1080),
            percent: 50.0,
            allow_upscale: false,
            background: "#ffffff".into(),
            transparent_padding: true,
            format: OutputFormat::Same,
            jpeg_quality: 85,
            webp_quality: 82,
            webp_lossless: false,
            png_level: 2,
            preserve_metadata: true,
            preserve_icc: true,
            copy_unchanged: true,
        }
    }
}

impl ProcessOptions {
    pub fn validate(&self) -> Result<(), String> {
        const MAX: u32 = 30_000;
        for d in [self.width, self.height].into_iter().flatten() {
            if d == 0 || d > MAX {
                return Err(format!("Dimensions must be between 1 and {MAX} pixels"));
            }
        }
        match self.mode {
            ResizeMode::Fit if self.width.is_none() && self.height.is_none() => {
                Err("Enter a width, a height, or both".into())
            }
            ResizeMode::Exact | ResizeMode::Fill | ResizeMode::Stretch
                if self.width.is_none() || self.height.is_none() =>
            {
                Err("This resize mode needs both width and height".into())
            }
            ResizeMode::Percent if !(self.percent >= 1.0 && self.percent <= 1000.0) => {
                Err("Percentage must be between 1 and 1000".into())
            }
            _ => Ok(()),
        }
    }

    /// Stable fingerprint, so results made with older settings can be flagged.
    pub fn signature(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        let mut h: u64 = 0xcbf29ce484222325;
        for b in json.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u64,
    pub path: String,
    pub name: String,
    /// Folder relative to the imported root (including the root's own name), `/` separated.
    pub rel_dir: String,
    pub format: String,
    /// Dimensions as displayed, i.e. after EXIF orientation.
    pub width: u32,
    pub height: u32,
    pub size: u64,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pending,
    Processing,
    Done,
    Failed,
    Skipped,
    Cancelled,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileResult {
    pub status: Status,
    pub out_format: Option<String>,
    pub out_width: u32,
    pub out_height: u32,
    pub out_size: u64,
    pub attempts: u32,
    pub copied: bool,
    /// The user asked for a different output format, so the extension changes.
    #[serde(default)]
    pub converted: bool,
    pub warnings: Vec<String>,
    pub error: Option<String>,
    pub signature: String,
}

impl FileResult {
    pub fn empty(status: Status) -> Self {
        Self {
            status,
            out_format: None,
            out_width: 0,
            out_height: 0,
            out_size: 0,
            attempts: 0,
            copied: false,
            converted: false,
            warnings: vec![],
            error: None,
            signature: String::new(),
        }
    }
}
