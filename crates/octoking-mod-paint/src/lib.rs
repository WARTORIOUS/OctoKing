pub mod canvas;
pub mod drawing;
pub mod font8x8;
pub mod palette;

use std::path::{Path, PathBuf};

use egui::{
    Color32, ColorImage, CornerRadius, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::{
    active_palette, classic_button, classic_menu_bar, classic_separator, classic_status_bar,
    classic_status_pane, classic_toggle_button, draw_bevel_rect,
};

use crate::canvas::{
    PixelCanvas, Rgba, UndoHistory, DEFAULT_HEIGHT, DEFAULT_WIDTH, MAX_CANVAS_DIM,
};
use crate::drawing::{
    draw_bresenham_line, draw_brush_stamp, draw_brush_stroke, draw_ellipse, draw_polygon,
    draw_rectangle, draw_rounded_rectangle, flood_fill_scanline, spray_scatter, BrushShape,
    ShapeFillMode,
};
use crate::font8x8::rasterize_text;
use crate::palette::{
    draw_fill_mode_icon, draw_tool_icon, rgba_to_color32, PaintTool, CLASSIC_28_COLORS,
};

const ZOOM_LEVELS: [u32; 5] = [1, 2, 4, 6, 8];
const HANDLE_SIZE: f32 = 7.0;
const NAVY_HANDLE: Color32 = Color32::from_rgb(0, 0, 128);
const CANVAS_PRESETS: [(u32, u32, &str); 7] = [
    (320, 240, "320x240"),
    (640, 480, "640x480"),
    (800, 600, "800x600"),
    (1024, 768, "1024x768"),
    (1280, 720, "1280x720"),
    (1920, 1080, "1920x1080"),
    (1080, 1920, "1080x1920 Shorts"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PixelRect {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

impl PixelRect {
    fn from_points(a: (i32, i32), b: (i32, i32)) -> Self {
        let min_x = a.0.min(b.0);
        let min_y = a.1.min(b.1);
        let max_x = a.0.max(b.0);
        let max_y = a.1.max(b.1);
        Self {
            x: min_x,
            y: min_y,
            w: (max_x - min_x + 1).max(1) as u32,
            h: (max_y - min_y + 1).max(1) as u32,
        }
    }

    fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x
            && py >= self.y
            && px < self.x + self.w as i32
            && py < self.y + self.h as i32
    }
}

struct FloatingSelection {
    x: i32,
    y: i32,
    source_buffer: PixelCanvas,
    buffer: PixelCanvas,
    transparent_bg: bool,
    texture: Option<TextureHandle>,
    tex_dirty: bool,
}

impl FloatingSelection {
    fn rect(&self) -> PixelRect {
        PixelRect {
            x: self.x,
            y: self.y,
            w: self.buffer.width,
            h: self.buffer.height,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FloatingCorner {
    NW,
    NE,
    SW,
    SE,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CanvasResizeHandle {
    Right,
    Bottom,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CanvasResizeDrag {
    handle: CanvasResizeHandle,
    target_w: u32,
    target_h: u32,
}

enum ActiveDrag {
    Freehand {
        last_pos: (i32, i32),
        use_secondary: bool,
        snapshot: PixelCanvas,
        snapshot_rev: u64,
    },
    Shape {
        tool: PaintTool,
        start: (i32, i32),
        current: (i32, i32),
        use_secondary: bool,
    },
    NewSelection {
        start: (i32, i32),
    },
    MoveFloating {
        offset: (i32, i32),
    },
    ResizeFloating {
        corner: FloatingCorner,
        anchor_x: i32,
        anchor_y: i32,
        orig_w: u32,
        orig_h: u32,
        preview: PixelRect,
    },
}

struct PendingText {
    x: i32,
    y: i32,
    text: String,
    use_secondary: bool,
    focus_requested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResizeMode {
    ScaleBilinear,
    ScaleNearest,
    CropOrPad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResizeUnit {
    Pixels,
    Percent,
}

struct DimensionDialog {
    open: bool,
    just_opened: bool,
    is_new_canvas: bool,
    unit: ResizeUnit,
    keep_aspect: bool,
    base_width: u32,
    base_height: u32,
    width_text: String,
    height_text: String,
    pct_width_text: String,
    pct_height_text: String,
    mode: ResizeMode,
}

impl Default for DimensionDialog {
    fn default() -> Self {
        Self {
            open: false,
            just_opened: false,
            is_new_canvas: false,
            unit: ResizeUnit::Pixels,
            keep_aspect: true,
            base_width: DEFAULT_WIDTH,
            base_height: DEFAULT_HEIGHT,
            width_text: DEFAULT_WIDTH.to_string(),
            height_text: DEFAULT_HEIGHT.to_string(),
            pct_width_text: "100".to_string(),
            pct_height_text: "100".to_string(),
            mode: ResizeMode::ScaleBilinear,
        }
    }
}

pub fn aspect_height_from_width(new_w: u32, orig_w: u32, orig_h: u32) -> u32 {
    let ow = orig_w.max(1) as u64;
    let oh = orig_h.max(1) as u64;
    let nw = new_w.max(1) as u64;
    ((nw * oh + ow / 2) / ow).clamp(1, MAX_CANVAS_DIM as u64) as u32
}

pub fn aspect_width_from_height(new_h: u32, orig_w: u32, orig_h: u32) -> u32 {
    let ow = orig_w.max(1) as u64;
    let oh = orig_h.max(1) as u64;
    let nh = new_h.max(1) as u64;
    ((nh * ow + oh / 2) / oh).clamp(1, MAX_CANVAS_DIM as u64) as u32
}

pub fn pixels_from_percent(pct: f32, base_dim: u32) -> u32 {
    if !pct.is_finite() || pct <= 0.0 {
        return 1;
    }
    ((base_dim.max(1) as f64 * pct as f64) / 100.0)
        .round()
        .clamp(1.0, MAX_CANVAS_DIM as f64) as u32
}

pub fn percent_from_pixels(px: u32, base_dim: u32) -> f32 {
    (px.max(1) as f32 * 100.0) / base_dim.max(1) as f32
}

fn format_percent(pct: f32) -> String {
    let rounded = pct.round();
    if (pct - rounded).abs() < 0.05 {
        format!("{}", rounded.max(1.0) as u32)
    } else {
        format!("{:.1}", pct.max(0.1))
    }
}

fn compute_floating_resize_rect(
    corner: FloatingCorner,
    anchor_x: i32,
    anchor_y: i32,
    orig_w: u32,
    orig_h: u32,
    cursor_px_edge: (i32, i32),
    lock_aspect: bool,
) -> PixelRect {
    let (cx, cy) = cursor_px_edge;
    let raw_w = match corner {
        FloatingCorner::NW | FloatingCorner::SW => (anchor_x - cx).max(1) as u32,
        FloatingCorner::NE | FloatingCorner::SE => (cx - anchor_x).max(1) as u32,
    };
    let raw_h = match corner {
        FloatingCorner::NW | FloatingCorner::NE => (anchor_y - cy).max(1) as u32,
        FloatingCorner::SW | FloatingCorner::SE => (cy - anchor_y).max(1) as u32,
    };

    let (w, h) = if lock_aspect {
        let ow = orig_w.max(1) as f64;
        let oh = orig_h.max(1) as f64;
        let mut scale = (raw_w as f64 / ow).max(raw_h as f64 / oh);
        let max_scale = (MAX_CANVAS_DIM as f64 / ow).min(MAX_CANVAS_DIM as f64 / oh);
        scale = scale.min(max_scale);
        let lw = ((ow * scale).round() as u32).clamp(1, MAX_CANVAS_DIM);
        let lh = ((oh * scale).round() as u32).clamp(1, MAX_CANVAS_DIM);
        (lw, lh)
    } else {
        (
            raw_w.clamp(1, MAX_CANVAS_DIM),
            raw_h.clamp(1, MAX_CANVAS_DIM),
        )
    };

    let (x, y) = match corner {
        FloatingCorner::NW => (anchor_x - w as i32, anchor_y - h as i32),
        FloatingCorner::NE => (anchor_x, anchor_y - h as i32),
        FloatingCorner::SW => (anchor_x - w as i32, anchor_y),
        FloatingCorner::SE => (anchor_x, anchor_y),
    };

    PixelRect { x, y, w, h }
}

pub struct PaintModule {
    canvas: PixelCanvas,
    scratch_canvas: PixelCanvas,
    texture: Option<TextureHandle>,
    texture_dirty: bool,
    preview_active: bool,
    preview_dirty: bool,

    undo: UndoHistory,
    current_revision: u64,
    saved_revision: u64,
    next_revision: u64,
    last_reported_title: String,

    current_path: Option<PathBuf>,
    tool: PaintTool,
    primary_color: Rgba,
    secondary_color: Rgba,

    brush_size: u32,
    brush_shape: BrushShape,
    shape_fill_mode: ShapeFillMode,
    fill_tolerance: u8,
    text_scale: u32,
    transparent_selection: bool,

    zoom: u32,
    show_grid: bool,
    cursor_pixel: Option<(i32, i32)>,

    selection_rect: Option<PixelRect>,
    floating: Option<FloatingSelection>,
    active_drag: Option<ActiveDrag>,
    canvas_resize_drag: Option<CanvasResizeDrag>,
    polygon_points: Vec<(i32, i32)>,
    polygon_use_secondary: bool,
    pending_text: Option<PendingText>,

    spray_rng: u64,
    dim_dialog: DimensionDialog,
    color_dialog_open: bool,
    color_dialog_just_opened: bool,
    color_dialog_backup: Option<(Rgba, Rgba)>,
}

impl Default for PaintModule {
    fn default() -> Self {
        Self::new()
    }
}

impl PaintModule {
    pub fn new() -> Self {
        let canvas = PixelCanvas::new(DEFAULT_WIDTH, DEFAULT_HEIGHT, [255, 255, 255, 255]);
        let scratch_canvas = canvas.clone();
        Self {
            canvas,
            scratch_canvas,
            texture: None,
            texture_dirty: true,
            preview_active: false,
            preview_dirty: false,
            undo: UndoHistory::default(),
            current_revision: 0,
            saved_revision: 0,
            next_revision: 0,
            last_reported_title: String::new(),
            current_path: None,
            tool: PaintTool::Pencil,
            primary_color: [0, 0, 0, 255],
            secondary_color: [255, 255, 255, 255],
            brush_size: 4,
            brush_shape: BrushShape::Circle,
            shape_fill_mode: ShapeFillMode::Outline,
            fill_tolerance: 0,
            text_scale: 2,
            transparent_selection: false,
            zoom: 1,
            show_grid: false,
            cursor_pixel: None,
            selection_rect: None,
            floating: None,
            active_drag: None,
            canvas_resize_drag: None,
            polygon_points: Vec::new(),
            polygon_use_secondary: false,
            pending_text: None,
            spray_rng: 0x1234_5678_9ABC_DEF0,
            dim_dialog: DimensionDialog::default(),
            color_dialog_open: false,
            color_dialog_just_opened: false,
            color_dialog_backup: None,
        }
    }

    fn bump_revision(&mut self) {
        self.next_revision += 1;
        self.current_revision = self.next_revision;
    }

    fn push_undo_snapshot(&mut self) {
        self.undo.push(self.canvas.clone(), self.current_revision);
        self.bump_revision();
    }

    fn active_colors(&self, use_secondary: bool) -> (Rgba, Rgba) {
        if use_secondary {
            (self.secondary_color, self.primary_color)
        } else {
            (self.primary_color, self.secondary_color)
        }
    }

    fn sync_window_title(&mut self, ctx: &mut ServiceContext) {
        let file_label = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled");
        let dirty_mark = if self.has_unsaved_changes() { "*" } else { "" };
        let title = format!("{file_label}{dirty_mark} - OctoKing Paint");
        if title != self.last_reported_title {
            self.last_reported_title = title.clone();
            ctx.push_command(ModuleCommand::SetTitle(title));
        }
    }

    fn commit_floating(&mut self) {
        if let Some(floating) = self.floating.take() {
            self.push_undo_snapshot();
            let skip = if floating.transparent_bg {
                Some(self.secondary_color)
            } else {
                None
            };
            self.canvas.blit(&floating.buffer, floating.x, floating.y, skip);
            self.selection_rect = None;
            self.texture_dirty = true;
        }
    }

    fn commit_pending_text(&mut self) {
        if let Some(pending) = self.pending_text.take() {
            if !pending.text.is_empty() {
                let (fg, _) = self.active_colors(pending.use_secondary);
                self.push_undo_snapshot();
                rasterize_text(
                    &mut self.canvas,
                    pending.x,
                    pending.y,
                    &pending.text,
                    self.text_scale,
                    fg,
                );
            }
            self.preview_active = false;
            self.texture_dirty = true;
        }
    }

    fn commit_or_cancel_transient(&mut self) {
        self.commit_floating();
        self.commit_pending_text();
        if !self.polygon_points.is_empty() {
            self.polygon_points.clear();
            self.preview_active = false;
            self.texture_dirty = true;
        }
        self.active_drag = None;
        self.canvas_resize_drag = None;
    }

    fn select_tool(&mut self, next: PaintTool) {
        if self.tool == next {
            return;
        }
        if next != PaintTool::Select {
            self.commit_floating();
            self.selection_rect = None;
        }
        if self.tool == PaintTool::Text && next != PaintTool::Text {
            self.commit_pending_text();
        }
        if self.tool == PaintTool::Polygon && next != PaintTool::Polygon {
            self.polygon_points.clear();
            self.preview_active = false;
            self.texture_dirty = true;
        }
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.tool = next;
    }

    fn perform_undo(&mut self) {
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.polygon_points.clear();
        self.pending_text = None;
        self.floating = None;
        self.selection_rect = None;
        if let Some((prev_canvas, prev_rev)) =
            self.undo.undo(self.canvas.clone(), self.current_revision)
        {
            self.canvas = prev_canvas;
            self.current_revision = prev_rev;
            self.preview_active = false;
            self.texture_dirty = true;
        }
    }

    fn perform_redo(&mut self) {
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.polygon_points.clear();
        self.pending_text = None;
        self.floating = None;
        self.selection_rect = None;
        if let Some((next_canvas, next_rev)) =
            self.undo.redo(self.canvas.clone(), self.current_revision)
        {
            self.canvas = next_canvas;
            self.current_revision = next_rev;
            self.preview_active = false;
            self.texture_dirty = true;
        }
    }

    fn copy_selection(&mut self, ctx: &mut ServiceContext) -> bool {
        let (w, h, pixels) = if let Some(floating) = &self.floating {
            (
                floating.buffer.width as usize,
                floating.buffer.height as usize,
                floating.buffer.pixels.clone(),
            )
        } else if let Some(sel) = self.selection_rect {
            let sub = self
                .canvas
                .extract_rect(sel.x, sel.y, sel.w, sel.h, self.secondary_color);
            (sub.width as usize, sub.height as usize, sub.pixels)
        } else {
            (
                self.canvas.width as usize,
                self.canvas.height as usize,
                self.canvas.pixels.clone(),
            )
        };

        match ctx.clipboard_set_image_rgba(w, h, &pixels) {
            Ok(()) => true,
            Err(err) => {
                ctx.notify_warn(format!("Clipboard copy failed: {err}"));
                false
            }
        }
    }

    fn delete_selection(&mut self) {
        if self.floating.is_some() {
            self.floating = None;
            self.selection_rect = None;
            self.active_drag = None;
            return;
        }
        if let Some(sel) = self.selection_rect.take() {
            self.push_undo_snapshot();
            self.canvas.fill_rect(
                sel.x,
                sel.y,
                sel.w as i32,
                sel.h as i32,
                self.secondary_color,
            );
            self.texture_dirty = true;
        }
    }

    fn cut_selection(&mut self, ctx: &mut ServiceContext) {
        if self.floating.is_none() && self.selection_rect.is_none() {
            return;
        }
        if self.copy_selection(ctx) {
            self.delete_selection();
        }
    }

    fn place_floating_buffer(&mut self, buffer: PixelCanvas) {
        self.commit_floating();
        self.commit_pending_text();
        self.polygon_points.clear();
        self.active_drag = None;
        self.select_tool(PaintTool::Select);
        self.selection_rect = Some(PixelRect {
            x: 0,
            y: 0,
            w: buffer.width,
            h: buffer.height,
        });
        self.floating = Some(FloatingSelection {
            x: 0,
            y: 0,
            source_buffer: buffer.clone(),
            buffer,
            transparent_bg: self.transparent_selection,
            texture: None,
            tex_dirty: true,
        });
    }

    fn paste_from_clipboard(&mut self, ctx: &mut ServiceContext) {
        let Some((w, h, rgba)) = ctx.clipboard_get_image_rgba() else {
            ctx.notify_warn("Clipboard does not contain an image.");
            return;
        };
        if w == 0 || h == 0 || w > MAX_CANVAS_DIM as usize || h > MAX_CANVAS_DIM as usize {
            ctx.notify_warn(format!(
                "Clipboard image dimensions ({w}x{h}) are unsupported."
            ));
            return;
        }
        let Ok(buffer) = PixelCanvas::from_rgba(w as u32, h as u32, rgba) else {
            ctx.notify_warn("Clipboard image buffer is invalid.");
            return;
        };
        self.place_floating_buffer(buffer);
    }

    fn paste_from_file_dialog(&mut self, ctx: &mut ServiceContext) {
        let Some(path) = ctx.open_file(
            "Paste Image from File",
            &[("Image Files", &["png", "jpg", "jpeg", "bmp", "gif"])],
        ) else {
            return;
        };
        match PixelCanvas::load_from_path(&path) {
            Ok(buffer) => self.place_floating_buffer(buffer),
            Err(err) => ctx.notify_error(err),
        }
    }

    fn resize_floating_to(&mut self, rect: PixelRect) {
        let Some(floating) = &mut self.floating else {
            return;
        };
        let nw = rect.w.clamp(1, MAX_CANVAS_DIM);
        let nh = rect.h.clamp(1, MAX_CANVAS_DIM);
        floating.x = rect.x;
        floating.y = rect.y;
        if floating.buffer.width != nw || floating.buffer.height != nh {
            let mut scaled = floating.source_buffer.clone();
            scaled.resize_bilinear(nw, nh);
            floating.buffer = scaled;
            floating.tex_dirty = true;
        }
        self.selection_rect = Some(floating.rect());
    }

    fn finish_floating_resize(&mut self) {
        if let Some(ActiveDrag::ResizeFloating { preview, .. }) = self.active_drag.take() {
            self.resize_floating_to(preview);
        }
    }

    fn select_all(&mut self) {
        self.commit_floating();
        self.commit_pending_text();
        self.polygon_points.clear();
        self.tool = PaintTool::Select;
        self.selection_rect = Some(PixelRect {
            x: 0,
            y: 0,
            w: self.canvas.width,
            h: self.canvas.height,
        });
    }

    fn clear_canvas(&mut self) {
        self.floating = None;
        self.selection_rect = None;
        self.pending_text = None;
        self.polygon_points.clear();
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.push_undo_snapshot();
        self.canvas.fill(self.secondary_color);
        self.preview_active = false;
        self.texture_dirty = true;
    }

    /// Immediately create a fresh blank white canvas of current dimensions (undoable).
    fn new_blank_canvas(&mut self) {
        if self.floating.is_some() {
            self.commit_floating();
        }
        self.floating = None;
        self.selection_rect = None;
        self.pending_text = None;
        self.polygon_points.clear();
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.push_undo_snapshot();
        let w = self.canvas.width;
        let h = self.canvas.height;
        self.canvas = PixelCanvas::new(w, h, [255, 255, 255, 255]);
        self.scratch_canvas = self.canvas.clone();
        self.current_path = None;
        self.preview_active = false;
        self.preview_dirty = false;
        self.texture_dirty = true;
    }

    fn open_new_canvas_dialog(&mut self) {
        self.dim_dialog = DimensionDialog {
            open: true,
            just_opened: true,
            is_new_canvas: true,
            unit: ResizeUnit::Pixels,
            keep_aspect: false,
            base_width: self.canvas.width,
            base_height: self.canvas.height,
            width_text: self.canvas.width.to_string(),
            height_text: self.canvas.height.to_string(),
            pct_width_text: "100".to_string(),
            pct_height_text: "100".to_string(),
            mode: ResizeMode::CropOrPad,
        };
    }

    fn open_resize_dialog(&mut self) {
        self.dim_dialog = DimensionDialog {
            open: true,
            just_opened: true,
            is_new_canvas: false,
            unit: ResizeUnit::Pixels,
            keep_aspect: true,
            base_width: self.canvas.width,
            base_height: self.canvas.height,
            width_text: self.canvas.width.to_string(),
            height_text: self.canvas.height.to_string(),
            pct_width_text: "100".to_string(),
            pct_height_text: "100".to_string(),
            mode: ResizeMode::ScaleBilinear,
        };
    }

    fn open_color_dialog(&mut self) {
        if !self.color_dialog_open {
            self.color_dialog_open = true;
            self.color_dialog_just_opened = true;
            self.color_dialog_backup = Some((self.primary_color, self.secondary_color));
        }
    }

    fn new_canvas_with_size(&mut self, width: u32, height: u32) {
        self.floating = None;
        self.selection_rect = None;
        self.pending_text = None;
        self.polygon_points.clear();
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.undo.clear();
        self.canvas = PixelCanvas::new(width, height, [255, 255, 255, 255]);
        self.scratch_canvas = self.canvas.clone();
        self.current_path = None;
        self.current_revision = 0;
        self.saved_revision = 0;
        self.next_revision = 0;
        self.preview_active = false;
        self.texture_dirty = true;
    }

    fn apply_resize(&mut self, width: u32, height: u32, mode: ResizeMode) {
        self.commit_or_cancel_transient();
        self.selection_rect = None;
        self.push_undo_snapshot();
        match mode {
            ResizeMode::ScaleBilinear => {
                self.canvas.resize_bilinear(width, height);
            }
            ResizeMode::ScaleNearest => {
                self.canvas.resize_nearest(width, height);
            }
            ResizeMode::CropOrPad => {
                self.canvas.resize_crop_pad(width, height, self.secondary_color);
            }
        }
        self.preview_active = false;
        self.texture_dirty = true;
    }

    fn open_file_dialog(&mut self, ctx: &mut ServiceContext) {
        let Some(path) = ctx.open_file(
            "Open Image",
            &[("Image Files", &["png", "jpg", "jpeg", "bmp", "gif"])],
        ) else {
            return;
        };
        if let Err(err) = self.on_open_file(&path, ctx) {
            ctx.notify_error(err);
        }
    }

    fn save_current_or_as(&mut self, ctx: &mut ServiceContext) {
        self.commit_or_cancel_transient();
        if let Some(path) = self.current_path.clone() {
            if let Err(err) = self.save_to_path(&path, ctx) {
                ctx.notify_error(err);
            }
        } else {
            self.save_as_dialog(ctx);
        }
    }

    fn save_as_dialog(&mut self, ctx: &mut ServiceContext) {
        self.commit_or_cancel_transient();
        let default_name = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("untitled.png");
        let Some(path) = ctx.save_file(
            "Save Image As",
            default_name,
            &[
                ("PNG Image", &["png"]),
                ("BMP Image", &["bmp"]),
                ("JPEG Image", &["jpg", "jpeg"]),
                ("GIF Image", &["gif"]),
            ],
        ) else {
            return;
        };
        if let Err(err) = self.save_to_path(&path, ctx) {
            ctx.notify_error(err);
        }
    }

    fn save_to_path(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        self.canvas.save_to_path(path)?;
        self.current_path = Some(path.to_path_buf());
        self.saved_revision = self.current_revision;
        ctx.settings.add_recent_file(path.to_path_buf());
        let _ = ctx.settings.save();
        ctx.notify_info(format!("Saved {}", path.display()));
        Ok(())
    }

    fn step_zoom(&mut self, zoom_in: bool) {
        let idx = ZOOM_LEVELS
            .iter()
            .position(|&z| z == self.zoom)
            .unwrap_or(0);
        let next = if zoom_in {
            (idx + 1).min(ZOOM_LEVELS.len() - 1)
        } else {
            idx.saturating_sub(1)
        };
        self.zoom = ZOOM_LEVELS[next];
    }

    fn rasterize_shape_onto(
        &self,
        target: &mut PixelCanvas,
        tool: PaintTool,
        start: (i32, i32),
        end: (i32, i32),
        use_secondary: bool,
    ) {
        let (stroke_color, fill_color) = self.active_colors(use_secondary);
        let stroke_w = self.brush_size.clamp(1, 24);
        match tool {
            PaintTool::Line => {
                if stroke_w <= 1 {
                    draw_bresenham_line(target, start.0, start.1, end.0, end.1, stroke_color);
                } else {
                    draw_brush_stroke(
                        target,
                        start.0,
                        start.1,
                        end.0,
                        end.1,
                        stroke_w,
                        BrushShape::Circle,
                        stroke_color,
                    );
                }
            }
            PaintTool::Rectangle => {
                draw_rectangle(
                    target,
                    start.0,
                    start.1,
                    end.0,
                    end.1,
                    stroke_w,
                    self.shape_fill_mode,
                    stroke_color,
                    fill_color,
                );
            }
            PaintTool::RoundedRectangle => {
                draw_rounded_rectangle(
                    target,
                    start.0,
                    start.1,
                    end.0,
                    end.1,
                    stroke_w,
                    self.shape_fill_mode,
                    stroke_color,
                    fill_color,
                );
            }
            PaintTool::Ellipse => {
                draw_ellipse(
                    target,
                    start.0,
                    start.1,
                    end.0,
                    end.1,
                    stroke_w,
                    self.shape_fill_mode,
                    stroke_color,
                    fill_color,
                );
            }
            _ => {}
        }
    }

    fn sync_scratch_from_canvas(&mut self) {
        if self.scratch_canvas.width != self.canvas.width
            || self.scratch_canvas.height != self.canvas.height
        {
            self.scratch_canvas = self.canvas.clone();
        } else {
            self.scratch_canvas
                .pixels
                .copy_from_slice(&self.canvas.pixels);
        }
    }

    fn refresh_texture(&mut self, egui_ctx: &egui::Context, id: Id) {
        if !self.texture_dirty {
            return;
        }
        let source = if self.preview_active {
            &self.scratch_canvas
        } else {
            &self.canvas
        };
        let img = ColorImage::from_rgba_unmultiplied(
            [source.width as usize, source.height as usize],
            &source.pixels,
        );
        match &mut self.texture {
            Some(tex) => tex.set(img, TextureOptions::NEAREST),
            None => {
                self.texture = Some(egui_ctx.load_texture(
                    format!("paint_canvas_{:?}", id),
                    img,
                    TextureOptions::NEAREST,
                ));
            }
        }
        self.texture_dirty = false;
    }

    fn refresh_floating_texture(&mut self, egui_ctx: &egui::Context, id: Id) {
        let Some(floating) = &mut self.floating else {
            return;
        };
        if !floating.tex_dirty && floating.texture.is_some() {
            return;
        }
        let mut pixels = floating.buffer.pixels.clone();
        if floating.transparent_bg {
            let bg = self.secondary_color;
            for chunk in pixels.chunks_exact_mut(4) {
                if chunk == bg {
                    chunk[3] = 0;
                }
            }
        }
        let img = ColorImage::from_rgba_unmultiplied(
            [floating.buffer.width as usize, floating.buffer.height as usize],
            &pixels,
        );
        match &mut floating.texture {
            Some(tex) => tex.set(img, TextureOptions::NEAREST),
            None => {
                floating.texture = Some(egui_ctx.load_texture(
                    format!("paint_floating_{:?}", id),
                    img,
                    TextureOptions::NEAREST,
                ));
            }
        }
        floating.tex_dirty = false;
    }

    fn handle_shortcuts(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let modal_open = self.dim_dialog.open || self.color_dialog_open;
        let typing_text = ctx.egui_ctx.wants_keyboard_input();

        ui.input_mut(|i| {
            if i.consume_key(Modifiers::CTRL, Key::S) {
                self.save_current_or_as(ctx);
            }
            if !modal_open && !typing_text {
                if i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::N) {
                    self.open_new_canvas_dialog();
                } else if i.consume_key(Modifiers::CTRL, Key::N) {
                    self.new_blank_canvas();
                }
                if i.consume_key(Modifiers::CTRL, Key::Z) {
                    self.perform_undo();
                }
                if i.consume_key(Modifiers::CTRL, Key::Y)
                    || i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Z)
                {
                    self.perform_redo();
                }
                if i.consume_key(Modifiers::CTRL, Key::C) {
                    self.copy_selection(ctx);
                }
                if i.consume_key(Modifiers::CTRL, Key::X) {
                    self.cut_selection(ctx);
                }
                if i.consume_key(Modifiers::CTRL, Key::V) {
                    self.paste_from_clipboard(ctx);
                }
                if i.consume_key(Modifiers::CTRL, Key::A) {
                    self.select_all();
                }
                if i.consume_key(Modifiers::NONE, Key::Delete) {
                    self.delete_selection();
                }
                if i.consume_key(Modifiers::NONE, Key::Escape) {
                    if self.canvas_resize_drag.take().is_none() {
                        self.active_drag = None;
                        if !self.polygon_points.is_empty() {
                            self.polygon_points.clear();
                        }
                        self.pending_text = None;
                        self.commit_floating();
                        self.selection_rect = None;
                        self.preview_active = false;
                        self.texture_dirty = true;
                    }
                }
                if i.consume_key(Modifiers::NONE, Key::Enter) {
                    if self.tool == PaintTool::Polygon && self.polygon_points.len() >= 3 {
                        self.commit_polygon();
                    } else if self.floating.is_some() {
                        self.commit_floating();
                    }
                }
            }
        });
    }

    fn commit_polygon(&mut self) {
        if self.polygon_points.len() >= 2 {
            let pts = std::mem::take(&mut self.polygon_points);
            let (stroke_c, fill_c) = self.active_colors(self.polygon_use_secondary);
            self.push_undo_snapshot();
            draw_polygon(
                &mut self.canvas,
                &pts,
                self.brush_size.clamp(1, 24),
                self.shape_fill_mode,
                stroke_c,
                fill_c,
                true,
            );
        } else {
            self.polygon_points.clear();
        }
        self.preview_active = false;
        self.texture_dirty = true;
    }

    fn render_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New (Ctrl+N)").clicked() {
                    self.new_blank_canvas();
                    ui.close_menu();
                }
                if ui.button("New Canvas Size... (Ctrl+Shift+N)").clicked() {
                    self.open_new_canvas_dialog();
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Open...").clicked() {
                    ui.close_menu();
                    self.open_file_dialog(ctx);
                }
                if ui.button("Save (Ctrl+S)").clicked() {
                    ui.close_menu();
                    self.save_current_or_as(ctx);
                }
                if ui.button("Save As...").clicked() {
                    ui.close_menu();
                    self.save_as_dialog(ctx);
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(self.undo.can_undo(), egui::Button::new("Undo (Ctrl+Z)"))
                    .clicked()
                {
                    self.perform_undo();
                    ui.close_menu();
                }
                if ui
                    .add_enabled(self.undo.can_redo(), egui::Button::new("Redo (Ctrl+Y)"))
                    .clicked()
                {
                    self.perform_redo();
                    ui.close_menu();
                }
                classic_separator(ui);
                let has_sel = self.selection_rect.is_some() || self.floating.is_some();
                if ui
                    .add_enabled(has_sel, egui::Button::new("Cut (Ctrl+X)"))
                    .clicked()
                {
                    self.cut_selection(ctx);
                    ui.close_menu();
                }
                if ui.button("Copy (Ctrl+C)").clicked() {
                    self.copy_selection(ctx);
                    ui.close_menu();
                }
                if ui.button("Paste (Ctrl+V)").clicked() {
                    self.paste_from_clipboard(ctx);
                    ui.close_menu();
                }
                if ui.button("Paste from File...").clicked() {
                    ui.close_menu();
                    self.paste_from_file_dialog(ctx);
                }
                if ui.button("Select All (Ctrl+A)").clicked() {
                    self.select_all();
                    ui.close_menu();
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("Clear Selection (Del)"))
                    .clicked()
                {
                    self.delete_selection();
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Clear Canvas").clicked() {
                    self.clear_canvas();
                    ui.close_menu();
                }
            });

            ui.menu_button("Image", |ui| {
                if ui.button("Resize / Stretch...").clicked() {
                    self.open_resize_dialog();
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Flip Horizontal").clicked() {
                    self.commit_or_cancel_transient();
                    self.push_undo_snapshot();
                    self.canvas.flip_horizontal();
                    self.texture_dirty = true;
                    ui.close_menu();
                }
                if ui.button("Flip Vertical").clicked() {
                    self.commit_or_cancel_transient();
                    self.push_undo_snapshot();
                    self.canvas.flip_vertical();
                    self.texture_dirty = true;
                    ui.close_menu();
                }
                if ui.button("Rotate 90° CW").clicked() {
                    self.commit_or_cancel_transient();
                    self.push_undo_snapshot();
                    self.canvas.rotate_90_cw();
                    self.texture_dirty = true;
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Invert Colours").clicked() {
                    self.commit_or_cancel_transient();
                    self.push_undo_snapshot();
                    self.canvas.invert_colors();
                    self.texture_dirty = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("View", |ui| {
                ui.label(RichText::new("Zoom").small().strong());
                for z in ZOOM_LEVELS {
                    let label = format!("{z}x ({}%)", z * 100);
                    if ui.selectable_label(self.zoom == z, label).clicked() {
                        self.zoom = z;
                        ui.close_menu();
                    }
                }
                classic_separator(ui);
                let grid_label = if self.show_grid {
                    "✓ Show Pixel Grid (4x+)"
                } else {
                    "   Show Pixel Grid (4x+)"
                };
                if ui.button(grid_label).clicked() {
                    self.show_grid = !self.show_grid;
                    ui.close_menu();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Credits & About OctoKing").clicked() {
                    ctx.push_command(ModuleCommand::ShowCredits);
                    ui.close_menu();
                }
            });
        });
    }

    fn render_tool_palette(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg)
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());
                egui::Grid::new(ui.id().with("tool_grid"))
                    .num_columns(2)
                    .spacing(egui::vec2(3.0, 3.0))
                    .show(ui, |ui| {
                        for (idx, &tool) in PaintTool::ALL.iter().enumerate() {
                            let active = self.tool == tool;
                            let size = egui::vec2(38.0, 26.0);
                            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                            if ui.is_rect_visible(rect) {
                                let pressed = active || resp.is_pointer_button_down_on();
                                let bg = if active {
                                    palette.panel_bg_alt
                                } else if resp.hovered() {
                                    palette.panel_bg_alt
                                } else {
                                    palette.panel_bg
                                };
                                ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                                draw_bevel_rect(ui.painter(), rect, !pressed, &palette);
                                let icon_rect = if pressed {
                                    rect.translate(Vec2::new(1.0, 1.0))
                                } else {
                                    rect
                                };
                                draw_tool_icon(ui.painter(), icon_rect, tool, palette.text_primary);
                            }
                            if resp.clicked() {
                                self.select_tool(tool);
                            }
                            resp.on_hover_text(tool.tooltip());
                            if idx % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });

                ui.add_space(6.0);

                // Tool options sunken well
                let (well_rect, _) = ui.allocate_exact_size(
                    egui::vec2(79.0, 140.0),
                    Sense::hover(),
                );
                if ui.is_rect_visible(well_rect) {
                    ui.painter()
                        .rect_filled(well_rect, CornerRadius::ZERO, palette.panel_bg);
                    draw_bevel_rect(ui.painter(), well_rect, false, &palette);
                }

                let inner_rect = well_rect.shrink(5.0);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                    ui.set_clip_rect(inner_rect);
                    self.render_tool_options(ui);
                });
            });
    }

    fn render_tool_options(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        ui.label(RichText::new(self.tool.label()).small().strong());
        ui.add_space(2.0);

        match self.tool {
            PaintTool::Brush | PaintTool::Eraser | PaintTool::Spray | PaintTool::Line => {
                ui.label(RichText::new(format!("Size: {}px", self.brush_size)).small());
                ui.add(
                    egui::Slider::new(&mut self.brush_size, 1..=24)
                        .show_value(false)
                        .integer(),
                );
                if self.tool == PaintTool::Brush {
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        if classic_toggle_button(
                            ui,
                            "O",
                            self.brush_shape == BrushShape::Circle,
                        )
                        .on_hover_text("Round Brush")
                        .clicked()
                        {
                            self.brush_shape = BrushShape::Circle;
                        }
                        if classic_toggle_button(
                            ui,
                            "[]",
                            self.brush_shape == BrushShape::Square,
                        )
                        .on_hover_text("Square Brush")
                        .clicked()
                        {
                            self.brush_shape = BrushShape::Square;
                        }
                    });
                }
            }
            PaintTool::Rectangle
            | PaintTool::RoundedRectangle
            | PaintTool::Ellipse
            | PaintTool::Polygon => {
                for mode in [
                    ShapeFillMode::Outline,
                    ShapeFillMode::Fill,
                    ShapeFillMode::OutlineAndFill,
                ] {
                    let active = self.shape_fill_mode == mode;
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width().max(40.0), 20.0),
                        Sense::click(),
                    );
                    if ui.is_rect_visible(rect) {
                        let bg = if active {
                            palette.selection_bg
                        } else if resp.hovered() {
                            palette.panel_bg_alt
                        } else {
                            palette.panel_bg
                        };
                        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                        draw_bevel_rect(ui.painter(), rect, !active, &palette);
                        let sc = if active {
                            palette.selection_text
                        } else {
                            palette.text_primary
                        };
                        draw_fill_mode_icon(
                            ui.painter(),
                            rect,
                            mode,
                            sc,
                            rgba_to_color32(self.secondary_color),
                        );
                    }
                    if resp.clicked() {
                        self.shape_fill_mode = mode;
                    }
                    resp.on_hover_text(mode.label());
                }
                ui.add_space(3.0);
                ui.label(RichText::new(format!("Line: {}px", self.brush_size)).small());
                ui.add(
                    egui::Slider::new(&mut self.brush_size, 1..=12)
                        .show_value(false)
                        .integer(),
                );
            }
            PaintTool::FillBucket => {
                ui.label(RichText::new(format!("Tol: {}", self.fill_tolerance)).small());
                let mut tol = self.fill_tolerance as u32;
                if ui
                    .add(egui::Slider::new(&mut tol, 0..=32).show_value(false))
                    .changed()
                {
                    self.fill_tolerance = tol as u8;
                }
            }
            PaintTool::Text => {
                ui.label(RichText::new(format!("Size: {}px", self.text_scale * 8)).small());
                if ui
                    .add(
                        egui::Slider::new(&mut self.text_scale, 1..=6)
                            .show_value(false)
                            .integer(),
                    )
                    .changed()
                {
                    self.preview_dirty = true;
                }
                let mut cancel_text = false;
                let mut stamp_text = false;
                if let Some(pending) = &mut self.pending_text {
                    ui.add_space(2.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut pending.text)
                            .hint_text("Type...")
                            .desired_width(ui.available_width()),
                    );
                    if resp.changed() {
                        self.preview_dirty = true;
                    }
                    if pending.focus_requested {
                        resp.request_focus();
                        pending.focus_requested = false;
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        cancel_text = true;
                    }
                    ui.add_space(2.0);
                    if classic_button(ui, "Stamp").clicked()
                        || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        stamp_text = true;
                    }
                } else {
                    ui.label(RichText::new("Click canvas\nto place").small().color(palette.text_muted));
                }
                if cancel_text {
                    self.pending_text = None;
                    self.preview_active = false;
                    self.preview_dirty = false;
                    self.texture_dirty = true;
                } else if stamp_text {
                    self.commit_pending_text();
                }
            }
            PaintTool::Select => {
                let mut trans = self.transparent_selection;
                if ui
                    .checkbox(&mut trans, RichText::new("Transp.").small())
                    .on_hover_text("Treat secondary color as transparent when moving selection")
                    .changed()
                {
                    self.transparent_selection = trans;
                    if let Some(floating) = &mut self.floating {
                        floating.transparent_bg = trans;
                        floating.tex_dirty = true;
                    }
                }
                if self.floating.is_some() && classic_button(ui, "Place").clicked() {
                    self.commit_floating();
                }
            }
            PaintTool::Zoom => {
                ui.label(RichText::new(format!("{}x ({}%)", self.zoom, self.zoom * 100)).small());
                ui.horizontal(|ui| {
                    if classic_button(ui, "-").clicked() {
                        self.step_zoom(false);
                    }
                    if classic_button(ui, "+").clicked() {
                        self.step_zoom(true);
                    }
                });
            }
            PaintTool::Pencil | PaintTool::Eyedropper => {
                ui.label(
                    RichText::new("L: Primary\nR: Secondary")
                        .small()
                        .color(palette.text_muted),
                );
            }
        }
    }

    fn render_color_palette_strip(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg)
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Dual overlapping swatch indicator
                    let (dual_rect, dual_resp) =
                        ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::click());
                    if ui.is_rect_visible(dual_rect) {
                        ui.painter().rect_filled(
                            dual_rect,
                            CornerRadius::ZERO,
                            palette.panel_bg_alt,
                        );
                        draw_bevel_rect(ui.painter(), dual_rect, false, &palette);

                        let sec_rect = Rect::from_min_size(
                            dual_rect.min + egui::vec2(13.0, 13.0),
                            egui::vec2(15.0, 15.0),
                        );
                        ui.painter().rect_filled(
                            sec_rect,
                            CornerRadius::ZERO,
                            rgba_to_color32(self.secondary_color),
                        );
                        ui.painter().rect_stroke(
                            sec_rect,
                            CornerRadius::ZERO,
                            Stroke::new(1.0_f32, palette.bevel_dark),
                            StrokeKind::Inside,
                        );

                        let pri_rect = Rect::from_min_size(
                            dual_rect.min + egui::vec2(5.0, 5.0),
                            egui::vec2(15.0, 15.0),
                        );
                        ui.painter().rect_filled(
                            pri_rect,
                            CornerRadius::ZERO,
                            rgba_to_color32(self.primary_color),
                        );
                        ui.painter().rect_stroke(
                            pri_rect,
                            CornerRadius::ZERO,
                            Stroke::new(1.0_f32, palette.bevel_light),
                            StrokeKind::Inside,
                        );
                    }
                    if dual_resp.clicked() {
                        std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
                    }
                    dual_resp.on_hover_text(
                        "Active Colors (Primary / Secondary)\nClick to swap Primary & Secondary",
                    );

                    ui.add_space(4.0);

                    // 28-color 2x14 grid
                    egui::Grid::new(ui.id().with("color_swatches_28"))
                        .num_columns(14)
                        .spacing(egui::vec2(2.0, 2.0))
                        .show(ui, |ui| {
                            for (i, &rgba) in CLASSIC_28_COLORS.iter().enumerate() {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(15.0, 15.0),
                                    Sense::click(),
                                );
                                if ui.is_rect_visible(rect) {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::ZERO,
                                        rgba_to_color32(rgba),
                                    );
                                    draw_bevel_rect(ui.painter(), rect, false, &palette);
                                }
                                if resp.clicked() {
                                    self.primary_color = rgba;
                                }
                                if resp.secondary_clicked() {
                                    self.secondary_color = rgba;
                                }
                                if resp.double_clicked() {
                                    self.open_color_dialog();
                                }
                                resp.on_hover_text(format!(
                                    "RGB({}, {}, {})\nLeft-click: Primary | Right-click: Secondary",
                                    rgba[0], rgba[1], rgba[2]
                                ));
                                if i % 14 == 13 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.add_space(6.0);
                    if classic_button(ui, "Colors...").clicked() {
                        if self.color_dialog_open {
                            self.color_dialog_open = false;
                            self.color_dialog_backup = None;
                        } else {
                            self.open_color_dialog();
                        }
                    }
                });
            });
    }

    fn render_canvas_area(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        let egui_ctx = ui.ctx().clone();
        let mod_id = ui.id();

        egui::ScrollArea::both()
            .id_salt(mod_id.with("canvas_scroll"))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let zoom = self.zoom as f32;
                let canvas_size = Vec2::new(
                    self.canvas.width as f32 * zoom,
                    self.canvas.height as f32 * zoom,
                );

                // Add workspace margin around the canvas (extra right/bottom room for 7x7 grab handles)
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    let (canvas_rect, resp) =
                        ui.allocate_exact_size(canvas_size, Sense::click_and_drag());

                    // Update live preview buffer when needed
                    self.update_live_preview();
                    self.refresh_texture(&egui_ctx, mod_id);
                    self.refresh_floating_texture(&egui_ctx, mod_id);

                    // Draw canvas texture
                    if let Some(tex) = &self.texture {
                        ui.painter().image(
                            tex.id(),
                            canvas_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    let floating_rect_px = match &self.active_drag {
                        Some(ActiveDrag::ResizeFloating { preview, .. }) => Some(*preview),
                        _ => self.floating.as_ref().map(|f| f.rect()),
                    };

                    // Draw floating selection texture if active
                    if let (Some(floating), Some(f_px)) = (&self.floating, floating_rect_px) {
                        if let Some(ftex) = &floating.texture {
                            let frect = Rect::from_min_size(
                                canvas_rect.min
                                    + Vec2::new(f_px.x as f32 * zoom, f_px.y as f32 * zoom),
                                Vec2::new(f_px.w as f32 * zoom, f_px.h as f32 * zoom),
                            );
                            ui.painter().image(
                                ftex.id(),
                                frect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                    }

                    // Pixel grid overlay at >= 4x
                    if self.show_grid && self.zoom >= 4 {
                        self.draw_pixel_grid(ui.painter(), ui.clip_rect(), canvas_rect, zoom);
                    }

                    // Selection rectangle overlay
                    let active_sel = floating_rect_px.or(self.selection_rect);
                    if let Some(sel) = active_sel {
                        let srect = Rect::from_min_size(
                            canvas_rect.min
                                + Vec2::new(sel.x as f32 * zoom, sel.y as f32 * zoom),
                            Vec2::new(sel.w as f32 * zoom, sel.h as f32 * zoom),
                        );
                        draw_dashed_selection_rect(ui.painter(), srect);
                    }

                    // 1px canvas border
                    ui.painter().rect_stroke(
                        canvas_rect.expand(1.0),
                        CornerRadius::ZERO,
                        Stroke::new(1.0_f32, palette.bevel_dark),
                        StrokeKind::Outside,
                    );

                    let (pointer_pos, primary_pressed, primary_down, primary_released, shift_held) =
                        ui.input(|i| {
                            (
                                i.pointer.latest_pos().or(i.pointer.interact_pos()),
                                i.pointer.primary_pressed(),
                                i.pointer.primary_down(),
                                i.pointer.primary_released(),
                                i.modifiers.shift,
                            )
                        });

                    let mut handle_consumed = false;

                    // Floating selection 4 corner resize handles (NW, NE, SW, SE)
                    if let Some(f_px) = floating_rect_px {
                        let frect = Rect::from_min_size(
                            canvas_rect.min
                                + Vec2::new(f_px.x as f32 * zoom, f_px.y as f32 * zoom),
                            Vec2::new(f_px.w as f32 * zoom, f_px.h as f32 * zoom),
                        );
                        let corners = [
                            (
                                FloatingCorner::NW,
                                frect.left_top(),
                                egui::CursorIcon::ResizeNwSe,
                            ),
                            (
                                FloatingCorner::NE,
                                frect.right_top(),
                                egui::CursorIcon::ResizeNeSw,
                            ),
                            (
                                FloatingCorner::SW,
                                frect.left_bottom(),
                                egui::CursorIcon::ResizeNeSw,
                            ),
                            (
                                FloatingCorner::SE,
                                frect.right_bottom(),
                                egui::CursorIcon::ResizeNwSe,
                            ),
                        ];
                        for (idx, (corner, center, cursor_icon)) in corners.into_iter().enumerate() {
                            let hrect = Rect::from_center_size(center, Vec2::splat(HANDLE_SIZE));
                            draw_navy_grab_handle(ui.painter(), hrect);
                            let hresp = ui.interact(
                                hrect.expand(2.0),
                                mod_id.with(("float_corner", idx)),
                                Sense::click_and_drag(),
                            );
                            if hresp.hovered() {
                                ui.ctx().set_cursor_icon(cursor_icon);
                            }
                            if (hresp.drag_started() || (hresp.hovered() && primary_pressed))
                                && !matches!(self.active_drag, Some(ActiveDrag::ResizeFloating { .. }))
                                && self.canvas_resize_drag.is_none()
                            {
                                let (anchor_x, anchor_y) = match corner {
                                    FloatingCorner::NW => {
                                        (f_px.x + f_px.w as i32, f_px.y + f_px.h as i32)
                                    }
                                    FloatingCorner::NE => (f_px.x, f_px.y + f_px.h as i32),
                                    FloatingCorner::SW => (f_px.x + f_px.w as i32, f_px.y),
                                    FloatingCorner::SE => (f_px.x, f_px.y),
                                };
                                self.active_drag = Some(ActiveDrag::ResizeFloating {
                                    corner,
                                    anchor_x,
                                    anchor_y,
                                    orig_w: f_px.w,
                                    orig_h: f_px.h,
                                    preview: f_px,
                                });
                                handle_consumed = true;
                            }
                        }
                    }

                    // Active floating resize drag update / commit
                    if let Some(ActiveDrag::ResizeFloating {
                        corner,
                        anchor_x,
                        anchor_y,
                        orig_w,
                        orig_h,
                        preview,
                    }) = &mut self.active_drag
                    {
                        handle_consumed = true;
                        let cursor_icon = match corner {
                            FloatingCorner::NW | FloatingCorner::SE => {
                                egui::CursorIcon::ResizeNwSe
                            }
                            FloatingCorner::NE | FloatingCorner::SW => {
                                egui::CursorIcon::ResizeNeSw
                            }
                        };
                        ui.ctx().set_cursor_icon(cursor_icon);
                        if let Some(pos) = pointer_pos {
                            let cursor_edge = (
                                ((pos.x - canvas_rect.left()) / zoom).round() as i32,
                                ((pos.y - canvas_rect.top()) / zoom).round() as i32,
                            );
                            *preview = compute_floating_resize_rect(
                                *corner,
                                *anchor_x,
                                *anchor_y,
                                *orig_w,
                                *orig_h,
                                cursor_edge,
                                shift_held,
                            );
                        }
                        if !primary_down || primary_released {
                            self.finish_floating_resize();
                            ui.ctx().request_repaint();
                        }
                    }

                    // Canvas border 7x7 navy grab handles (Right-Middle, Bottom-Middle, Bottom-Right)
                    let canvas_handles = [
                        (
                            CanvasResizeHandle::Right,
                            Pos2::new(canvas_rect.right() + 4.5, canvas_rect.center().y),
                            egui::CursorIcon::ResizeHorizontal,
                        ),
                        (
                            CanvasResizeHandle::Bottom,
                            Pos2::new(canvas_rect.center().x, canvas_rect.bottom() + 4.5),
                            egui::CursorIcon::ResizeVertical,
                        ),
                        (
                            CanvasResizeHandle::BottomRight,
                            Pos2::new(canvas_rect.right() + 4.5, canvas_rect.bottom() + 4.5),
                            egui::CursorIcon::ResizeNwSe,
                        ),
                    ];
                    for (idx, (handle, center, cursor_icon)) in
                        canvas_handles.into_iter().enumerate()
                    {
                        let hrect = Rect::from_center_size(center, Vec2::splat(HANDLE_SIZE));
                        draw_navy_grab_handle(ui.painter(), hrect);
                        let hresp = ui.interact(
                            hrect.expand(2.0),
                            mod_id.with(("canvas_resize_handle", idx)),
                            Sense::click_and_drag(),
                        );
                        if hresp.hovered() {
                            ui.ctx().set_cursor_icon(cursor_icon);
                        }
                        if (hresp.drag_started() || (hresp.hovered() && primary_pressed))
                            && self.canvas_resize_drag.is_none()
                            && !handle_consumed
                        {
                            self.canvas_resize_drag = Some(CanvasResizeDrag {
                                handle,
                                target_w: self.canvas.width,
                                target_h: self.canvas.height,
                            });
                            handle_consumed = true;
                            ui.ctx().request_repaint();
                        }
                    }

                    // Active canvas border resize drag preview / apply
                    if let Some(mut drag) = self.canvas_resize_drag {
                        handle_consumed = true;
                        let cursor_icon = match drag.handle {
                            CanvasResizeHandle::Right => egui::CursorIcon::ResizeHorizontal,
                            CanvasResizeHandle::Bottom => egui::CursorIcon::ResizeVertical,
                            CanvasResizeHandle::BottomRight => egui::CursorIcon::ResizeNwSe,
                        };
                        ui.ctx().set_cursor_icon(cursor_icon);
                        if let Some(pos) = pointer_pos {
                            let px_w = (((pos.x - canvas_rect.left()) / zoom).round().max(1.0)
                                as u32)
                                .clamp(1, MAX_CANVAS_DIM);
                            let px_h = (((pos.y - canvas_rect.top()) / zoom).round().max(1.0)
                                as u32)
                                .clamp(1, MAX_CANVAS_DIM);
                            match drag.handle {
                                CanvasResizeHandle::Right => {
                                    drag.target_w = px_w;
                                    drag.target_h = self.canvas.height;
                                }
                                CanvasResizeHandle::Bottom => {
                                    drag.target_w = self.canvas.width;
                                    drag.target_h = px_h;
                                }
                                CanvasResizeHandle::BottomRight => {
                                    drag.target_w = px_w;
                                    drag.target_h = px_h;
                                }
                            }
                        }

                        let preview_rect = Rect::from_min_size(
                            canvas_rect.min,
                            Vec2::new(drag.target_w as f32 * zoom, drag.target_h as f32 * zoom),
                        );
                        draw_dashed_selection_rect(ui.painter(), preview_rect);

                        if !primary_down || primary_released {
                            self.canvas_resize_drag = None;
                            if drag.target_w != self.canvas.width
                                || drag.target_h != self.canvas.height
                            {
                                let mode = if shift_held {
                                    ResizeMode::ScaleBilinear
                                } else {
                                    ResizeMode::CropOrPad
                                };
                                self.apply_resize(drag.target_w, drag.target_h, mode);
                            }
                            ui.ctx().request_repaint();
                        } else {
                            self.canvas_resize_drag = Some(drag);
                        }
                    }

                    // Handle pointer interaction
                    if !handle_consumed {
                        self.handle_canvas_pointer(ui, canvas_rect, zoom, &resp);
                    }

                    ui.add_space(14.0);
                });
                ui.add_space(14.0);
            });
    }

    fn draw_pixel_grid(
        &self,
        painter: &egui::Painter,
        clip_rect: Rect,
        canvas_rect: Rect,
        zoom: f32,
    ) {
        let visible = clip_rect.intersect(canvas_rect);
        if !visible.is_positive() {
            return;
        }
        let grid_color = Color32::from_rgba_unmultiplied(120, 120, 120, 110);
        let stroke = Stroke::new(1.0_f32, grid_color);

        let x_start = (((visible.left() - canvas_rect.left()) / zoom).floor() as i32)
            .clamp(1, self.canvas.width as i32);
        let x_end = (((visible.right() - canvas_rect.left()) / zoom).ceil() as i32)
            .clamp(0, self.canvas.width as i32);
        for px in x_start..x_end {
            let sx = canvas_rect.left() + px as f32 * zoom;
            painter.line_segment(
                [Pos2::new(sx, visible.top()), Pos2::new(sx, visible.bottom())],
                stroke,
            );
        }

        let y_start = (((visible.top() - canvas_rect.top()) / zoom).floor() as i32)
            .clamp(1, self.canvas.height as i32);
        let y_end = (((visible.bottom() - canvas_rect.top()) / zoom).ceil() as i32)
            .clamp(0, self.canvas.height as i32);
        for py in y_start..y_end {
            let sy = canvas_rect.top() + py as f32 * zoom;
            painter.line_segment(
                [Pos2::new(visible.left(), sy), Pos2::new(visible.right(), sy)],
                stroke,
            );
        }
    }

    fn pointer_to_pixel(&self, pos: Pos2, canvas_rect: Rect, zoom: f32, clamp: bool) -> (i32, i32) {
        let fx = ((pos.x - canvas_rect.left()) / zoom).floor() as i32;
        let fy = ((pos.y - canvas_rect.top()) / zoom).floor() as i32;
        if clamp {
            (
                fx.clamp(0, self.canvas.width as i32 - 1),
                fy.clamp(0, self.canvas.height as i32 - 1),
            )
        } else {
            (fx, fy)
        }
    }

    fn update_live_preview(&mut self) {
        if let Some(ActiveDrag::Shape {
            tool,
            start,
            current,
            use_secondary,
        }) = self.active_drag
        {
            if self.preview_dirty || !self.preview_active {
                self.sync_scratch_from_canvas();
                let mut tmp = std::mem::replace(
                    &mut self.scratch_canvas,
                    PixelCanvas::new(1, 1, [0, 0, 0, 0]),
                );
                self.rasterize_shape_onto(&mut tmp, tool, start, current, use_secondary);
                self.scratch_canvas = tmp;
                self.preview_active = true;
                self.preview_dirty = false;
                self.texture_dirty = true;
            }
            return;
        }

        if self.tool == PaintTool::Polygon && !self.polygon_points.is_empty() {
            if self.preview_dirty || !self.preview_active {
                self.sync_scratch_from_canvas();
                let (stroke_c, fill_c) = self.active_colors(self.polygon_use_secondary);
                let mut pts = self.polygon_points.clone();
                if let Some(cur) = self.cursor_pixel {
                    pts.push(cur);
                }
                let mut tmp = std::mem::replace(
                    &mut self.scratch_canvas,
                    PixelCanvas::new(1, 1, [0, 0, 0, 0]),
                );
                draw_polygon(
                    &mut tmp,
                    &pts,
                    self.brush_size.clamp(1, 24),
                    self.shape_fill_mode,
                    stroke_c,
                    fill_c,
                    false,
                );
                self.scratch_canvas = tmp;
                self.preview_active = true;
                self.preview_dirty = false;
                self.texture_dirty = true;
            }
            return;
        }

        if let Some((x, y, text, use_secondary)) = self
            .pending_text
            .as_ref()
            .map(|p| (p.x, p.y, p.text.clone(), p.use_secondary))
        {
            if self.preview_dirty || !self.preview_active {
                self.sync_scratch_from_canvas();
                let (fg, _) = self.active_colors(use_secondary);
                let mut tmp = std::mem::replace(
                    &mut self.scratch_canvas,
                    PixelCanvas::new(1, 1, [0, 0, 0, 0]),
                );
                rasterize_text(&mut tmp, x, y, &text, self.text_scale, fg);
                self.scratch_canvas = tmp;
                self.preview_active = true;
                self.preview_dirty = false;
                self.texture_dirty = true;
            }
            return;
        }

        if self.preview_active {
            self.preview_active = false;
            self.preview_dirty = false;
            self.texture_dirty = true;
        }
    }

    fn handle_canvas_pointer(
        &mut self,
        ui: &mut egui::Ui,
        canvas_rect: Rect,
        zoom: f32,
        resp: &egui::Response,
    ) {
        if let Some(hover_pos) = resp.hover_pos() {
            let (px, py) = self.pointer_to_pixel(hover_pos, canvas_rect, zoom, false);
            let next = if self.canvas.in_bounds(px, py) {
                Some((px, py))
            } else {
                None
            };
            if self.cursor_pixel != next {
                self.cursor_pixel = next;
                if self.tool == PaintTool::Polygon && !self.polygon_points.is_empty() {
                    self.preview_dirty = true;
                }
            }
        } else if !resp.dragged() {
            self.cursor_pixel = None;
        }

        if self.tool == PaintTool::Polygon
            && !self.polygon_points.is_empty()
            && resp.double_clicked()
        {
            self.commit_polygon();
        }

        let pointer = ui.input(|i| i.pointer.clone());
        let interact_pos = resp.interact_pointer_pos().or(pointer.interact_pos());

        let primary_pressed = resp.hovered() && pointer.primary_pressed();
        let secondary_pressed = resp.hovered() && pointer.secondary_pressed();
        let primary_down = pointer.primary_down();
        let secondary_down = pointer.secondary_down();

        if primary_pressed || secondary_pressed {
            let use_secondary = secondary_pressed && !primary_pressed;
            if let Some(pos) = interact_pos {
                let (px, py) = self.pointer_to_pixel(pos, canvas_rect, zoom, true);
                self.on_canvas_pointer_down(px, py, use_secondary, resp.double_clicked());
            }
        }

        // Ongoing drag / hold
        if let Some(pos) = interact_pos {
            let (px, py) = self.pointer_to_pixel(pos, canvas_rect, zoom, true);
            if primary_down || secondary_down {
                self.on_canvas_pointer_drag(px, py);
            }
        }

        // Release
        if pointer.primary_released() || pointer.secondary_released() {
            self.on_canvas_pointer_up();
        }
    }

    fn on_canvas_pointer_down(
        &mut self,
        px: i32,
        py: i32,
        use_secondary: bool,
        double_clicked: bool,
    ) {
        match self.tool {
            PaintTool::Select => {
                if let Some(floating) = &self.floating {
                    if floating.rect().contains(px, py) {
                        self.active_drag = Some(ActiveDrag::MoveFloating {
                            offset: (px - floating.x, py - floating.y),
                        });
                        return;
                    }
                    self.commit_floating();
                }

                if let Some(sel) = self.selection_rect {
                    if sel.contains(px, py) {
                        self.push_undo_snapshot();
                        let buffer = self.canvas.extract_rect(
                            sel.x,
                            sel.y,
                            sel.w,
                            sel.h,
                            self.secondary_color,
                        );
                        self.canvas.fill_rect(
                            sel.x,
                            sel.y,
                            sel.w as i32,
                            sel.h as i32,
                            self.secondary_color,
                        );
                        self.texture_dirty = true;
                        let offset = (px - sel.x, py - sel.y);
                        self.floating = Some(FloatingSelection {
                            x: sel.x,
                            y: sel.y,
                            source_buffer: buffer.clone(),
                            buffer,
                            transparent_bg: self.transparent_selection,
                            texture: None,
                            tex_dirty: true,
                        });
                        self.active_drag = Some(ActiveDrag::MoveFloating { offset });
                        return;
                    }
                }

                self.selection_rect = Some(PixelRect::from_points((px, py), (px, py)));
                self.active_drag = Some(ActiveDrag::NewSelection { start: (px, py) });
            }
            PaintTool::Pencil | PaintTool::Brush | PaintTool::Eraser | PaintTool::Spray => {
                let snapshot = self.canvas.clone();
                let snapshot_rev = self.current_revision;
                let effective_secondary = if self.tool == PaintTool::Eraser {
                    true
                } else {
                    use_secondary
                };
                let (fg, _) = self.active_colors(effective_secondary);
                match self.tool {
                    PaintTool::Pencil => {
                        self.canvas.set_pixel(px, py, fg);
                    }
                    PaintTool::Brush => {
                        draw_brush_stamp(
                            &mut self.canvas,
                            px,
                            py,
                            self.brush_size,
                            self.brush_shape,
                            fg,
                        );
                    }
                    PaintTool::Eraser => {
                        draw_brush_stamp(
                            &mut self.canvas,
                            px,
                            py,
                            self.brush_size,
                            BrushShape::Square,
                            self.secondary_color,
                        );
                    }
                    PaintTool::Spray => {
                        spray_scatter(
                            &mut self.canvas,
                            px,
                            py,
                            self.brush_size.max(3),
                            (self.brush_size as usize * 2).max(6),
                            &mut self.spray_rng,
                            fg,
                        );
                    }
                    _ => {}
                }
                self.texture_dirty = true;
                self.active_drag = Some(ActiveDrag::Freehand {
                    last_pos: (px, py),
                    use_secondary: effective_secondary,
                    snapshot,
                    snapshot_rev,
                });
            }
            PaintTool::FillBucket => {
                let (fg, _) = self.active_colors(use_secondary);
                let prev = self.canvas.clone();
                let changed =
                    flood_fill_scanline(&mut self.canvas, px, py, fg, self.fill_tolerance);
                if changed > 0 {
                    self.undo.push(prev, self.current_revision);
                    self.bump_revision();
                    self.texture_dirty = true;
                }
            }
            PaintTool::Eyedropper => {
                if let Some(px_color) = self.canvas.get_pixel(px, py) {
                    if use_secondary {
                        self.secondary_color = px_color;
                    } else {
                        self.primary_color = px_color;
                    }
                }
            }
            PaintTool::Zoom => {
                self.step_zoom(!use_secondary);
            }
            PaintTool::Line
            | PaintTool::Rectangle
            | PaintTool::RoundedRectangle
            | PaintTool::Ellipse => {
                self.active_drag = Some(ActiveDrag::Shape {
                    tool: self.tool,
                    start: (px, py),
                    current: (px, py),
                    use_secondary,
                });
                self.preview_dirty = true;
            }
            PaintTool::Polygon => {
                if self.polygon_points.is_empty() {
                    self.polygon_use_secondary = use_secondary;
                    self.polygon_points.push((px, py));
                    self.preview_dirty = true;
                } else if use_secondary || double_clicked {
                    if !use_secondary {
                        self.polygon_points.push((px, py));
                    }
                    self.commit_polygon();
                } else {
                    let (sx, sy) = self.polygon_points[0];
                    let near_start = (px - sx).abs() <= 4 && (py - sy).abs() <= 4;
                    if near_start && self.polygon_points.len() >= 3 {
                        self.commit_polygon();
                    } else {
                        self.polygon_points.push((px, py));
                        self.preview_dirty = true;
                    }
                }
            }
            PaintTool::Text => {
                if self.pending_text.is_some() {
                    self.commit_pending_text();
                }
                self.pending_text = Some(PendingText {
                    x: px,
                    y: py,
                    text: String::new(),
                    use_secondary,
                    focus_requested: true,
                });
                self.preview_dirty = true;
            }
        }
    }

    fn on_canvas_pointer_drag(&mut self, px: i32, py: i32) {
        let primary = self.primary_color;
        let secondary = self.secondary_color;
        let Some(drag) = &mut self.active_drag else {
            return;
        };
        match drag {
            ActiveDrag::Freehand {
                last_pos,
                use_secondary,
                ..
            } => {
                let (lx, ly) = *last_pos;
                let fg = if self.tool == PaintTool::Eraser || *use_secondary {
                    secondary
                } else {
                    primary
                };
                match self.tool {
                    PaintTool::Pencil => {
                        if (lx, ly) != (px, py) {
                            draw_bresenham_line(&mut self.canvas, lx, ly, px, py, fg);
                            self.texture_dirty = true;
                        }
                    }
                    PaintTool::Brush => {
                        if (lx, ly) != (px, py) {
                            draw_brush_stroke(
                                &mut self.canvas,
                                lx,
                                ly,
                                px,
                                py,
                                self.brush_size,
                                self.brush_shape,
                                fg,
                            );
                            self.texture_dirty = true;
                        }
                    }
                    PaintTool::Eraser => {
                        if (lx, ly) != (px, py) {
                            draw_brush_stroke(
                                &mut self.canvas,
                                lx,
                                ly,
                                px,
                                py,
                                self.brush_size,
                                BrushShape::Square,
                                self.secondary_color,
                            );
                            self.texture_dirty = true;
                        }
                    }
                    PaintTool::Spray => {
                        spray_scatter(
                            &mut self.canvas,
                            px,
                            py,
                            self.brush_size.max(3),
                            (self.brush_size as usize).max(4),
                            &mut self.spray_rng,
                            fg,
                        );
                        self.texture_dirty = true;
                    }
                    _ => {}
                }
                *last_pos = (px, py);
            }
            ActiveDrag::Shape { current, .. } => {
                if *current != (px, py) {
                    *current = (px, py);
                    self.preview_dirty = true;
                }
            }
            ActiveDrag::NewSelection { start } => {
                self.selection_rect = Some(PixelRect::from_points(*start, (px, py)));
            }
            ActiveDrag::MoveFloating { offset } => {
                if let Some(floating) = &mut self.floating {
                    floating.x = px - offset.0;
                    floating.y = py - offset.1;
                }
            }
            ActiveDrag::ResizeFloating {
                corner,
                anchor_x,
                anchor_y,
                orig_w,
                orig_h,
                preview,
            } => {
                *preview = compute_floating_resize_rect(
                    *corner,
                    *anchor_x,
                    *anchor_y,
                    *orig_w,
                    *orig_h,
                    (px, py),
                    false,
                );
            }
        }
    }

    fn on_canvas_pointer_up(&mut self) {
        let Some(drag) = self.active_drag.take() else {
            return;
        };
        match drag {
            ActiveDrag::Freehand {
                snapshot,
                snapshot_rev,
                ..
            } => {
                if snapshot.pixels != self.canvas.pixels {
                    self.undo.push(snapshot, snapshot_rev);
                    self.bump_revision();
                }
            }
            ActiveDrag::Shape {
                tool,
                start,
                current,
                use_secondary,
            } => {
                self.push_undo_snapshot();
                let mut tmp = std::mem::replace(
                    &mut self.canvas,
                    PixelCanvas::new(1, 1, [0, 0, 0, 0]),
                );
                self.rasterize_shape_onto(&mut tmp, tool, start, current, use_secondary);
                self.canvas = tmp;
                self.preview_active = false;
                self.texture_dirty = true;
            }
            ActiveDrag::ResizeFloating { preview, .. } => {
                self.resize_floating_to(preview);
            }
            ActiveDrag::NewSelection { .. } | ActiveDrag::MoveFloating { .. } => {}
        }
    }

    fn render_status_bar(&self, ui: &mut egui::Ui) {
        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, self.tool.label(), 110.0);

            if let Some(drag) = self.canvas_resize_drag {
                classic_status_pane(
                    ui,
                    &format!(
                        "Resize Canvas: {} x {} px (Hold Shift to Scale)",
                        drag.target_w, drag.target_h
                    ),
                    330.0,
                );
                classic_status_pane(ui, &format!("{}%", self.zoom * 100), 55.0);
                let dirty_txt = if self.has_unsaved_changes() {
                    "Modified"
                } else {
                    "Saved"
                };
                classic_status_pane(ui, dirty_txt, 65.0);
                return;
            }

            let cursor_txt = match self.cursor_pixel {
                Some((x, y)) => format!("{x}, {y} px"),
                None => "-, -".to_string(),
            };
            classic_status_pane(ui, &cursor_txt, 85.0);

            let sel_txt = if let Some(ActiveDrag::ResizeFloating { preview, .. }) = &self.active_drag {
                format!("Sel: {}x{}", preview.w, preview.h)
            } else if let Some(floating) = &self.floating {
                format!("Sel: {}x{}", floating.buffer.width, floating.buffer.height)
            } else if let Some(sel) = self.selection_rect {
                format!("Sel: {}x{}", sel.w, sel.h)
            } else {
                "Sel: -".to_string()
            };
            classic_status_pane(ui, &sel_txt, 90.0);

            classic_status_pane(
                ui,
                &format!("{}x{}", self.canvas.width, self.canvas.height),
                85.0,
            );
            classic_status_pane(ui, &format!("{}%", self.zoom * 100), 55.0);

            let dirty_txt = if self.has_unsaved_changes() {
                "Modified"
            } else {
                "Saved"
            };
            classic_status_pane(ui, dirty_txt, 65.0);
        });
    }

    fn render_dialogs(&mut self, egui_ctx: &egui::Context, base_id: Id) {
        if self.dim_dialog.open {
            let title = if self.dim_dialog.is_new_canvas {
                "New Canvas"
            } else {
                "Resize / Stretch"
            };
            let mut open = self.dim_dialog.open;
            let mut apply = false;
            let mut cancel = false;
            let just_opened = std::mem::take(&mut self.dim_dialog.just_opened);

            let (enter_pressed, esc_pressed) = if just_opened {
                (false, false)
            } else {
                egui_ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)))
            };
            if esc_pressed {
                cancel = true;
            } else if enter_pressed {
                apply = true;
            }

            egui::Window::new(title)
                .id(base_id.with("dim_dialog"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(egui_ctx, |ui| {
                    ui.set_min_width(340.0);
                    ui.label(format!(
                        "Current: {} x {} px (max {MAX_CANVAS_DIM}x{MAX_CANVAS_DIM})",
                        self.canvas.width, self.canvas.height
                    ));
                    ui.add_space(4.0);

                    if !self.dim_dialog.is_new_canvas {
                        ui.horizontal(|ui| {
                            ui.label("Units:");
                            if classic_toggle_button(
                                ui,
                                "Pixels",
                                self.dim_dialog.unit == ResizeUnit::Pixels,
                            )
                            .clicked()
                                && self.dim_dialog.unit != ResizeUnit::Pixels
                            {
                                let pw = self
                                    .dim_dialog
                                    .pct_width_text
                                    .trim()
                                    .parse::<f32>()
                                    .unwrap_or(100.0);
                                let ph = self
                                    .dim_dialog
                                    .pct_height_text
                                    .trim()
                                    .parse::<f32>()
                                    .unwrap_or(100.0);
                                self.dim_dialog.width_text =
                                    pixels_from_percent(pw, self.dim_dialog.base_width)
                                        .to_string();
                                self.dim_dialog.height_text =
                                    pixels_from_percent(ph, self.dim_dialog.base_height)
                                        .to_string();
                                self.dim_dialog.unit = ResizeUnit::Pixels;
                            }
                            if classic_toggle_button(
                                ui,
                                "Percent (%)",
                                self.dim_dialog.unit == ResizeUnit::Percent,
                            )
                            .clicked()
                                && self.dim_dialog.unit != ResizeUnit::Percent
                            {
                                let w = self
                                    .dim_dialog
                                    .width_text
                                    .trim()
                                    .parse::<u32>()
                                    .unwrap_or(self.dim_dialog.base_width);
                                let h = self
                                    .dim_dialog
                                    .height_text
                                    .trim()
                                    .parse::<u32>()
                                    .unwrap_or(self.dim_dialog.base_height);
                                self.dim_dialog.pct_width_text = format_percent(
                                    percent_from_pixels(w, self.dim_dialog.base_width),
                                );
                                self.dim_dialog.pct_height_text = format_percent(
                                    percent_from_pixels(h, self.dim_dialog.base_height),
                                );
                                self.dim_dialog.unit = ResizeUnit::Percent;
                            }
                        });
                        ui.add_space(4.0);
                    }

                    if self.dim_dialog.is_new_canvas || self.dim_dialog.unit == ResizeUnit::Pixels
                    {
                        egui::Grid::new(base_id.with("dim_grid_px"))
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.label("Width (px):");
                                let w_resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.dim_dialog.width_text)
                                        .desired_width(96.0),
                                );
                                if just_opened {
                                    w_resp.request_focus();
                                }
                                if w_resp.changed()
                                    && !self.dim_dialog.is_new_canvas
                                    && self.dim_dialog.keep_aspect
                                {
                                    if let Ok(w) = self.dim_dialog.width_text.trim().parse::<u32>()
                                    {
                                        if w > 0 {
                                            let h = aspect_height_from_width(
                                                w,
                                                self.dim_dialog.base_width,
                                                self.dim_dialog.base_height,
                                            );
                                            self.dim_dialog.height_text = h.to_string();
                                        }
                                    }
                                }
                                ui.end_row();

                                ui.label("Height (px):");
                                let h_resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.dim_dialog.height_text)
                                        .desired_width(96.0),
                                );
                                if h_resp.changed()
                                    && !self.dim_dialog.is_new_canvas
                                    && self.dim_dialog.keep_aspect
                                {
                                    if let Ok(h) =
                                        self.dim_dialog.height_text.trim().parse::<u32>()
                                    {
                                        if h > 0 {
                                            let w = aspect_width_from_height(
                                                h,
                                                self.dim_dialog.base_width,
                                                self.dim_dialog.base_height,
                                            );
                                            self.dim_dialog.width_text = w.to_string();
                                        }
                                    }
                                }
                                ui.end_row();
                            });
                    } else {
                        egui::Grid::new(base_id.with("dim_grid_pct"))
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.label("Width (%):");
                                let pw_resp = ui.add(
                                    egui::TextEdit::singleline(
                                        &mut self.dim_dialog.pct_width_text,
                                    )
                                    .desired_width(96.0),
                                );
                                if just_opened {
                                    pw_resp.request_focus();
                                }
                                if pw_resp.changed() && self.dim_dialog.keep_aspect {
                                    self.dim_dialog.pct_height_text =
                                        self.dim_dialog.pct_width_text.clone();
                                }
                                ui.end_row();

                                ui.label("Height (%):");
                                let ph_resp = ui.add(
                                    egui::TextEdit::singleline(
                                        &mut self.dim_dialog.pct_height_text,
                                    )
                                    .desired_width(96.0),
                                );
                                if ph_resp.changed() && self.dim_dialog.keep_aspect {
                                    self.dim_dialog.pct_width_text =
                                        self.dim_dialog.pct_height_text.clone();
                                }
                                ui.end_row();
                            });

                        let pw = self
                            .dim_dialog
                            .pct_width_text
                            .trim()
                            .parse::<f32>()
                            .unwrap_or(100.0);
                        let ph = self
                            .dim_dialog
                            .pct_height_text
                            .trim()
                            .parse::<f32>()
                            .unwrap_or(100.0);
                        let out_w = pixels_from_percent(pw, self.dim_dialog.base_width);
                        let out_h = pixels_from_percent(ph, self.dim_dialog.base_height);
                        ui.label(
                            RichText::new(format!("Result: {} x {} px", out_w, out_h)).small(),
                        );
                    }

                    if !self.dim_dialog.is_new_canvas {
                        ui.add_space(4.0);
                        if ui
                            .checkbox(&mut self.dim_dialog.keep_aspect, "Keep Aspect Ratio")
                            .changed()
                            && self.dim_dialog.keep_aspect
                        {
                            if self.dim_dialog.unit == ResizeUnit::Pixels {
                                if let Ok(w) = self.dim_dialog.width_text.trim().parse::<u32>() {
                                    if w > 0 {
                                        let h = aspect_height_from_width(
                                            w,
                                            self.dim_dialog.base_width,
                                            self.dim_dialog.base_height,
                                        );
                                        self.dim_dialog.height_text = h.to_string();
                                    }
                                }
                            } else {
                                self.dim_dialog.pct_height_text =
                                    self.dim_dialog.pct_width_text.clone();
                            }
                        }

                        ui.add_space(4.0);
                        ui.radio_value(
                            &mut self.dim_dialog.mode,
                            ResizeMode::ScaleBilinear,
                            "Scale Smooth (Bilinear)",
                        );
                        ui.radio_value(
                            &mut self.dim_dialog.mode,
                            ResizeMode::ScaleNearest,
                            "Scale Crisp (Nearest Neighbor)",
                        );
                        ui.radio_value(
                            &mut self.dim_dialog.mode,
                            ResizeMode::CropOrPad,
                            "Crop / Pad (fill with secondary color)",
                        );
                    }

                    ui.add_space(4.0);
                    if self.dim_dialog.is_new_canvas || self.dim_dialog.unit == ResizeUnit::Pixels
                    {
                        ui.label(RichText::new("Presets:").small().strong());
                        ui.horizontal_wrapped(|ui| {
                            for &(lw, lh, label) in &CANVAS_PRESETS {
                                if classic_button(ui, label).clicked() {
                                    self.dim_dialog.width_text = lw.to_string();
                                    self.dim_dialog.height_text = lh.to_string();
                                    if !self.dim_dialog.is_new_canvas {
                                        let expected_h = aspect_height_from_width(
                                            lw,
                                            self.dim_dialog.base_width,
                                            self.dim_dialog.base_height,
                                        );
                                        if expected_h != lh {
                                            self.dim_dialog.keep_aspect = false;
                                        }
                                    }
                                }
                            }
                        });
                    } else {
                        ui.label(RichText::new("Presets:").small().strong());
                        ui.horizontal_wrapped(|ui| {
                            for pct in [25, 50, 75, 150, 200] {
                                if classic_button(ui, &format!("{pct}%")).clicked() {
                                    self.dim_dialog.pct_width_text = pct.to_string();
                                    self.dim_dialog.pct_height_text = pct.to_string();
                                }
                            }
                        });
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "OK").clicked() {
                            apply = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });

            if apply {
                let (w, h) = if self.dim_dialog.is_new_canvas
                    || self.dim_dialog.unit == ResizeUnit::Pixels
                {
                    let w = self
                        .dim_dialog
                        .width_text
                        .trim()
                        .parse::<u32>()
                        .unwrap_or(self.canvas.width)
                        .clamp(1, MAX_CANVAS_DIM);
                    let h = self
                        .dim_dialog
                        .height_text
                        .trim()
                        .parse::<u32>()
                        .unwrap_or(self.canvas.height)
                        .clamp(1, MAX_CANVAS_DIM);
                    (w, h)
                } else {
                    let pw = self
                        .dim_dialog
                        .pct_width_text
                        .trim()
                        .parse::<f32>()
                        .unwrap_or(100.0);
                    let ph = self
                        .dim_dialog
                        .pct_height_text
                        .trim()
                        .parse::<f32>()
                        .unwrap_or(100.0);
                    (
                        pixels_from_percent(pw, self.dim_dialog.base_width),
                        pixels_from_percent(ph, self.dim_dialog.base_height),
                    )
                };
                if self.dim_dialog.is_new_canvas {
                    self.new_canvas_with_size(w, h);
                } else {
                    self.apply_resize(w, h, self.dim_dialog.mode);
                }
                self.dim_dialog.open = false;
            } else if cancel || !open {
                self.dim_dialog.open = false;
            }
        }

        if self.color_dialog_open {
            let mut open = self.color_dialog_open;
            let mut confirm = false;
            let mut cancel = false;
            let just_opened = std::mem::take(&mut self.color_dialog_just_opened);

            let (enter_pressed, esc_pressed) = if just_opened {
                (false, false)
            } else {
                egui_ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)))
            };
            if esc_pressed {
                cancel = true;
            } else if enter_pressed {
                confirm = true;
            }

            egui::Window::new("Edit Colors")
                .id(base_id.with("color_dialog"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Primary (Left-click)").strong());
                            let mut rgb = [
                                self.primary_color[0],
                                self.primary_color[1],
                                self.primary_color[2],
                            ];
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                self.primary_color = [rgb[0], rgb[1], rgb[2], 255];
                            }
                            for (label, idx) in [("R:", 0), ("G:", 1), ("B:", 2)] {
                                ui.horizontal(|ui| {
                                    ui.label(label);
                                    ui.add(egui::Slider::new(&mut self.primary_color[idx], 0..=255));
                                });
                            }
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Secondary (Right-click)").strong());
                            let mut rgb = [
                                self.secondary_color[0],
                                self.secondary_color[1],
                                self.secondary_color[2],
                            ];
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                self.secondary_color = [rgb[0], rgb[1], rgb[2], 255];
                            }
                            for (label, idx) in [("R:", 0), ("G:", 1), ("B:", 2)] {
                                ui.horizontal(|ui| {
                                    ui.label(label);
                                    ui.add(egui::Slider::new(
                                        &mut self.secondary_color[idx],
                                        0..=255,
                                    ));
                                });
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Swap Primary / Secondary").clicked() {
                            std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
                        }
                        if classic_button(ui, "OK").clicked() {
                            confirm = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                self.color_dialog_open = false;
                self.color_dialog_backup = None;
            } else if cancel || !open {
                if let Some((orig_pri, orig_sec)) = self.color_dialog_backup.take() {
                    self.primary_color = orig_pri;
                    self.secondary_color = orig_sec;
                }
                self.color_dialog_open = false;
            }
        }
    }
}

