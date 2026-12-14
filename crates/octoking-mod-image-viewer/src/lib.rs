pub mod imaging;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{
    Color32, ColorImage, CornerRadius, Id, Key, Modifiers, Order, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2,
};
use image::RgbaImage;
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::{
    active_palette, bevel_frame_raised, bevel_frame_sunken, classic_button, classic_menu_bar,
    classic_separator, classic_status_bar, classic_status_pane, classic_toggle_button,
    classic_toolbar_strip, classic_vertical_separator, draw_bevel_rect,
};

use crate::imaging::{
    apply_brightness_contrast, clamp_crop_rect, crop_image, discover_sibling_images,
    flip_horizontal, flip_vertical, format_aspect_ratio, format_file_size, load_image_rgba,
    orientation_label, rotate_90_ccw, rotate_90_cw, save_image_copy, ImageRect, LoadedImageMeta,
    IMAGE_EXTENSIONS,
};

const SLIDESHOW_MIN_SECS: u64 = 1;
const SLIDESHOW_MAX_SECS: u64 = 15;
const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum ZoomMode {
    Fit,
    Custom(f32),
}

#[derive(Debug, Clone)]
struct CropDragState {
    anchor_px: (i32, i32),
    current_px: (i32, i32),
    dragging: bool,
}

impl CropDragState {
    fn to_image_rect(&self, width: u32, height: u32) -> Option<ImageRect> {
        clamp_crop_rect(
            self.anchor_px.0,
            self.anchor_px.1,
            self.current_px.0,
            self.current_px.1,
            width,
            height,
        )
    }
}

pub struct ImageViewerModule {
    current_path: Option<PathBuf>,
    siblings: Vec<PathBuf>,
    current_index: usize,

    original_rgba: Option<RgbaImage>,
    working_rgba: Option<RgbaImage>,
    display_rgba: Option<RgbaImage>,
    image_meta: Option<LoadedImageMeta>,
    texture: Option<TextureHandle>,
    tex_dirty: bool,
    transformed_since_load: bool,

    brightness: i32,
    contrast: i32,

    zoom_mode: ZoomMode,
    effective_zoom: f32,
    pan_offset: Vec2,

    crop_mode: bool,
    crop_drag: Option<CropDragState>,

    slideshow_playing: bool,
    slideshow_interval_secs: u64,
    slideshow_last_tick: Instant,

    info_panel_open: bool,
    adjustments_bar_open: bool,
    shortcuts_dialog_open: bool,
    shortcuts_dialog_pos: Option<Pos2>,
    last_error: Option<String>,
}

impl Default for ImageViewerModule {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageViewerModule {
    pub fn new() -> Self {
        Self {
            current_path: None,
            siblings: Vec::new(),
            current_index: 0,
            original_rgba: None,
            working_rgba: None,
            display_rgba: None,
            image_meta: None,
            texture: None,
            tex_dirty: false,
            transformed_since_load: false,
            brightness: 0,
            contrast: 0,
            zoom_mode: ZoomMode::Fit,
            effective_zoom: 1.0,
            pan_offset: Vec2::ZERO,
            crop_mode: false,
            crop_drag: None,
            slideshow_playing: false,
            slideshow_interval_secs: 3,
            slideshow_last_tick: Instant::now(),
            info_panel_open: true,
            adjustments_bar_open: true,
            shortcuts_dialog_open: false,
            shortcuts_dialog_pos: None,
            last_error: None,
        }
    }

    fn has_image(&self) -> bool {
        self.working_rgba.is_some()
    }

    fn current_dimensions(&self) -> (u32, u32) {
        self.working_rgba
            .as_ref()
            .map(|img| (img.width(), img.height()))
            .unwrap_or((0, 0))
    }

    fn open_image_file(
        &mut self,
        path: &Path,
        rescan_siblings: bool,
        ctx: &mut ServiceContext,
    ) -> Result<(), String> {
        let (rgba, meta) = load_image_rgba(path)?;
        if rescan_siblings || self.siblings.is_empty() {
            let (siblings, idx) = discover_sibling_images(path);
            self.siblings = siblings;
            self.current_index = idx;
        } else if let Some(pos) = self.siblings.iter().position(|p| p == path) {
            self.current_index = pos;
        }

        self.current_path = Some(path.to_path_buf());
        self.original_rgba = Some(rgba.clone());
        self.working_rgba = Some(rgba);
        self.display_rgba = None;
        self.image_meta = Some(meta);
        self.tex_dirty = true;
        self.transformed_since_load = false;
        self.brightness = 0;
        self.contrast = 0;
        self.zoom_mode = ZoomMode::Fit;
        self.pan_offset = Vec2::ZERO;
        self.crop_mode = false;
        self.crop_drag = None;
        self.last_error = None;
        self.slideshow_last_tick = Instant::now();

        ctx.settings.add_recent_file(path.to_path_buf());
        let file_label = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        ctx.push_command(ModuleCommand::SetTitle(format!(
            "{file_label} - OctoKing Image Viewer"
        )));
        Ok(())
    }

    fn prompt_open_file(&mut self, ctx: &mut ServiceContext) {
        if let Some(path) = ctx.open_file(
            "Open Image",
            &[
                ("Image Files", IMAGE_EXTENSIONS),
                ("PNG", &["png"]),
                ("JPEG", &["jpg", "jpeg"]),
                ("BMP", &["bmp"]),
                ("GIF", &["gif"]),
                ("WebP", &["webp"]),
            ],
        ) {
            if let Err(err) = self.open_image_file(&path, true, ctx) {
                self.last_error = Some(err.clone());
                ctx.notify_error(err);
            }
        }
    }

    fn prompt_save_copy(&mut self, ctx: &mut ServiceContext) {
        self.ensure_display_rgba();
        let Some(ref img) = self.display_rgba else {
            return;
        };
        let default_name = self
            .current_path
            .as_ref()
            .map(|p| {
                let stem = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "image".to_string());
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp"))
                    .unwrap_or_else(|| "png".to_string());
                format!("{stem}_copy.{ext}")
            })
            .unwrap_or_else(|| "image_copy.png".to_string());

