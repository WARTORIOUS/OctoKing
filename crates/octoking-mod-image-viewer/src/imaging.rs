use std::fs;
use std::path::{Path, PathBuf};

use image::{DynamicImage, GenericImageView, ImageFormat, RgbImage, RgbaImage};

pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct LoadedImageMeta {
    pub file_size: u64,
    pub format_label: String,
    pub orig_width: u32,
    pub orig_height: u32,
}

pub fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| IMAGE_EXTENSIONS.iter().any(|allowed| ext.eq_ignore_ascii_case(allowed)))
        .unwrap_or(false)
}

/// Scans `path`'s parent directory on demand and returns a case-insensitively sorted list
/// of sibling image files plus the index of `path` within that list.
pub fn discover_sibling_images(path: &Path) -> (Vec<PathBuf>, usize) {
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };

    let mut siblings: Vec<PathBuf> = match fs::read_dir(parent) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_supported_image_path(p))
            .collect(),
        Err(_) => Vec::new(),
    };

    siblings.sort_by(|a, b| {
        let na = a
            .file_name()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let nb = b
            .file_name()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        na.cmp(&nb).then_with(|| a.cmp(b))
    });

    if let Some(pos) = find_path_index(&siblings, path) {
        return (siblings, pos);
    }

    // Fallback: include the target file if it wasn't matched (e.g. relative vs canonical difference)
    let fallback = path.to_path_buf();
    siblings.push(fallback);
    siblings.sort_by(|a, b| {
        let na = a
            .file_name()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let nb = b
            .file_name()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        na.cmp(&nb).then_with(|| a.cmp(b))
    });
    let pos = find_path_index(&siblings, path).unwrap_or(0);
    (siblings, pos)
}

fn find_path_index(list: &[PathBuf], target: &Path) -> Option<usize> {
    if let Some(idx) = list.iter().position(|p| p == target) {
        return Some(idx);
    }
    let target_canon = fs::canonicalize(target).ok();
    if let Some(ref tc) = target_canon {
        if let Some(idx) = list
            .iter()
            .position(|p| fs::canonicalize(p).ok().as_ref() == Some(tc))
        {
            return Some(idx);
        }
    }
    let target_name = target.file_name()?;
    list.iter()
        .position(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(target_name)))
}

