use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat, RgbaImage};

pub const DEFAULT_WIDTH: u32 = 800;
pub const DEFAULT_HEIGHT: u32 = 600;
pub const MAX_CANVAS_DIM: u32 = 4096;
pub const MAX_UNDO_STEPS: usize = 25;

pub type Rgba = [u8; 4];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelCanvas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl PixelCanvas {
    pub fn new(width: u32, height: u32, fill: Rgba) -> Self {
        let width = width.clamp(1, MAX_CANVAS_DIM);
        let height = height.clamp(1, MAX_CANVAS_DIM);
        let count = (width as usize) * (height as usize);
        let mut pixels = Vec::with_capacity(count * 4);
        for _ in 0..count {
            pixels.extend_from_slice(&fill);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("Canvas dimensions must be positive".to_string());
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Canvas dimensions overflow".to_string())?;
        if pixels.len() != expected {
            return Err(format!(
                "Pixel buffer length mismatch: got {}, expected {expected}",
                pixels.len()
            ));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height
    }

    #[inline]
    pub fn get_pixel(&self, x: i32, y: i32) -> Option<Rgba> {
        if !self.in_bounds(x, y) {
            return None;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Some([
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ])
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if !self.in_bounds(x, y) {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        self.pixels[idx..idx + 4].copy_from_slice(&color);
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, src: Rgba) {
        if src[3] == 0 || !self.in_bounds(x, y) {
            return;
        }
        if src[3] == 255 {
            self.set_pixel(x, y, src);
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let sa = src[3] as u16;
        let inv = 255 - sa;
        for c in 0..3 {
            let blended = (src[c] as u16 * sa + self.pixels[idx + c] as u16 * inv + 127) / 255;
            self.pixels[idx + c] = blended as u8;
        }
        let out_a = sa + ((self.pixels[idx + 3] as u16 * inv + 127) / 255);
        self.pixels[idx + 3] = out_a.min(255) as u8;
    }

    pub fn fill(&mut self, color: Rgba) {
        for chunk in self.pixels.chunks_exact_mut(4) {
            chunk.copy_from_slice(&color);
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width as i32);
        let y1 = (y + h).min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for py in y0..y1 {
            let row_start = ((py as usize) * (self.width as usize) + (x0 as usize)) * 4;
            let row_end = ((py as usize) * (self.width as usize) + (x1 as usize)) * 4;
            for chunk in self.pixels[row_start..row_end].chunks_exact_mut(4) {
                chunk.copy_from_slice(&color);
            }
        }
    }

    pub fn extract_rect(&self, x: i32, y: i32, w: u32, h: u32, fallback: Rgba) -> PixelCanvas {
        let mut out = PixelCanvas::new(w.max(1), h.max(1), fallback);
        for dy in 0..out.height as i32 {
            for dx in 0..out.width as i32 {
                if let Some(px) = self.get_pixel(x + dx, y + dy) {
                    out.set_pixel(dx, dy, px);
                }
            }
        }
        out
    }

    pub fn blit(&mut self, src: &PixelCanvas, dst_x: i32, dst_y: i32, skip_color: Option<Rgba>) {
        for sy in 0..src.height as i32 {
            let ty = dst_y + sy;
            if ty < 0 || ty >= self.height as i32 {
                continue;
            }
            for sx in 0..src.width as i32 {
                let tx = dst_x + sx;
                if tx < 0 || tx >= self.width as i32 {
                    continue;
                }
                if let Some(px) = src.get_pixel(sx, sy) {
                    if skip_color == Some(px) {
                        continue;
                    }
                    self.blend_pixel(tx, ty, px);
                }
            }
        }
    }

    pub fn flip_horizontal(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        for y in 0..h {
            let row = y * w * 4;
            for x in 0..(w / 2) {
                let a = row + x * 4;
                let b = row + (w - 1 - x) * 4;
                for c in 0..4 {
                    self.pixels.swap(a + c, b + c);
                }
            }
        }
    }

    pub fn flip_vertical(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        let row_bytes = w * 4;
        for y in 0..(h / 2) {
            let top = y * row_bytes;
            let bot = (h - 1 - y) * row_bytes;
            for i in 0..row_bytes {
                self.pixels.swap(top + i, bot + i);
            }
        }
    }

    pub fn rotate_90_cw(&mut self) {
        let old_w = self.width as usize;
        let old_h = self.height as usize;
        let new_w = old_h;
        let new_h = old_w;
        let mut rotated = vec![0u8; new_w * new_h * 4];
        for y in 0..old_h {
            for x in 0..old_w {
                let src_idx = (y * old_w + x) * 4;
                let nx = old_h - 1 - y;
                let ny = x;
                let dst_idx = (ny * new_w + nx) * 4;
                rotated[dst_idx..dst_idx + 4].copy_from_slice(&self.pixels[src_idx..src_idx + 4]);
            }
        }
        self.width = new_w as u32;
        self.height = new_h as u32;
        self.pixels = rotated;
    }

    pub fn invert_colors(&mut self) {
        for chunk in self.pixels.chunks_exact_mut(4) {
            chunk[0] = 255 - chunk[0];
            chunk[1] = 255 - chunk[1];
            chunk[2] = 255 - chunk[2];
        }
    }

    pub fn resize_crop_pad(&mut self, new_w: u32, new_h: u32, bg: Rgba) {
        let nw = new_w.clamp(1, MAX_CANVAS_DIM);
        let nh = new_h.clamp(1, MAX_CANVAS_DIM);
        let mut next = PixelCanvas::new(nw, nh, bg);
        let copy_w = self.width.min(nw) as i32;
        let copy_h = self.height.min(nh) as i32;
        for y in 0..copy_h {
            for x in 0..copy_w {
                if let Some(px) = self.get_pixel(x, y) {
                    next.set_pixel(x, y, px);
                }
            }
        }
        *self = next;
    }

    pub fn resize_nearest(&mut self, new_w: u32, new_h: u32) {
        let nw = new_w.clamp(1, MAX_CANVAS_DIM);
        let nh = new_h.clamp(1, MAX_CANVAS_DIM);
        let mut next = PixelCanvas::new(nw, nh, [255, 255, 255, 255]);
        for ny in 0..nh {
            let sy = ((ny as u64 * self.height as u64) / nh as u64) as i32;
            for nx in 0..nw {
                let sx = ((nx as u64 * self.width as u64) / nw as u64) as i32;
                if let Some(px) = self.get_pixel(sx, sy) {
                    next.set_pixel(nx as i32, ny as i32, px);
                }
            }
        }
        *self = next;
    }

    /// Smoothly resize the canvas using pixel-center bilinear interpolation.
    pub fn resize_bilinear(&mut self, new_w: u32, new_h: u32) {
        let nw = new_w.clamp(1, MAX_CANVAS_DIM);
        let nh = new_h.clamp(1, MAX_CANVAS_DIM);
        if nw == self.width && nh == self.height {
            return;
        }
        let sw = self.width as usize;
        let sh = self.height as usize;
        let max_sx = (self.width - 1) as f64;
        let max_sy = (self.height - 1) as f64;
        let mut out_pixels = vec![0u8; (nw as usize) * (nh as usize) * 4];

        for ny in 0..nh {
            let gy = (((ny as f64 + 0.5) * sh as f64 / nh as f64) - 0.5).clamp(0.0, max_sy);
            let y0 = gy.floor() as usize;
            let y1 = (y0 + 1).min(sh - 1);
            let ty = gy - y0 as f64;
            let inv_ty = 1.0 - ty;

            for nx in 0..nw {
                let gx = (((nx as f64 + 0.5) * sw as f64 / nw as f64) - 0.5).clamp(0.0, max_sx);
                let x0 = gx.floor() as usize;
                let x1 = (x0 + 1).min(sw - 1);
                let tx = gx - x0 as f64;
                let inv_tx = 1.0 - tx;

                let w00 = inv_tx * inv_ty;
                let w10 = tx * inv_ty;
                let w01 = inv_tx * ty;
                let w11 = tx * ty;

                let i00 = (y0 * sw + x0) * 4;
                let i10 = (y0 * sw + x1) * 4;
                let i01 = (y1 * sw + x0) * 4;
                let i11 = (y1 * sw + x1) * 4;
                let dst = ((ny as usize) * (nw as usize) + (nx as usize)) * 4;

                for c in 0..4 {
                    let val = self.pixels[i00 + c] as f64 * w00
                        + self.pixels[i10 + c] as f64 * w10
                        + self.pixels[i01 + c] as f64 * w01
                        + self.pixels[i11 + c] as f64 * w11;
                    out_pixels[dst + c] = val.round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        self.width = nw;
        self.height = nh;
        self.pixels = out_pixels;
    }

    pub fn encode_format(&self, format: ImageFormat) -> Result<Vec<u8>, String> {
        let rgba = RgbaImage::from_raw(self.width, self.height, self.pixels.clone())
            .ok_or_else(|| "Invalid RGBA buffer for encoding".to_string())?;
        let dyn_img = DynamicImage::ImageRgba8(rgba);
        let mut out = Cursor::new(Vec::new());
        match format {
            ImageFormat::Jpeg => {
                dyn_img
                    .to_rgb8()
                    .write_to(&mut out, ImageFormat::Jpeg)
                    .map_err(|e| format!("Failed to encode JPEG: {e}"))?;
            }
            ImageFormat::Bmp => {
                dyn_img
                    .to_rgb8()
                    .write_to(&mut out, ImageFormat::Bmp)
                    .map_err(|e| format!("Failed to encode BMP: {e}"))?;
            }
            other => {
                dyn_img
                    .write_to(&mut out, other)
                    .map_err(|e| format!("Failed to encode image: {e}"))?;
            }
        }
        Ok(out.into_inner())
    }

    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, String> {
        let decoded = image::load_from_memory(bytes)
            .map_err(|e| format!("Failed to decode image: {e}"))?;
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        if width > MAX_CANVAS_DIM || height > MAX_CANVAS_DIM {
            return Err(format!(
                "Image dimensions ({width}x{height}) exceed maximum {MAX_CANVAS_DIM}x{MAX_CANVAS_DIM}"
            ));
        }
        Self::from_rgba(width, height, rgba.into_raw())
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
        Self::decode_bytes(&bytes)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        let format = ImageFormat::from_path(path).unwrap_or(ImageFormat::Png);
        let bytes = self.encode_format(format)?;
        std::fs::write(path, bytes)
            .map_err(|e| format!("Failed to write '{}': {e}", path.display()))
    }
}

#[derive(Debug, Clone)]
pub struct UndoSnapshot {
    pub canvas: PixelCanvas,
    pub revision: u64,
}

#[derive(Debug, Clone)]
pub struct UndoHistory {
    max_steps: usize,
    undo_stack: VecDeque<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
}

impl Default for UndoHistory {
    fn default() -> Self {
        Self::new(MAX_UNDO_STEPS)
    }
}

impl UndoHistory {
    pub fn new(max_steps: usize) -> Self {
        Self {
            max_steps: max_steps.max(1),
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn push(&mut self, canvas: PixelCanvas, revision: u64) {
        if self.undo_stack.len() >= self.max_steps {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(UndoSnapshot { canvas, revision });
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current_canvas: PixelCanvas, current_revision: u64) -> Option<(PixelCanvas, u64)> {
        let prev = self.undo_stack.pop_back()?;
        self.redo_stack.push(UndoSnapshot {
            canvas: current_canvas,
            revision: current_revision,
        });
        Some((prev.canvas, prev.revision))
    }

    pub fn redo(&mut self, current_canvas: PixelCanvas, current_revision: u64) -> Option<(PixelCanvas, u64)> {
        let next = self.redo_stack.pop()?;
        if self.undo_stack.len() >= self.max_steps {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(UndoSnapshot {
            canvas: current_canvas,
            revision: current_revision,
        });
        Some((next.canvas, next.revision))
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}