        if let Some(out_path) = ctx.save_file(
            "Save Image Copy",
            &default_name,
            &[
                ("PNG Image (*.png)", &["png"]),
                ("JPEG Image (*.jpg, *.jpeg)", &["jpg", "jpeg"]),
                ("Bitmap Image (*.bmp)", &["bmp"]),
                ("WebP Image (*.webp)", &["webp"]),
            ],
        ) {
            match save_image_copy(img, &out_path) {
                Ok(()) => {
                    ctx.notify_info(format!("Saved copy to '{}'", out_path.display()));
                }
                Err(err) => {
                    ctx.notify_error(err);
                }
            }
        }
    }

    fn navigate_to_index(&mut self, target_idx: usize, ctx: &mut ServiceContext) {
        if self.siblings.is_empty() {
            return;
        }
        let idx = target_idx % self.siblings.len();
        let path = self.siblings[idx].clone();
        self.current_index = idx;
        if let Err(err) = self.open_image_file(&path, false, ctx) {
            self.last_error = Some(err.clone());
            ctx.notify_error(err);
        }
    }

    fn prev_image(&mut self, ctx: &mut ServiceContext) {
        if self.siblings.len() <= 1 {
            return;
        }
        let next_idx = if self.current_index == 0 {
            self.siblings.len() - 1
        } else {
            self.current_index - 1
        };
        self.navigate_to_index(next_idx, ctx);
    }

    fn next_image(&mut self, ctx: &mut ServiceContext) {
        if self.siblings.len() <= 1 {
            return;
        }
        let next_idx = (self.current_index + 1) % self.siblings.len();
        self.navigate_to_index(next_idx, ctx);
    }

    fn first_image(&mut self, ctx: &mut ServiceContext) {
        if !self.siblings.is_empty() {
            self.navigate_to_index(0, ctx);
        }
    }

    fn last_image(&mut self, ctx: &mut ServiceContext) {
        if !self.siblings.is_empty() {
            self.navigate_to_index(self.siblings.len() - 1, ctx);
        }
    }

    fn apply_rotate_cw(&mut self) {
        if let Some(img) = self.working_rgba.take() {
            self.working_rgba = Some(rotate_90_cw(&img));
            self.mark_working_changed();
        }
    }

    fn apply_rotate_ccw(&mut self) {
        if let Some(img) = self.working_rgba.take() {
            self.working_rgba = Some(rotate_90_ccw(&img));
            self.mark_working_changed();
        }
    }

    fn apply_flip_h(&mut self) {
        if let Some(img) = self.working_rgba.take() {
            self.working_rgba = Some(flip_horizontal(&img));
            self.mark_working_changed();
        }
    }

    fn apply_flip_v(&mut self) {
        if let Some(img) = self.working_rgba.take() {
            self.working_rgba = Some(flip_vertical(&img));
            self.mark_working_changed();
        }
    }

    fn mark_working_changed(&mut self) {
        self.transformed_since_load = true;
        self.display_rgba = None;
        self.tex_dirty = true;
        self.crop_drag = None;
    }

    fn apply_active_crop(&mut self) -> bool {
        let Some(ref img) = self.working_rgba else {
            return false;
        };
        let Some(ref drag) = self.crop_drag else {
            return false;
        };
        let Some(rect) = drag.to_image_rect(img.width(), img.height()) else {
            return false;
        };
        if let Some(cropped) = crop_image(img, rect) {
            self.working_rgba = Some(cropped);
            self.transformed_since_load = true;
            self.display_rgba = None;
            self.tex_dirty = true;
            self.crop_mode = false;
            self.crop_drag = None;
            self.pan_offset = Vec2::ZERO;
            return true;
        }
        false
    }

    fn reset_adjustments(&mut self) {
        if self.brightness != 0 || self.contrast != 0 {
            self.brightness = 0;
            self.contrast = 0;
            self.display_rgba = None;
            self.tex_dirty = true;
        }
    }

    fn revert_all(&mut self) {
        if let Some(orig) = self.original_rgba.clone() {
            self.working_rgba = Some(orig);
            self.transformed_since_load = false;
            self.brightness = 0;
            self.contrast = 0;
            self.display_rgba = None;
            self.tex_dirty = true;
            self.crop_mode = false;
            self.crop_drag = None;
            self.pan_offset = Vec2::ZERO;
        }
    }

    fn ensure_display_rgba(&mut self) {
        if self.display_rgba.is_some() {
            return;
        }
        if let Some(ref working) = self.working_rgba {
            let adjusted = apply_brightness_contrast(working, self.brightness, self.contrast);
            self.display_rgba = Some(adjusted);
        }
    }

    fn ensure_texture(&mut self, egui_ctx: &egui::Context) {
        if !self.tex_dirty && self.texture.is_some() {
            return;
        }
        self.ensure_display_rgba();
        let Some(ref img) = self.display_rgba else {
            self.texture = None;
            self.tex_dirty = false;
            return;
        };

        let size = [img.width() as usize, img.height() as usize];
        let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let opts = TextureOptions::LINEAR;
        if let Some(tex) = &mut self.texture {
            tex.set(color_image, opts);
        } else {
            self.texture = Some(egui_ctx.load_texture("octoking_image_viewer_tex", color_image, opts));
        }
        self.tex_dirty = false;
    }

    fn toggle_slideshow(&mut self, ctx: &mut ServiceContext) {
        if self.siblings.len() <= 1 {
            self.slideshow_playing = false;
            if self.has_image() {
                ctx.notify_info("Slideshow requires at least 2 images in the folder.");
            }
            return;
        }
        self.slideshow_playing = !self.slideshow_playing;
        self.slideshow_last_tick = Instant::now();
    }

    fn tick_slideshow(&mut self, egui_ctx: &egui::Context, ctx: &mut ServiceContext) {
        if !self.slideshow_playing {
            return;
        }
        if self.siblings.len() <= 1 {
            self.slideshow_playing = false;
            return;
        }
        let interval = Duration::from_secs(self.slideshow_interval_secs.clamp(SLIDESHOW_MIN_SECS, SLIDESHOW_MAX_SECS));
        let elapsed = self.slideshow_last_tick.elapsed();
        if elapsed >= interval {
            self.next_image(ctx);
            self.slideshow_last_tick = Instant::now();
            egui_ctx.request_repaint_after(interval);
        } else {
            let remaining = interval.saturating_sub(elapsed);
            egui_ctx.request_repaint_after(remaining.min(Duration::from_millis(250)));
        }
    }