pub fn load_image_rgba(path: &Path) -> Result<(RgbaImage, LoadedImageMeta), String> {
    let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let reader = image::ImageReader::open(path)
        .map_err(|e| format!("Could not open '{}': {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("Could not detect format of '{}': {e}", path.display()))?;

    let detected_format = reader.format();
    let dyn_img = reader
        .decode()
        .map_err(|e| format!("Could not decode '{}': {e}", path.display()))?;

    let (w, h) = dyn_img.dimensions();
    let rgba = dyn_img.to_rgba8();
    let format_label = format_name(detected_format, path);

    Ok((
        rgba,
        LoadedImageMeta {
            file_size,
            format_label,
            orig_width: w,
            orig_height: h,
        },
    ))
}

fn format_name(fmt: Option<ImageFormat>, path: &Path) -> String {
    match fmt {
        Some(ImageFormat::Png) => "PNG".to_string(),
        Some(ImageFormat::Jpeg) => "JPEG".to_string(),
        Some(ImageFormat::Bmp) => "BMP".to_string(),
        Some(ImageFormat::Gif) => "GIF".to_string(),
        Some(ImageFormat::WebP) => "WebP".to_string(),
        Some(other) => format!("{other:?}"),
        None => path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_uppercase())
            .unwrap_or_else(|| "Unknown".to_string()),
    }
}

pub fn rotate_90_cw(img: &RgbaImage) -> RgbaImage {
    image::imageops::rotate90(img)
}

pub fn rotate_90_ccw(img: &RgbaImage) -> RgbaImage {
    image::imageops::rotate270(img)
}

pub fn flip_horizontal(img: &RgbaImage) -> RgbaImage {
    image::imageops::flip_horizontal(img)
}

pub fn flip_vertical(img: &RgbaImage) -> RgbaImage {
    image::imageops::flip_vertical(img)
}

/// Clamps an arbitrary signed rectangle `(x0, y0) -> (x1, y1)` onto `(width, height)`
/// and returns `Some(ImageRect)` with at least 1x1 pixel if valid.
pub fn clamp_crop_rect(
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    img_width: u32,
    img_height: u32,
) -> Option<ImageRect> {
    if img_width == 0 || img_height == 0 {
        return None;
    }
    let max_x = img_width as i32;
    let max_y = img_height as i32;
    let left = x0.min(x1).clamp(0, max_x - 1);
    let top = y0.min(y1).clamp(0, max_y - 1);
    let right = x0.max(x1).clamp(left + 1, max_x);
    let bottom = y0.max(y1).clamp(top + 1, max_y);

    let w = (right - left) as u32;
    let h = (bottom - top) as u32;
    if w == 0 || h == 0 {
        return None;
    }
    Some(ImageRect {
        x: left as u32,
        y: top as u32,
        width: w,
        height: h,
    })
}

pub fn crop_image(img: &RgbaImage, rect: ImageRect) -> Option<RgbaImage> {
    let clamped = clamp_crop_rect(
        rect.x as i32,
        rect.y as i32,
        (rect.x + rect.width) as i32,
        (rect.y + rect.height) as i32,
        img.width(),
        img.height(),
    )?;
    Some(image::imageops::crop_imm(
        img,
        clamped.x,
        clamped.y,
        clamped.width,
        clamped.height,
    )
    .to_image())
}

/// Applies non-destructive brightness (`-100..=100`) and contrast (`-100..=100`)
/// to an RGBA image while preserving alpha.
pub fn apply_brightness_contrast(img: &RgbaImage, brightness: i32, contrast: i32) -> RgbaImage {
    let b_clamped = brightness.clamp(-100, 100);
    let c_clamped = contrast.clamp(-100, 100);
    if b_clamped == 0 && c_clamped == 0 {
        return img.clone();
    }

    // Build 256-entry LUT for fast, crisp per-channel adjustment
    let lut = build_bc_lut(b_clamped, c_clamped);
    let mut out = img.clone();
    for px in out.pixels_mut() {
        px[0] = lut[px[0] as usize];
        px[1] = lut[px[1] as usize];
        px[2] = lut[px[2] as usize];
    }
    out
}

pub fn build_bc_lut(brightness: i32, contrast: i32) -> [u8; 256] {
    let b = (brightness.clamp(-100, 100) as f32) * 2.55;
    // Standard Win98/GIMP-style contrast factor: ((100 + c) / 100)^2 for positive, linear for negative
    let c = contrast.clamp(-100, 100) as f32;
    let factor = if c >= 0.0 {
        let t = (100.0 + c) / 100.0;
        t * t
    } else {
        (100.0 + c) / 100.0
    };

    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let shifted = (i as f32) + b;
        let contrasted = (shifted - 128.0) * factor + 128.0;
        *slot = contrasted.round().clamp(0.0, 255.0) as u8;
    }
    lut
}

pub fn save_image_copy(img: &RgbaImage, path: &Path) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let format = match ext.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "bmp" => ImageFormat::Bmp,
        "webp" => ImageFormat::WebP,
        "gif" => ImageFormat::Gif,
        "" => return Err("Please provide a file extension (.png, .jpg, .bmp, .webp).".to_string()),
        other => {
            return Err(format!(
                "Unsupported output format '.{other}'. Use .png, .jpg, .bmp, or .webp."
            ))
        }
    };

    if matches!(format, ImageFormat::Jpeg | ImageFormat::Bmp) {
        // Composite over white if semi-transparent for clean JPEG/BMP output
        let mut rgb = RgbImage::new(img.width(), img.height());
        for (x, y, px) in img.enumerate_pixels() {
            let a = px[3] as f32 / 255.0;
            let inv = 1.0 - a;
            let r = (px[0] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
            let g = (px[1] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
            let b = (px[2] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
            rgb.put_pixel(x, y, image::Rgb([r, g, b]));
        }
        DynamicImage::ImageRgb8(rgb)
            .save_with_format(path, format)
            .map_err(|e| format!("Failed to save '{}': {e}", path.display()))
    } else {
        DynamicImage::ImageRgba8(img.clone())
            .save_with_format(path, format)
            .map_err(|e| format!("Failed to save '{}': {e}", path.display()))
    }
}

pub fn format_aspect_ratio(width: u32, height: u32) -> String {
    if width == 0 || height == 0 {
        return "-".to_string();
    }
    let g = gcd(width, height);
    let rw = width / g;
    let rh = height / g;
    let dec = width as f64 / height as f64;
    if rw <= 64 && rh <= 64 {
        format!("{rw}:{rh} ({dec:.2}:1)")
    } else {
        format!("{dec:.2}:1")
    }
}

pub fn orientation_label(width: u32, height: u32) -> &'static str {
    if width > height {
        "Landscape"
    } else if height > width {
        "Portrait"
    } else {
        "Square"
    }
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB ({} B)", bytes as f64 / 1024.0, bytes)
    } else {
        format!("{:.2} MB ({} B)", bytes as f64 / (1024.0 * 1024.0), bytes)
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}