fn draw_navy_grab_handle(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::ZERO, NAVY_HANDLE);
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, Color32::WHITE),
        StrokeKind::Inside,
    );
}

fn draw_dashed_selection_rect(painter: &egui::Painter, rect: Rect) {
    let dark = Stroke::new(1.0_f32, Color32::from_rgb(0, 0, 128));
    let light = Stroke::new(1.0_f32, Color32::WHITE);
    let edges = [
        (rect.left_top(), rect.right_top()),
        (rect.right_top(), rect.right_bottom()),
        (rect.right_bottom(), rect.left_bottom()),
        (rect.left_bottom(), rect.left_top()),
    ];
    for (p0, p1) in edges {
        let len = (p1 - p0).length();
        if len < 1.0 {
            continue;
        }
        let dir = (p1 - p0) / len;
        let step = 4.0_f32;
        let mut d = 0.0_f32;
        let mut toggle = false;
        while d < len {
            let next = (d + step).min(len);
            painter.line_segment(
                [p0 + dir * d, p0 + dir * next],
                if toggle { light } else { dark },
            );
            toggle = !toggle;
            d = next;
        }
    }
}

impl OctoModule for PaintModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "paint",
            name: "OctoKing Paint",
            description: "Classic pixel-editing studio with brushes, shapes, fill, and palette.",
            category: ModuleCategory::Graphics,
            icon: IconId::Paint,
            default_size: [760.0, 540.0],
            supported_extensions: &["png", "jpg", "jpeg", "bmp", "gif"],
        }
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        let loaded = PixelCanvas::load_from_path(path)?;
        self.floating = None;
        self.selection_rect = None;
        self.pending_text = None;
        self.polygon_points.clear();
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.undo.clear();
        self.canvas = loaded;
        self.scratch_canvas = self.canvas.clone();
        self.current_path = Some(path.to_path_buf());
        self.current_revision = 0;
        self.saved_revision = 0;
        self.next_revision = 0;
        self.preview_active = false;
        self.texture_dirty = true;
        ctx.settings.add_recent_file(path.to_path_buf());
        let _ = ctx.settings.save();
        self.sync_window_title(ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let base_id = ui.id();
        let palette = active_palette(ui.ctx());

        self.handle_shortcuts(ui, ctx);
        self.sync_window_title(ctx);

        egui::TopBottomPanel::top(base_id.with("menu_bar"))
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                self.render_menu_bar(ui, ctx);
            });

        egui::TopBottomPanel::bottom(base_id.with("status_bar"))
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                self.render_status_bar(ui);
            });

        egui::TopBottomPanel::bottom(base_id.with("color_palette"))
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                self.render_color_palette_strip(ui);
            });

        egui::SidePanel::left(base_id.with("tool_palette"))
            .resizable(false)
            .exact_width(92.0)
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                self.render_tool_palette(ui);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.bevel_shadow)
                    .inner_margin(egui::Margin::same(2)),
            )
            .show_inside(ui, |ui| {
                self.render_canvas_area(ui);
            });

        self.render_dialogs(&ctx.egui_ctx.clone(), base_id);
    }

    fn on_shutdown(&mut self) {
        self.undo.clear();
        self.texture = None;
        self.floating = None;
        self.active_drag = None;
        self.canvas_resize_drag = None;
        self.polygon_points.clear();
        self.pending_text = None;
        self.scratch_canvas = PixelCanvas::new(1, 1, [0, 0, 0, 0]);
    }

    fn has_unsaved_changes(&self) -> bool {
        self.current_revision != self.saved_revision || self.floating.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font8x8::measure_text_bounds;
    use image::ImageFormat;
    use octoking_core::SettingsStore;

    #[test]
    fn bresenham_line_draws_horizontal_vertical_and_diagonal() {
        let black = [0, 0, 0, 255];
        let white = [255, 255, 255, 255];
        let mut canvas = PixelCanvas::new(16, 16, white);

        draw_bresenham_line(&mut canvas, 2, 3, 10, 3, black);
        for x in 2..=10 {
            assert_eq!(canvas.get_pixel(x, 3), Some(black));
        }
        assert_eq!(canvas.get_pixel(1, 3), Some(white));
        assert_eq!(canvas.get_pixel(11, 3), Some(white));

        draw_bresenham_line(&mut canvas, 12, 12, 12, 5, black);
        for y in 5..=12 {
            assert_eq!(canvas.get_pixel(12, y), Some(black));
        }

        let mut diag = PixelCanvas::new(10, 10, white);
        draw_bresenham_line(&mut diag, 0, 0, 9, 9, black);
        for i in 0..10 {
            assert_eq!(diag.get_pixel(i, i), Some(black));
        }

        // Out-of-bounds clipping should never panic
        draw_bresenham_line(&mut diag, -5, -5, 15, 15, [255, 0, 0, 255]);
        assert_eq!(diag.get_pixel(5, 5), Some([255, 0, 0, 255]));
    }

    #[test]
    fn non_recursive_scanline_flood_fill_handles_huge_region_and_boundaries() {
        let white = [255, 255, 255, 255];
        let black = [0, 0, 0, 255];
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];

        // 512x512 = 262,144 pixels — would blow the call stack if recursive!
        let mut huge = PixelCanvas::new(512, 512, white);
        draw_rectangle(&mut huge, 100, 100, 200, 200, 1, ShapeFillMode::Outline, black, white);

        let filled_outside = flood_fill_scanline(&mut huge, 0, 0, red, 0);
        // Outside is 512*512 - 101*101 (box + interior)
        assert_eq!(filled_outside, 512 * 512 - 101 * 101);
        assert_eq!(huge.get_pixel(50, 50), Some(red));
        assert_eq!(huge.get_pixel(150, 150), Some(white));
        assert_eq!(huge.get_pixel(100, 100), Some(black));

        // Same color fill with tolerance 0 is a no-op
        assert_eq!(flood_fill_scanline(&mut huge, 0, 0, red, 0), 0);

        // Tolerance fill on near-white pixels
        let mut tol_canvas = PixelCanvas::new(20, 20, [250, 250, 250, 255]);
        tol_canvas.set_pixel(5, 5, [240, 245, 250, 255]);
        tol_canvas.set_pixel(10, 10, [100, 100, 100, 255]);
        let count = flood_fill_scanline(&mut tol_canvas, 0, 0, blue, 15);
        assert_eq!(count, 20 * 20 - 1);
        assert_eq!(tol_canvas.get_pixel(5, 5), Some(blue));
        assert_eq!(tol_canvas.get_pixel(10, 10), Some([100, 100, 100, 255]));
    }

    #[test]
    fn undo_redo_stack_cap_and_dirty_revision_tracking() {
        let mut module = PaintModule::new();
        assert!(!module.has_unsaved_changes());
        assert!(!module.undo.can_undo());

        // Perform 30 edits — undo stack should cap at 25
        for i in 0..30u8 {
            module.push_undo_snapshot();
            module.canvas.set_pixel(0, 0, [i, i, i, 255]);
        }
        assert!(module.has_unsaved_changes());
        assert_eq!(module.undo.undo_len(), 25);

        // Undo 3 times, then redo 2 times
        module.perform_undo();
        assert_eq!(module.canvas.get_pixel(0, 0), Some([28, 28, 28, 255]));
        module.perform_undo();
        assert_eq!(module.canvas.get_pixel(0, 0), Some([27, 27, 27, 255]));
        assert_eq!(module.undo.redo_len(), 2);

        module.perform_redo();
        assert_eq!(module.canvas.get_pixel(0, 0), Some([28, 28, 28, 255]));

        // New edit clears redo stack
        module.push_undo_snapshot();
        assert_eq!(module.undo.redo_len(), 0);

        // Shutdown clears undo & texture
        module.on_shutdown();
        assert_eq!(module.undo.undo_len(), 0);
        assert_eq!(module.undo.redo_len(), 0);

        // Fresh module: edit then undo restores saved clean state
        let mut clean = PaintModule::new();
        clean.push_undo_snapshot();
        clean.canvas.set_pixel(1, 1, [0, 0, 0, 255]);
        assert!(clean.has_unsaved_changes());
        clean.perform_undo();
        assert!(!clean.has_unsaved_changes());
    }

    #[test]
    fn flip_rotate_invert_and_resize_operations() {
        let mut canvas = PixelCanvas::new(3, 2, [0, 0, 0, 255]);
        let c00 = [10, 20, 30, 255];
        let c20 = [40, 50, 60, 255];
        let c01 = [70, 80, 90, 255];
        canvas.set_pixel(0, 0, c00);
        canvas.set_pixel(2, 0, c20);
        canvas.set_pixel(0, 1, c01);

        canvas.flip_horizontal();
        assert_eq!(canvas.get_pixel(2, 0), Some(c00));
        assert_eq!(canvas.get_pixel(0, 0), Some(c20));
        assert_eq!(canvas.get_pixel(2, 1), Some(c01));

        canvas.flip_vertical();
        assert_eq!(canvas.get_pixel(2, 1), Some(c00));
        assert_eq!(canvas.get_pixel(2, 0), Some(c01));

        canvas.invert_colors();
        assert_eq!(canvas.get_pixel(2, 1), Some([245, 235, 225, 255]));

        let mut rot = PixelCanvas::new(3, 2, [255, 255, 255, 255]);
        rot.set_pixel(0, 0, [1, 2, 3, 255]);
        rot.rotate_90_cw();
        assert_eq!((rot.width, rot.height), (2, 3));
        assert_eq!(rot.get_pixel(1, 0), Some([1, 2, 3, 255]));

        rot.resize_crop_pad(4, 4, [9, 9, 9, 255]);
        assert_eq!((rot.width, rot.height), (4, 4));
        assert_eq!(rot.get_pixel(1, 0), Some([1, 2, 3, 255]));
        assert_eq!(rot.get_pixel(3, 3), Some([9, 9, 9, 255]));
    }

    #[test]
    fn png_and_bmp_round_trip_encode_decode() {
        let mut canvas = PixelCanvas::new(32, 24, [255, 255, 255, 255]);
        draw_rectangle(
            &mut canvas,
            4,
            4,
            20,
            18,
            1,
            ShapeFillMode::OutlineAndFill,
            [255, 0, 0, 255],
            [0, 128, 255, 255],
        );
        rasterize_text(&mut canvas, 2, 2, "OK", 1, [0, 0, 0, 255]);

        // PNG round-trip (lossless RGBA)
        let png_bytes = canvas.encode_format(ImageFormat::Png).expect("png encode");
        let decoded_png = PixelCanvas::decode_bytes(&png_bytes).expect("png decode");
        assert_eq!(decoded_png, canvas);

        // BMP round-trip (lossless RGB)
        let bmp_bytes = canvas.encode_format(ImageFormat::Bmp).expect("bmp encode");
        let decoded_bmp = PixelCanvas::decode_bytes(&bmp_bytes).expect("bmp decode");
        assert_eq!((decoded_bmp.width, decoded_bmp.height), (32, 24));
        assert_eq!(decoded_bmp.pixels, canvas.pixels);
    }

    #[test]
    fn shapes_spray_and_bitmap_text_rasterize_cleanly() {
        let white = [255, 255, 255, 255];
        let black = [0, 0, 0, 255];
        let red = [255, 0, 0, 255];

        // Deterministic spray PRNG
        let mut c1 = PixelCanvas::new(40, 40, white);
        let mut c2 = PixelCanvas::new(40, 40, white);
        let mut rng1 = 42u64;
        let mut rng2 = 42u64;
        spray_scatter(&mut c1, 20, 20, 8, 25, &mut rng1, black);
        spray_scatter(&mut c2, 20, 20, 8, 25, &mut rng2, black);
        assert_eq!(c1, c2);

        // Rounded rectangle & ellipse & polygon
        let mut shapes = PixelCanvas::new(64, 64, white);
        draw_rounded_rectangle(
            &mut shapes,
            4,
            4,
            30,
            24,
            1,
            ShapeFillMode::OutlineAndFill,
            black,
            red,
        );
        assert_eq!(shapes.get_pixel(15, 15), Some(red));
        // Corner of bounding box is rounded out
        assert_eq!(shapes.get_pixel(4, 4), Some(white));

        draw_ellipse(&mut shapes, 34, 4, 58, 28, 1, ShapeFillMode::Fill, red, white);
        assert_eq!(shapes.get_pixel(46, 16), Some(red));

        draw_polygon(
            &mut shapes,
            &[(10, 35), (50, 35), (30, 58)],
            1,
            ShapeFillMode::OutlineAndFill,
            black,
            [0, 255, 0, 255],
            true,
        );
        assert_eq!(shapes.get_pixel(30, 45), Some([0, 255, 0, 255]));

        // Bitmap 8x8 font
        let mut text_canvas = PixelCanvas::new(64, 32, white);
        rasterize_text(&mut text_canvas, 2, 2, "Hi!\n98", 1, black);
        let (tw, th) = measure_text_bounds("Hi!\n98", 1);
        assert_eq!((tw, th), (24, 18));
        let non_white = text_canvas
            .pixels
            .chunks_exact(4)
            .filter(|px| *px != white)
            .count();
        assert!(non_white > 20);
    }

    #[test]
    fn on_open_file_loads_image_and_resets_dirty_state() {
        let mut canvas = PixelCanvas::new(16, 12, [12, 34, 56, 255]);
        canvas.set_pixel(3, 4, [200, 100, 50, 255]);
        let tmp_dir = std::env::temp_dir().join("octoking_paint_test");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let path = tmp_dir.join("test_open.png");
        canvas.save_to_path(&path).expect("save png");

        let mut module = PaintModule::new();
        let mut ctx = ServiceContext::new(
            egui::Context::default(),
            SettingsStore::load_or_default(tmp_dir.clone()),
        );
        module.on_open_file(&path, &mut ctx).expect("on_open_file");
        assert_eq!((module.canvas.width, module.canvas.height), (16, 12));
        assert_eq!(module.canvas.get_pixel(3, 4), Some([200, 100, 50, 255]));
        assert!(!module.has_unsaved_changes());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn selection_lift_move_commit_delete_and_eyedropper() {
        let mut module = PaintModule::new();
        module.new_canvas_with_size(20, 20);
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let white = [255, 255, 255, 255];
        module.canvas.fill_rect(2, 2, 4, 4, red);
        module.canvas.set_pixel(15, 15, blue);

        // Eyedropper left & right click
        module.select_tool(PaintTool::Eyedropper);
        module.on_canvas_pointer_down(2, 2, false, false);
        assert_eq!(module.primary_color, red);
        module.on_canvas_pointer_down(15, 15, true, false);
        assert_eq!(module.secondary_color, blue);

        // Restore secondary to white for selection fill-behind
        module.secondary_color = white;
        module.select_tool(PaintTool::Select);

        // Drag selection (2,2)..(5,5)
        module.on_canvas_pointer_down(2, 2, false, false);
        module.on_canvas_pointer_drag(5, 5);
        module.on_canvas_pointer_up();
        assert_eq!(
            module.selection_rect,
            Some(PixelRect {
                x: 2,
                y: 2,
                w: 4,
                h: 4
            })
        );

        // Drag interior to move selection to (8, 8)
        module.on_canvas_pointer_down(3, 3, false, false);
        module.on_canvas_pointer_drag(9, 9);
        module.on_canvas_pointer_up();
        assert!(module.floating.is_some());
        assert_eq!(module.canvas.get_pixel(2, 2), Some(white));

        // Commit floating selection
        module.commit_floating();
        assert!(module.floating.is_none());
        assert_eq!(module.canvas.get_pixel(8, 8), Some(red));
        assert_eq!(module.canvas.get_pixel(11, 11), Some(red));

        // Delete selection clears pixels with secondary color
        module.selection_rect = Some(PixelRect {
            x: 8,
            y: 8,
            w: 4,
            h: 4,
        });
        module.delete_selection();
        assert_eq!(module.canvas.get_pixel(8, 8), Some(white));
    }

    #[test]
    fn resize_bilinear_interpolates_and_preserves_uniform_images() {
        // Uniform image stays exact
        let mut uniform = PixelCanvas::new(4, 3, [42, 128, 210, 255]);
        uniform.resize_bilinear(11, 7);
        assert_eq!((uniform.width, uniform.height), (11, 7));
        for y in 0..7 {
            for x in 0..11 {
                assert_eq!(uniform.get_pixel(x, y), Some([42, 128, 210, 255]));
            }
        }

        // 2x1 black-to-white gradient upscaled to 4x1 smoothly interpolates
        let mut grad = PixelCanvas::new(2, 1, [0, 0, 0, 255]);
        grad.set_pixel(1, 0, [255, 255, 255, 255]);
        grad.resize_bilinear(4, 1);
        assert_eq!((grad.width, grad.height), (4, 1));
        assert_eq!(grad.get_pixel(0, 0), Some([0, 0, 0, 255]));
        let p1 = grad.get_pixel(1, 0).unwrap()[0];
        let p2 = grad.get_pixel(2, 0).unwrap()[0];
        assert!(p1 > 30 && p1 < 100, "expected smooth interpolation at x=1, got {p1}");
        assert!(p2 > 155 && p2 < 225, "expected smooth interpolation at x=2, got {p2}");
        assert_eq!(grad.get_pixel(3, 0), Some([255, 255, 255, 255]));

        // 2x2 downscaled to 1x1 averages all 4 corners
        let mut quad = PixelCanvas::new(2, 2, [0, 0, 0, 255]);
        quad.set_pixel(0, 0, [0, 0, 0, 255]);
        quad.set_pixel(1, 0, [100, 0, 0, 255]);
        quad.set_pixel(0, 1, [0, 200, 0, 255]);
        quad.set_pixel(1, 1, [100, 200, 0, 255]);
        quad.resize_bilinear(1, 1);
        assert_eq!((quad.width, quad.height), (1, 1));
        assert_eq!(quad.get_pixel(0, 0), Some([50, 100, 0, 255]));
    }

    #[test]
    fn aspect_ratio_and_percent_helpers() {
        assert_eq!(aspect_height_from_width(400, 800, 600), 300);
        assert_eq!(aspect_width_from_height(300, 800, 600), 400);
        assert_eq!(aspect_height_from_width(1280, 1920, 1080), 720);
        assert_eq!(aspect_width_from_height(1920, 1080, 1920), 1080);
        assert_eq!(aspect_height_from_width(1, 1000, 10), 1);

        assert_eq!(pixels_from_percent(50.0, 800), 400);
        assert_eq!(pixels_from_percent(200.0, 600), 1200);
        assert_eq!(pixels_from_percent(0.0, 800), 1);
        assert!((percent_from_pixels(400, 800) - 50.0).abs() < 0.01);
    }

    #[test]
    fn floating_selection_resize_and_aspect_lock_and_commit() {
        // Test corner geometry with and without Shift aspect-lock
        let se_free = compute_floating_resize_rect(
            FloatingCorner::SE,
            10,
            10,
            20,
            10,
            (50, 40),
            false,
        );
        assert_eq!(se_free, PixelRect { x: 10, y: 10, w: 40, h: 30 });

        let se_locked = compute_floating_resize_rect(
            FloatingCorner::SE,
            10,
            10,
            20,
            10,
            (50, 15),
            true,
        );
        assert_eq!(se_locked, PixelRect { x: 10, y: 10, w: 40, h: 20 });

        let nw_locked = compute_floating_resize_rect(
            FloatingCorner::NW,
            30,
            20,
            20,
            10,
            (20, 0),
            true,
        );
        // anchor (30,20), raw_w=10 (0.5x), raw_h=20 (2.0x) -> scale=2.0 -> 40x20 anchored at bottom-right (30,20)
        assert_eq!(nw_locked, PixelRect { x: -10, y: 0, w: 40, h: 20 });

        // Test module floating resize + commit + undo
        let mut module = PaintModule::new();
        module.new_canvas_with_size(64, 64);
        let red = [255, 0, 0, 255];
        let mut pasted = PixelCanvas::new(10, 10, red);
        pasted.set_pixel(0, 0, [0, 0, 255, 255]);
        module.place_floating_buffer(pasted);
        assert!(module.floating.is_some());

        // Resize floating down then back up; source_buffer keeps quality intact
        module.resize_floating_to(PixelRect { x: 4, y: 6, w: 2, h: 2 });
        assert_eq!(module.floating.as_ref().unwrap().buffer.width, 2);
        module.resize_floating_to(PixelRect { x: 4, y: 6, w: 20, h: 20 });
        let f = module.floating.as_ref().unwrap();
        assert_eq!((f.x, f.y, f.buffer.width, f.buffer.height), (4, 6, 20, 20));
        assert_eq!(f.source_buffer.width, 10);

        module.commit_floating();
        assert!(module.floating.is_none());
        assert_eq!(module.canvas.get_pixel(15, 15), Some(red));

        // Undo removes the committed resized paste
        module.perform_undo();
        assert_eq!(module.canvas.get_pixel(15, 15), Some([255, 255, 255, 255]));
    }

    #[test]
    fn quick_new_clears_path_handles_floating_and_is_undoable() {
        let mut module = PaintModule::new();
        module.new_canvas_with_size(32, 24);
        module.current_path = Some(PathBuf::from("example.png"));

        // Draw onto canvas and also place a floating selection
        let green = [0, 200, 0, 255];
        let blue = [0, 0, 255, 255];
        module.canvas.set_pixel(5, 5, green);
        module.place_floating_buffer(PixelCanvas::new(4, 4, blue));

        module.new_blank_canvas();

        assert_eq!((module.canvas.width, module.canvas.height), (32, 24));
        assert!(module.current_path.is_none());
        assert!(module.floating.is_none());
        assert_eq!(module.canvas.get_pixel(5, 5), Some([255, 255, 255, 255]));
        assert_eq!(module.canvas.get_pixel(0, 0), Some([255, 255, 255, 255]));
        assert!(module.undo.can_undo());

        // Undo restores canvas right before quick New (including committed floating pixels)
        module.perform_undo();
        assert_eq!(module.canvas.get_pixel(5, 5), Some(green));
        assert_eq!(module.canvas.get_pixel(0, 0), Some(blue));
    }
}