    fn handle_shortcuts(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        if ui.ctx().wants_keyboard_input() {
            return;
        }

        let mut prev = false;
        let mut next = false;
        let mut first = false;
        let mut last = false;
        let mut toggle_slide = false;
        let mut open_dlg = false;
        let mut save_dlg = false;
        let mut zoom_in = false;
        let mut zoom_out = false;
        let mut zoom_fit = false;
        let mut zoom_100 = false;
        let mut esc = false;
        let mut enter = false;

        ui.input_mut(|i| {
            if i.consume_key(Modifiers::CTRL, Key::O) {
                open_dlg = true;
            }
            if i.consume_key(Modifiers::CTRL, Key::S) {
                save_dlg = true;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                prev = true;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                next = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Home) {
                first = true;
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                last = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Space) {
                toggle_slide = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Plus) || i.consume_key(Modifiers::NONE, Key::Equals) {
                zoom_in = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Minus) {
                zoom_out = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Num0) {
                zoom_fit = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Num1) {
                zoom_100 = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                esc = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                enter = true;
            }
        });

        if open_dlg {
            self.prompt_open_file(ctx);
        }
        if save_dlg && self.has_image() {
            self.prompt_save_copy(ctx);
        }
        if prev {
            self.prev_image(ctx);
        }
        if next {
            self.next_image(ctx);
        }
        if first {
            self.first_image(ctx);
        }
        if last {
            self.last_image(ctx);
        }
        if toggle_slide {
            self.toggle_slideshow(ctx);
        }
        if zoom_in {
            self.step_zoom(1.25);
        }
        if zoom_out {
            self.step_zoom(0.8);
        }
        if zoom_fit {
            self.zoom_mode = ZoomMode::Fit;
            self.pan_offset = Vec2::ZERO;
        }
        if zoom_100 {
            self.zoom_mode = ZoomMode::Custom(1.0);
            self.pan_offset = Vec2::ZERO;
        }
        if esc {
            if self.crop_mode {
                self.crop_mode = false;
                self.crop_drag = None;
            } else if self.slideshow_playing {
                self.slideshow_playing = false;
            }
        }
        if enter && self.crop_mode {
            self.apply_active_crop();
        }
    }

    fn step_zoom(&mut self, factor: f32) {
        let next = (self.effective_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom_mode = ZoomMode::Custom(next);
    }

    fn render_menu_bar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let has_img = self.has_image();
        let has_multi = self.siblings.len() > 1;

        classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Open...  (Ctrl+O)").clicked() {
                    ui.close_menu();
                    self.prompt_open_file(ctx);
                }
                if ui
                    .add_enabled(has_img, egui::Button::new("Save As Copy...  (Ctrl+S)"))
                    .clicked()
                {
                    ui.close_menu();
                    self.prompt_save_copy(ctx);
                }
                classic_separator(ui);
                if ui
                    .add_enabled(self.current_path.is_some(), egui::Button::new("Edit in Paint"))
                    .clicked()
                {
                    ui.close_menu();
                    if let Some(path) = self.current_path.clone() {
                        ctx.push_command(ModuleCommand::OpenModule {
                            module_id: "paint".to_string(),
                            file: Some(path),
                        });
                    }
                }
                if ui
                    .add_enabled(self.current_path.is_some(), egui::Button::new("Open Location"))
                    .clicked()
                {
                    ui.close_menu();
                    if let Some(path) = self.current_path.clone() {
                        ctx.push_command(ModuleCommand::RevealInFolder(path));
                    }
                }
                classic_separator(ui);
                if ui.button("Close").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::RequestClose);
                }
            });

            ui.menu_button("View", |ui| {
                if ui
                    .add_enabled(has_multi, egui::Button::new("Previous Image  (Left)"))
                    .clicked()
                {
                    ui.close_menu();
                    self.prev_image(ctx);
                }
                if ui
                    .add_enabled(has_multi, egui::Button::new("Next Image  (Right)"))
                    .clicked()
                {
                    ui.close_menu();
                    self.next_image(ctx);
                }
                if ui
                    .add_enabled(has_multi, egui::Button::new("First Image  (Home)"))
                    .clicked()
                {
                    ui.close_menu();
                    self.first_image(ctx);
                }
                if ui
                    .add_enabled(has_multi, egui::Button::new("Last Image  (End)"))
                    .clicked()
                {
                    ui.close_menu();
                    self.last_image(ctx);
                }
                classic_separator(ui);
                if ui
                    .selectable_label(matches!(self.zoom_mode, ZoomMode::Fit), "Fit to Window  (0)")
                    .clicked()
                {
                    self.zoom_mode = ZoomMode::Fit;
                    self.pan_offset = Vec2::ZERO;
                    ui.close_menu();
                }
                for &(pct, scale) in &[("100%  (1)", 1.0_f32), ("200%", 2.0), ("400%", 4.0)] {
                    let active = matches!(self.zoom_mode, ZoomMode::Custom(z) if (z - scale).abs() < 0.01);
                    if ui.selectable_label(active, pct).clicked() {
                        self.zoom_mode = ZoomMode::Custom(scale);
                        self.pan_offset = Vec2::ZERO;
                        ui.close_menu();
                    }
                }
                if ui.button("Zoom In  (+)").clicked() {
                    self.step_zoom(1.25);
                    ui.close_menu();
                }
                if ui.button("Zoom Out  (-)").clicked() {
                    self.step_zoom(0.8);
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.checkbox(&mut self.info_panel_open, "Info Panel").clicked() {
                    ui.close_menu();
                }
                if ui
                    .checkbox(&mut self.adjustments_bar_open, "Adjustments Bar")
                    .clicked()
                {
                    ui.close_menu();
                }
            });

            ui.menu_button("Image", |ui| {
                ui.add_enabled_ui(has_img, |ui| {
                    if ui.button("Rotate 90° CW").clicked() {
                        self.apply_rotate_cw();
                        ui.close_menu();
                    }
                    if ui.button("Rotate 90° CCW").clicked() {
                        self.apply_rotate_ccw();
                        ui.close_menu();
                    }
                    if ui.button("Flip Horizontal").clicked() {
                        self.apply_flip_h();
                        ui.close_menu();
                    }
                    if ui.button("Flip Vertical").clicked() {
                        self.apply_flip_v();
                        ui.close_menu();
                    }
                    classic_separator(ui);
                    if ui.checkbox(&mut self.crop_mode, "Crop Mode").clicked() {
                        if !self.crop_mode {
                            self.crop_drag = None;
                        }
                        ui.close_menu();
                    }
                    classic_separator(ui);
                    if ui.button("Reset Adjustments").clicked() {
                        self.reset_adjustments();
                        ui.close_menu();
                    }
                    if ui.button("Revert to Original").clicked() {
                        self.revert_all();
                        ui.close_menu();
                    }
                });
            });

            ui.menu_button("Slideshow", |ui| {
                let play_label = if self.slideshow_playing {
                    "Pause Slideshow  (Space)"
                } else {
                    "Play Slideshow  (Space)"
                };
                if ui.button(play_label).clicked() {
                    self.toggle_slideshow(ctx);
                    ui.close_menu();
                }
                classic_separator(ui);
                ui.label(RichText::new("Interval (seconds):").small());
                for secs in [1_u64, 2, 3, 5, 10, 15] {
                    if ui
                        .selectable_label(self.slideshow_interval_secs == secs, format!("{secs}s"))
                        .clicked()
                    {
                        self.slideshow_interval_secs = secs;
                        self.slideshow_last_tick = Instant::now();
                        ui.close_menu();
                    }
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Keyboard Shortcuts...").clicked() {
                    self.shortcuts_dialog_open = true;
                    ui.close_menu();
                }
                if ui.button("Credits").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::ShowCredits);
                }
            });
        });
    }

    fn render_toolbar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let has_img = self.has_image();
        let has_multi = self.siblings.len() > 1;
        let has_path = self.current_path.is_some();

        classic_toolbar_strip(ui, |ui| {
            if classic_button(ui, "Open...").clicked() {
                self.prompt_open_file(ctx);
            }
            if ui
                .add_enabled_ui(has_multi, |ui| {
                    classic_button(ui, "< Prev").on_hover_text("Previous image in folder (Left)")
                })
                .inner
                .clicked()
            {
                self.prev_image(ctx);
            }
            if ui
                .add_enabled_ui(has_multi, |ui| {
                    classic_button(ui, "Next >").on_hover_text("Next image in folder (Right)")
                })
                .inner
                .clicked()
            {
                self.next_image(ctx);
            }

            classic_vertical_separator(ui);

            let slide_label = if self.slideshow_playing {
                "Pause"
            } else {
                "Play"
            };
            if classic_toggle_button(ui, slide_label, self.slideshow_playing)
                .on_hover_text("Play / Pause slideshow (Space)")
                .clicked()
            {
                self.toggle_slideshow(ctx);
            }
            if classic_button(ui, "-")
                .on_hover_text("Decrease slideshow interval")
                .clicked()
            {
                self.slideshow_interval_secs = self
                    .slideshow_interval_secs
                    .saturating_sub(1)
                    .max(SLIDESHOW_MIN_SECS);
            }
            ui.label(RichText::new(format!("{}s", self.slideshow_interval_secs)).small())
                .on_hover_text("Slideshow interval (1-15s)");
            if classic_button(ui, "+")
                .on_hover_text("Increase slideshow interval")
                .clicked()
            {
                self.slideshow_interval_secs =
                    (self.slideshow_interval_secs + 1).min(SLIDESHOW_MAX_SECS);
            }

            classic_vertical_separator(ui);

            if ui
                .add_enabled_ui(has_img, |ui| {
                    classic_toggle_button(ui, "Fit", matches!(self.zoom_mode, ZoomMode::Fit))
                        .on_hover_text("Fit image to window (0)")
                })
                .inner
                .clicked()
            {
                self.zoom_mode = ZoomMode::Fit;
                self.pan_offset = Vec2::ZERO;
            }
            for &(label, scale) in &[("100%", 1.0_f32), ("200%", 2.0), ("400%", 4.0)] {
                let active =
                    matches!(self.zoom_mode, ZoomMode::Custom(z) if (z - scale).abs() < 0.01);
                if ui
                    .add_enabled_ui(has_img, |ui| classic_toggle_button(ui, label, active))
                    .inner
                    .clicked()
                {
                    self.zoom_mode = ZoomMode::Custom(scale);
                    self.pan_offset = Vec2::ZERO;
                }
            }

            classic_vertical_separator(ui);

            if ui
                .add_enabled_ui(has_img, |ui| {
                    classic_button(ui, "Rot CCW").on_hover_text("Rotate 90° counter-clockwise")
                })
                .inner
                .clicked()
            {
                self.apply_rotate_ccw();
            }
            if ui
                .add_enabled_ui(has_img, |ui| {
                    classic_button(ui, "Rot CW").on_hover_text("Rotate 90° clockwise")
                })
                .inner
                .clicked()
            {
                self.apply_rotate_cw();
            }
            if ui
                .add_enabled_ui(has_img, |ui| {
                    classic_button(ui, "Flip H").on_hover_text("Flip horizontal")
                })
                .inner
                .clicked()
            {
                self.apply_flip_h();
            }
            if ui
                .add_enabled_ui(has_img, |ui| {
                    classic_button(ui, "Flip V").on_hover_text("Flip vertical")
                })
                .inner
                .clicked()
            {
                self.apply_flip_v();
            }
            if ui
                .add_enabled_ui(has_img, |ui| {
                    classic_toggle_button(ui, "Crop", self.crop_mode)
                        .on_hover_text("Toggle interactive crop selection")
                })
                .inner
                .clicked()
            {
                self.crop_mode = !self.crop_mode;
                if !self.crop_mode {
                    self.crop_drag = None;
                }
            }

            classic_vertical_separator(ui);

            if ui
                .add_enabled_ui(has_img, |ui| {
                    classic_button(ui, "Save Copy...")
                        .on_hover_text("Save transformed & adjusted copy (Ctrl+S)")
                })
                .inner
                .clicked()
            {
                self.prompt_save_copy(ctx);
            }
            if ui
                .add_enabled_ui(has_path, |ui| {
                    classic_button(ui, "Edit in Paint")
                        .on_hover_text("Open current file in OctoKing Paint")
                })
                .inner
                .clicked()
            {
                if let Some(path) = self.current_path.clone() {
                    ctx.push_command(ModuleCommand::OpenModule {
                        module_id: "paint".to_string(),
                        file: Some(path),
                    });
                }
            }
            if ui
                .add_enabled_ui(has_path, |ui| {
                    classic_button(ui, "Open Location")
                        .on_hover_text("Reveal current file in folder")
                })
                .inner
                .clicked()
            {
                if let Some(path) = self.current_path.clone() {
                    ctx.push_command(ModuleCommand::RevealInFolder(path));
                }
            }

            classic_vertical_separator(ui);

            if classic_toggle_button(ui, "Adjust", self.adjustments_bar_open)
                .on_hover_text("Show/hide brightness & contrast adjustments")
                .clicked()
            {
                self.adjustments_bar_open = !self.adjustments_bar_open;
            }
            if classic_toggle_button(ui, "Info", self.info_panel_open)
                .on_hover_text("Show/hide image info panel")
                .clicked()
            {
                self.info_panel_open = !self.info_panel_open;
            }
        });
    }

    fn render_adjustments_or_crop_bar(&mut self, ui: &mut Ui) {
        if !self.has_image() {
            return;
        }
        if !self.adjustments_bar_open && !self.crop_mode {
            return;
        }

        classic_toolbar_strip(ui, |ui| {
            if self.crop_mode {
                let (w, h) = self.current_dimensions();
                let crop_rect = self
                    .crop_drag
                    .as_ref()
                    .and_then(|d| d.to_image_rect(w, h));
                if let Some(r) = crop_rect {
                    ui.label(
                        RichText::new(format!(
                            "Crop Selection: ({}, {}) {} x {} px",
                            r.x, r.y, r.width, r.height
                        ))
                        .strong(),
                    );
                } else {
                    ui.label("Crop Mode: Click and drag a rectangle on the image.");
                }
                ui.add_enabled_ui(crop_rect.is_some(), |ui| {
                    if classic_button(ui, "Apply Crop").clicked() {
                        self.apply_active_crop();
                    }
                });
                if classic_button(ui, "Cancel").clicked() {
                    self.crop_mode = false;
                    self.crop_drag = None;
                }
                if self.adjustments_bar_open {
                    classic_vertical_separator(ui);
                }
            }

            if self.adjustments_bar_open {
                ui.label("Brightness:");
                let b_resp = ui.add(
                    egui::Slider::new(&mut self.brightness, -100..=100)
                        .show_value(true)
                        .clamping(egui::SliderClamping::Always),
                );
                ui.label("Contrast:");
                let c_resp = ui.add(
                    egui::Slider::new(&mut self.contrast, -100..=100)
                        .show_value(true)
                        .clamping(egui::SliderClamping::Always),
                );
                if b_resp.changed() || c_resp.changed() {
                    self.display_rgba = None;
                    self.tex_dirty = true;
                }

                let has_bc = self.brightness != 0 || self.contrast != 0;
                ui.add_enabled_ui(has_bc, |ui| {
                    if classic_button(ui, "Reset Adjustments").clicked() {
                        self.reset_adjustments();
                    }
                });

                if self.transformed_since_load {
                    if classic_button(ui, "Revert Original").clicked() {
                        self.revert_all();
                    }
                }
            }
        });
    }

    fn render_viewport(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let palette = active_palette(ui.ctx());
        self.ensure_texture(ui.ctx());

        bevel_frame_sunken(ui, |ui| {
            let avail = ui.available_size().max(Vec2::new(120.0, 120.0));
            let (vp_rect, vp_resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
            let painter = ui.painter_at(vp_rect);
            painter.rect_filled(vp_rect, CornerRadius::ZERO, Color32::from_rgb(0x22, 0x26, 0x2C));

            let Some(ref tex) = self.texture else {
                let msg = if let Some(ref err) = self.last_error {
                    err.as_str()
                } else {
                    "Open an image (PNG, JPEG, BMP, GIF, WebP) or drop one here."
                };
                painter.text(
                    vp_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    msg,
                    egui::TextStyle::Body.resolve(ui.style()),
                    Color32::from_rgb(0xD0, 0xD4, 0xDC),
                );
                if vp_resp.double_clicked() {
                    self.prompt_open_file(ctx);
                }
                return;
            };

            let (img_w, img_h) = self.current_dimensions();
            if img_w == 0 || img_h == 0 {
                return;
            }
            let img_size = Vec2::new(img_w as f32, img_h as f32);

            let fit_scale = ((vp_rect.width() - 16.0).max(16.0) / img_size.x)
                .min((vp_rect.height() - 16.0).max(16.0) / img_size.y)
                .clamp(MIN_ZOOM, MAX_ZOOM);

            let zoom = match self.zoom_mode {
                ZoomMode::Fit => fit_scale,
                ZoomMode::Custom(z) => z.clamp(MIN_ZOOM, MAX_ZOOM),
            };
            self.effective_zoom = zoom;

            // Mouse-wheel zoom when hovering viewport
            if vp_resp.hovered() {
                let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll_y.abs() > 0.5 {
                    let factor = if scroll_y > 0.0 { 1.15 } else { 1.0 / 1.15 };
                    let new_zoom = (zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
                    if let Some(hover) = vp_resp.hover_pos() {
                        let rel = hover - (vp_rect.center() + self.pan_offset);
                        self.pan_offset -= rel * (new_zoom / zoom - 1.0);
                    }
                    self.zoom_mode = ZoomMode::Custom(new_zoom);
                }
            }

            let disp_size = img_size * zoom;

            if !self.crop_mode {
                // Clamp pan so image remains reachable
                let max_pan_x = ((disp_size.x - vp_rect.width()) * 0.5 + 48.0).max(0.0);
                let max_pan_y = ((disp_size.y - vp_rect.height()) * 0.5 + 48.0).max(0.0);
                if vp_resp.dragged() {
                    self.pan_offset += vp_resp.drag_delta();
                }
                if disp_size.x <= vp_rect.width() && disp_size.y <= vp_rect.height() {
                    self.pan_offset = Vec2::ZERO;
                } else {
                    self.pan_offset.x = self.pan_offset.x.clamp(-max_pan_x, max_pan_x);
                    self.pan_offset.y = self.pan_offset.y.clamp(-max_pan_y, max_pan_y);
                }

                if vp_resp.hovered()
                    && (disp_size.x > vp_rect.width() || disp_size.y > vp_rect.height())
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if vp_resp.double_clicked() {
                    self.zoom_mode = match self.zoom_mode {
                        ZoomMode::Fit => ZoomMode::Custom(1.0),
                        ZoomMode::Custom(_) => ZoomMode::Fit,
                    };
                    self.pan_offset = Vec2::ZERO;
                }
            }

            let img_center = vp_rect.center() + self.pan_offset;
            let img_rect = Rect::from_center_size(img_center, disp_size);

            // Subtle checkerboard behind image for transparent PNG/GIF/WebP
            draw_checkerboard(&painter, img_rect.intersect(vp_rect), 8.0);
            painter.image(
                tex.id(),
                img_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.rect_stroke(
                img_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, palette.bevel_dark),
                StrokeKind::Outside,
            );

            // Interactive Crop Mode overlay
            if self.crop_mode {
                if vp_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
                let pointer_to_px = |pos: Pos2| -> (i32, i32) {
                    let nx = ((pos.x - img_rect.left()) / img_rect.width().max(1.0))
                        .clamp(0.0, 1.0);
                    let ny = ((pos.y - img_rect.top()) / img_rect.height().max(1.0))
                        .clamp(0.0, 1.0);
                    (
                        (nx * img_w as f32).round() as i32,
                        (ny * img_h as f32).round() as i32,
                    )
                };

                if vp_resp.drag_started() {
                    if let Some(pos) = vp_resp.interact_pointer_pos() {
                        let px = pointer_to_px(pos);
                        self.crop_drag = Some(CropDragState {
                            anchor_px: px,
                            current_px: px,
                            dragging: true,
                        });
                    }
                } else if vp_resp.dragged() {
                    if let (Some(drag), Some(pos)) =
                        (self.crop_drag.as_mut(), vp_resp.interact_pointer_pos())
                    {
                        if drag.dragging {
                            drag.current_px = pointer_to_px(pos);
                        }
                    }
                } else if vp_resp.drag_stopped() {
                    if let Some(drag) = self.crop_drag.as_mut() {
                        drag.dragging = false;
                    }
                }

                if let Some(crop_px) = self
                    .crop_drag
                    .as_ref()
                    .and_then(|d| d.to_image_rect(img_w, img_h))
                {
                    let sx = img_rect.width() / img_w as f32;
                    let sy = img_rect.height() / img_h as f32;
                    let sel_rect = Rect::from_min_max(
                        Pos2::new(
                            img_rect.left() + crop_px.x as f32 * sx,
                            img_rect.top() + crop_px.y as f32 * sy,
                        ),
                        Pos2::new(
                            img_rect.left() + (crop_px.x + crop_px.width) as f32 * sx,
                            img_rect.top() + (crop_px.y + crop_px.height) as f32 * sy,
                        ),
                    );
                    let shade = Color32::from_rgba_unmultiplied(0, 0, 0, 130);
                    if sel_rect.top() > img_rect.top() {
                        painter.rect_filled(
                            Rect::from_min_max(
                                img_rect.min,
                                Pos2::new(img_rect.right(), sel_rect.top()),
                            ),
                            CornerRadius::ZERO,
                            shade,
                        );
                    }
                    if sel_rect.bottom() < img_rect.bottom() {
                        painter.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(img_rect.left(), sel_rect.bottom()),
                                img_rect.max,
                            ),
                            CornerRadius::ZERO,
                            shade,
                        );
                    }
                    if sel_rect.left() > img_rect.left() {
                        painter.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(img_rect.left(), sel_rect.top()),
                                Pos2::new(sel_rect.left(), sel_rect.bottom()),
                            ),
                            CornerRadius::ZERO,
                            shade,
                        );
                    }
                    if sel_rect.right() < img_rect.right() {
                        painter.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(sel_rect.right(), sel_rect.top()),
                                Pos2::new(img_rect.right(), sel_rect.bottom()),
                            ),
                            CornerRadius::ZERO,
                            shade,
                        );
                    }

                    painter.rect_stroke(
                        sel_rect,
                        CornerRadius::ZERO,
                        Stroke::new(2.0_f32, Color32::WHITE),
                        StrokeKind::Outside,
                    );
                    painter.rect_stroke(
                        sel_rect,
                        CornerRadius::ZERO,
                        Stroke::new(1.0_f32, palette.selection_bg),
                        StrokeKind::Inside,
                    );
                }
            }
        });
    }

    fn render_info_panel(&self, ui: &mut Ui) {
        let palette = active_palette(ui.ctx());
        let avail_h = ui.available_height().max(80.0);
        let inner_w = (ui.available_width() - 8.0).max(160.0);
        let inner_h = (avail_h - 8.0).max(72.0);

        bevel_frame_raised(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(inner_w);
                ui.set_max_width(inner_w);
                ui.set_min_height(inner_h);

                ui.label(RichText::new("Image Info").strong());
                classic_separator(ui);

                let Some(ref path) = self.current_path else {
                    ui.label(RichText::new("No image loaded.").color(palette.text_muted));
                    return;
                };

                let (w, h) = self.current_dimensions();
                let filename = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "-".to_string());
                let folder = path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "-".to_string());

                egui::ScrollArea::vertical().show(ui, |ui| {
                    info_kv(ui, "Filename", &filename);
                    info_kv(ui, "Dimensions", &format!("{w} x {h} px"));
                    if let Some(ref meta) = self.image_meta {
                        if meta.orig_width != w || meta.orig_height != h {
                            info_kv(
                                ui,
                                "Original",
                                &format!("{} x {} px", meta.orig_width, meta.orig_height),
                            );
                        }
                        info_kv(ui, "Format", &meta.format_label);
                        info_kv(ui, "File Size", &format_file_size(meta.file_size));
                    }
                    info_kv(ui, "Aspect Ratio", &format_aspect_ratio(w, h));
                    info_kv(ui, "Orientation", orientation_label(w, h));
                    if !self.siblings.is_empty() {
                        info_kv(
                            ui,
                            "Folder Index",
                            &format!("{} / {}", self.current_index + 1, self.siblings.len()),
                        );
                    }
                    info_kv(ui, "Folder", &folder);
                    if self.brightness != 0 || self.contrast != 0 {
                        info_kv(
                            ui,
                            "Adjustments",
                            &format!("B: {:+}, C: {:+}", self.brightness, self.contrast),
                        );
                    }
                });
            });
        });
    }

    fn render_status_bar(&self, ui: &mut Ui) {
        let index_str = if self.siblings.is_empty() || !self.has_image() {
            "Index -".to_string()
        } else {
            format!("{} / {}", self.current_index + 1, self.siblings.len())
        };
        let (w, h) = self.current_dimensions();
        let dim_str = if w > 0 && h > 0 {
            format!("{w} x {h}")
        } else {
            "- x -".to_string()
        };
        let zoom_pct = (self.effective_zoom * 100.0).round() as u32;
        let zoom_str = if !self.has_image() {
            "Zoom -".to_string()
        } else if matches!(self.zoom_mode, ZoomMode::Fit) {
            format!("Fit ({zoom_pct}%)")
        } else {
            format!("{zoom_pct}%")
        };
        let file_str = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "No image".to_string());

        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, &index_str, 72.0);
            classic_status_pane(ui, &dim_str, 92.0);
            classic_status_pane(ui, &zoom_str, 86.0);
            if self.slideshow_playing {
                classic_status_pane(
                    ui,
                    &format!("Slideshow {}s", self.slideshow_interval_secs),
                    96.0,
                );
            }
            if self.crop_mode {
                classic_status_pane(ui, "Crop Mode", 76.0);
            }
            let remaining = (ui.available_width() - 4.0).max(80.0);
            classic_status_pane(ui, &file_str, remaining);
        });
    }

    fn render_shortcuts_dialog(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_dialog_open {
            return;
        }
        let palette = active_palette(ctx);
        let screen = ctx.screen_rect();
        let size = Vec2::new(340.0_f32.min((screen.width() - 16.0).max(220.0)), 250.0);
        let pos = *self
            .shortcuts_dialog_pos
            .get_or_insert_with(|| screen.center() - size * 0.5);
        let mut close = false;

        egui::Area::new(Id::new("image_viewer_shortcuts_dlg"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let rect = Rect::from_min_size(pos, size);
                ui.set_min_size(size);
                ui.set_max_size(size);
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

                let title_rect = Rect::from_min_size(
                    rect.min + Vec2::new(3.0, 3.0),
                    Vec2::new(rect.width() - 6.0, 22.0),
                );
                ui.painter()
                    .rect_filled(title_rect, CornerRadius::ZERO, palette.title_active_start);
                ui.painter().text(
                    Pos2::new(title_rect.left() + 6.0, title_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Image Viewer Shortcuts",
                    egui::TextStyle::Body.resolve(ui.style()),
                    palette.title_active_text,
                );

                let body = Rect::from_min_max(
                    Pos2::new(rect.left() + 10.0, title_rect.bottom() + 8.0),
                    Pos2::new(rect.right() - 10.0, rect.bottom() - 10.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    for (key, desc) in [
                        ("Left / Right", "Previous / Next image in folder"),
                        ("Home / End", "First / Last image in folder"),
                        ("Space", "Play / Pause slideshow"),
                        ("Mouse Wheel", "Zoom in / out"),
                        ("0 / 1 / + / -", "Fit / 100% / Zoom In / Zoom Out"),
                        ("Double-Click", "Toggle Fit and 100%"),
                        ("Enter / Esc", "Apply / Cancel Crop Mode"),
                        ("Ctrl+O / Ctrl+S", "Open / Save As Copy"),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{key:<16}")).monospace().strong());
                            ui.label(desc);
                        });
                    }
                    ui.add_space(8.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if classic_button(ui, "OK").clicked() {
                            close = true;
                        }
                    });
                });

                draw_bevel_rect(ui.painter(), rect, true, &palette);
            });

        if close {
            self.shortcuts_dialog_open = false;
        }
    }
}

fn info_kv(ui: &mut Ui, key: &str, value: &str) {
    let palette = active_palette(ui.ctx());
    ui.label(RichText::new(key).small().color(palette.text_muted));
    ui.label(RichText::new(value).small());
    ui.add_space(4.0);
}

fn draw_checkerboard(painter: &egui::Painter, rect: Rect, tile: f32) {
    if !rect.is_positive() {
        return;
    }
    let light = Color32::from_rgb(0xCC, 0xCC, 0xCC);
    let dark = Color32::from_rgb(0x99, 0x99, 0x99);
    painter.rect_filled(rect, CornerRadius::ZERO, light);

    let cols = (rect.width() / tile).ceil() as i32;
    let rows = (rect.height() / tile).ceil() as i32;
    if cols * rows > 4096 {
        return;
    }
    for r in 0..rows {
        for c in 0..cols {
            if (r + c) % 2 == 1 {
                let x0 = rect.left() + c as f32 * tile;
                let y0 = rect.top() + r as f32 * tile;
                let cell = Rect::from_min_max(
                    Pos2::new(x0, y0),
                    Pos2::new((x0 + tile).min(rect.right()), (y0 + tile).min(rect.bottom())),
                );
                painter.rect_filled(cell, CornerRadius::ZERO, dark);
            }
        }
    }
}

impl OctoModule for ImageViewerModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "image-viewer",
            name: "OctoKing Image Viewer",
            description: "Fast retro image viewer with zoom, pan, rotate, slideshow, and image info.",
            category: ModuleCategory::Graphics,
            icon: IconId::ImageViewer,
            default_size: [900.0, 640.0],
            supported_extensions: &["webp"],
        }
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        let res = self.open_image_file(path, true, ctx);
        if let Err(ref err) = res {
            self.last_error = Some(err.clone());
            ctx.notify_error(err.clone());
        }
        res
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.tick_slideshow(ui.ctx(), ctx);
        self.handle_shortcuts(ui, ctx);

        self.render_menu_bar(ui, ctx);
        self.render_toolbar(ui, ctx);
        self.render_adjustments_or_crop_bar(ui);

        let status_h = 30.0;
        let middle_h = (ui.available_height() - status_h).max(140.0);
        let total_w = ui.available_width().max(240.0);
        let info_w = if self.info_panel_open { 216.0 } else { 0.0 };
        let gap = if self.info_panel_open { 4.0 } else { 0.0 };
        let vp_w = (total_w - info_w - gap).max(140.0);

        ui.allocate_ui_with_layout(
            Vec2::new(total_w, middle_h),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(vp_w, middle_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        self.render_viewport(ui, ctx);
                    },
                );
                if self.info_panel_open {
                    ui.add_space(gap);
                    ui.allocate_ui_with_layout(
                        Vec2::new(info_w, middle_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            self.render_info_panel(ui);
                        },
                    );
                }
            },
        );

        self.render_status_bar(ui);
        self.render_shortcuts_dialog(ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("octoking_img_test_{label}_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sibling_discovery_and_sorting() {
        let dir = make_temp_dir("siblings");
        let files = ["zeta.webp", "Alpha.PNG", "beta.jpg", "notes.txt", "gamma.bmp"];
        for name in files {
            fs::write(dir.join(name), b"stub").unwrap();
        }

        let target = dir.join("beta.jpg");
        let (siblings, idx) = discover_sibling_images(&target);

        let names: Vec<String> = siblings
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["Alpha.PNG", "beta.jpg", "gamma.bmp", "zeta.webp"]
        );
        assert_eq!(idx, 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotate_90_cw_and_ccw_roundtrip() {
        let mut img = RgbaImage::new(2, 3);
        img.put_pixel(0, 0, Rgba([255, 0, 0, 255])); // top-left
        img.put_pixel(1, 2, Rgba([0, 255, 0, 255])); // bottom-right

        let cw = rotate_90_cw(&img);
        assert_eq!((cw.width(), cw.height()), (3, 2));
        // (0,0) in 2x3 rotates 90° CW to (height-1-0, 0) = (2, 0)
        assert_eq!(*cw.get_pixel(2, 0), Rgba([255, 0, 0, 255]));
        // (1,2) rotates 90° CW to (0, 1)
        assert_eq!(*cw.get_pixel(0, 1), Rgba([0, 255, 0, 255]));

        let back = rotate_90_ccw(&cw);
        assert_eq!(back, img);
    }

    #[test]
    fn flip_horizontal_and_vertical() {
        let mut img = RgbaImage::new(2, 2);
        img.put_pixel(0, 0, Rgba([10, 20, 30, 255]));
        img.put_pixel(1, 0, Rgba([40, 50, 60, 255]));
        img.put_pixel(0, 1, Rgba([70, 80, 90, 255]));
        img.put_pixel(1, 1, Rgba([100, 110, 120, 255]));

        let fh = flip_horizontal(&img);
        assert_eq!(*fh.get_pixel(0, 0), Rgba([40, 50, 60, 255]));
        assert_eq!(*fh.get_pixel(1, 0), Rgba([10, 20, 30, 255]));

        let fv = flip_vertical(&img);
        assert_eq!(*fv.get_pixel(0, 0), Rgba([70, 80, 90, 255]));
        assert_eq!(*fv.get_pixel(0, 1), Rgba([10, 20, 30, 255]));
    }

    #[test]
    fn crop_clamping_and_apply() {
        // Out-of-bounds drag coordinates clamp cleanly to image bounds
        let rect = clamp_crop_rect(-15, 20, 50, -5, 40, 30).unwrap();
        assert_eq!(
            rect,
            ImageRect {
                x: 0,
                y: 0,
                width: 40,
                height: 20
            }
        );

        let mut img = RgbaImage::new(4, 4);
        img.put_pixel(1, 2, Rgba([11, 22, 33, 255]));
        let cropped = crop_image(
            &img,
            ImageRect {
                x: 1,
                y: 2,
                width: 2,
                height: 2,
            },
        )
        .unwrap();
        assert_eq!((cropped.width(), cropped.height()), (2, 2));
        assert_eq!(*cropped.get_pixel(0, 0), Rgba([11, 22, 33, 255]));
        assert!(clamp_crop_rect(0, 0, 5, 5, 0, 10).is_none());
    }

    #[test]
    fn brightness_and_contrast_math() {
        let mut img = RgbaImage::new(2, 1);
        img.put_pixel(0, 0, Rgba([100, 128, 200, 180]));
        img.put_pixel(1, 0, Rgba([50, 50, 50, 255]));

        let identity = apply_brightness_contrast(&img, 0, 0);
        assert_eq!(identity, img);

        let brighter = apply_brightness_contrast(&img, 20, 0);
        assert_eq!(brighter.get_pixel(0, 0)[0], 151); // 100 + 51 = 151
        assert_eq!(brighter.get_pixel(0, 0)[3], 180); // alpha preserved

        let darker = apply_brightness_contrast(&img, -50, 0);
        assert_eq!(darker.get_pixel(1, 0)[0], 0); // clamped at 0

        let flat = apply_brightness_contrast(&img, 0, -100);
        assert_eq!(*flat.get_pixel(0, 0), Rgba([128, 128, 128, 180]));
        assert_eq!(*flat.get_pixel(1, 0), Rgba([128, 128, 128, 255]));
    }

    #[test]
    fn save_copy_formats_roundtrip() {
        let dir = make_temp_dir("save_formats");
        let mut img = RgbaImage::new(4, 3);
        img.put_pixel(1, 1, Rgba([40, 120, 200, 255]));

        for ext in ["png", "jpg", "bmp", "webp"] {
            let out = dir.join(format!("out.{ext}"));
            save_image_copy(&img, &out).unwrap();
            let (loaded, meta) = load_image_rgba(&out).unwrap();
            assert_eq!((loaded.width(), loaded.height()), (4, 3));
            assert!(meta.file_size > 0);
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
