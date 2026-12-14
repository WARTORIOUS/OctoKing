use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Key, Order, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, Vec2,
};
use octoking_ui::{classic_button, classic_toggle_button, draw_bevel_rect, RetroPalette};

pub fn format_time_ms(secs: f32) -> String {
    let s = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    let total_ms = (s * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_sec = total_ms / 1000;
    let sec = total_sec % 60;
    let min = total_sec / 60;
    format!("{min:02}:{sec:02}.{ms:03}")
}

pub fn format_sample_rate_khz(sr: u32) -> String {
    let khz = sr as f32 / 1000.0;
    if (khz * 10.0).fract().abs() < 0.05 {
        format!("{khz:.1} kHz")
    } else {
        format!("{khz:.2} kHz")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Stopped,
    Playing,
    Paused,
    Recording,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_led_and_vu(
    ui: &mut Ui,
    current_secs: f32,
    total_secs: f32,
    sample_rate: u32,
    layer_count: usize,
    status: PlaybackStatus,
    live_peak: f32,
    palette: &RetroPalette,
) {
    let desired_h = 44.0;
    let avail_w = ui.available_width().max(260.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, desired_h), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();
    let led_bg = Color32::from_rgb(0x0A, 0x16, 0x0C);
    painter.rect_filled(rect, CornerRadius::ZERO, led_bg);
    draw_bevel_rect(painter, rect, false, palette);

    let inner = rect.shrink(5.0);

    // Status badge on far left
    let (badge_text, badge_color) = match status {
        PlaybackStatus::Recording => ("REC", Color32::from_rgb(0xFF, 0x3B, 0x30)),
        PlaybackStatus::Playing => ("PLAY", Color32::from_rgb(0x39, 0xFF, 0x6A)),
        PlaybackStatus::Paused => ("PAUSE", Color32::from_rgb(0xFF, 0xCC, 0x33)),
        PlaybackStatus::Stopped => ("IDLE", Color32::from_rgb(0x28, 0x7A, 0x3E)),
    };
    let badge_rect = Rect::from_min_size(inner.min, Vec2::new(48.0, inner.height()));
    painter.rect_filled(
        badge_rect,
        CornerRadius::ZERO,
        Color32::from_rgb(0x05, 0x0B, 0x06),
    );
    painter.rect_stroke(
        badge_rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, badge_color.gamma_multiply(0.55)),
        StrokeKind::Inside,
    );
    painter.text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        badge_text,
        FontId::monospace(12.0),
        badge_color,
    );

    // LED Readout text
    let readout = format!(
        "{} / {} | {} | {} {}",
        format_time_ms(current_secs),
        format_time_ms(total_secs),
        format_sample_rate_khz(sample_rate),
        layer_count,
        if layer_count == 1 { "layer" } else { "layers" }
    );
    let text_x = badge_rect.right() + 10.0;
    painter.text(
        Pos2::new(text_x, inner.center().y),
        Align2::LEFT_CENTER,
        readout,
        FontId::monospace(14.0),
        Color32::from_rgb(0x42, 0xFF, 0x78),
    );

    // Segmented VU meter on the right (if enough room)
    let vu_width = (inner.width() * 0.30).clamp(110.0, 220.0);
    if inner.width() > 380.0 {
        let vu_rect = Rect::from_min_max(
            Pos2::new(inner.right() - vu_width, inner.top() + 3.0),
            Pos2::new(inner.right(), inner.bottom() - 3.0),
        );
        painter.rect_filled(
            vu_rect,
            CornerRadius::ZERO,
            Color32::from_rgb(0x04, 0x0A, 0x05),
        );
        painter.rect_stroke(
            vu_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, Color32::from_rgb(0x20, 0x45, 0x26)),
            StrokeKind::Inside,
        );

        let vu_inner = vu_rect.shrink(3.0);
        let segments = 20_usize;
        let gap = 2.0_f32;
        let seg_w = ((vu_inner.width() - gap * (segments as f32 - 1.0)) / segments as f32).max(2.0);
        let clamped_peak = if live_peak.is_finite() {
            live_peak.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // Slight perceptual curve so low signals still light initial LEDs cleanly
        let meter_level = clamped_peak.powf(0.65);
        let lit = (meter_level * segments as f32).round() as usize;

        for i in 0..segments {
            let x0 = vu_inner.left() + i as f32 * (seg_w + gap);
            let seg = Rect::from_min_max(
                Pos2::new(x0, vu_inner.top()),
                Pos2::new((x0 + seg_w).min(vu_inner.right()), vu_inner.bottom()),
            );
            let on = i < lit;
            let base_col = if i >= 17 {
                Color32::from_rgb(0xFF, 0x38, 0x30)
            } else if i >= 13 {
                Color32::from_rgb(0xFF, 0xCC, 0x22)
            } else {
                Color32::from_rgb(0x36, 0xF2, 0x68)
            };
            let col = if on {
                base_col
            } else {
                base_col.gamma_multiply(0.18)
            };
            painter.rect_filled(seg, CornerRadius::ZERO, col);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TimelineView {
    pub timeline_secs: f32,
    pub zoom: f32,
    pub scroll_frac: f32,
}

impl TimelineView {
    pub fn visible_span_secs(self) -> f32 {
        (self.timeline_secs.max(0.01)) / self.zoom.clamp(1.0, 16.0)
    }

    pub fn visible_start_secs(self) -> f32 {
        let total = self.timeline_secs.max(0.01);
        let span = self.visible_span_secs();
        let max_start = (total - span).max(0.0);
        max_start * self.scroll_frac.clamp(0.0, 1.0)
    }

    pub fn visible_end_secs(self) -> f32 {
        (self.visible_start_secs() + self.visible_span_secs()).min(self.timeline_secs.max(0.01))
    }

    pub fn secs_to_x(self, secs: f32, rect: Rect) -> f32 {
        let span = self.visible_span_secs().max(1e-5);
        let start = self.visible_start_secs();
        let t = (secs - start) / span;
        rect.left() + t * rect.width()
    }

    pub fn x_to_secs(self, x: f32, rect: Rect) -> f32 {
        let w = rect.width().max(1.0);
        let t = ((x - rect.left()) / w).clamp(0.0, 1.0);
        let secs = self.visible_start_secs() + t * self.visible_span_secs();
        secs.clamp(0.0, self.timeline_secs.max(0.0))
    }
}

pub enum WaveformAction {
    Seek(f32),
    Select(f32, f32),
}

pub fn draw_time_ruler(
    ui: &mut Ui,
    view: TimelineView,
    cursor_secs: f32,
    selection: Option<(f32, f32)>,
    palette: &RetroPalette,
) -> Option<f32> {
    let width = ui.available_width().max(100.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::ZERO, palette.panel_bg_alt);
        draw_bevel_rect(painter, rect, false, palette);

        if let Some((s0, s1)) = selection {
            let x0 = view.secs_to_x(s0, rect).clamp(rect.left(), rect.right());
            let x1 = view.secs_to_x(s1, rect).clamp(rect.left(), rect.right());
            if x1 > x0 {
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(x0, rect.top() + 1.0), Pos2::new(x1, rect.bottom() - 1.0)),
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0x28, 0x82, 0xDC, 80),
                );
            }
        }

        let vis_start = view.visible_start_secs();
        let vis_span = view.visible_span_secs();
        let step = nice_time_step(vis_span);
        let first_tick = (vis_start / step).floor() * step;
        let mut t = first_tick;
        while t <= vis_start + vis_span + step * 0.5 {
            if t >= vis_start - 1e-4 {
                let x = view.secs_to_x(t, rect);
                if x >= rect.left() && x <= rect.right() {
                    painter.line_segment(
                        [Pos2::new(x, rect.bottom() - 6.0), Pos2::new(x, rect.bottom() - 1.0)],
                        Stroke::new(1.0_f32, palette.text_muted),
                    );
                    let label = if step < 1.0 {
                        format!("{t:.2}s")
                    } else {
                        format!("{t:.1}s")
                    };
                    painter.text(
                        Pos2::new(x + 2.0, rect.top() + 2.0),
                        Align2::LEFT_TOP,
                        label,
                        FontId::monospace(10.0),
                        palette.text_primary,
                    );
                }
            }
            t += step;
        }

        let cx = view.secs_to_x(cursor_secs, rect);
        if cx >= rect.left() && cx <= rect.right() {
            painter.line_segment(
                [Pos2::new(cx, rect.top() + 1.0), Pos2::new(cx, rect.bottom() - 1.0)],
                Stroke::new(2.0_f32, Color32::from_rgb(0xEE, 0x33, 0x33)),
            );
        }
    }

    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            return Some(view.x_to_secs(pos.x, rect));
        }
    }
    None
}

fn nice_time_step(span_secs: f32) -> f32 {
    let raw = (span_secs / 6.0).max(0.02);
    let candidates = [
        0.02, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0,
    ];
    for &c in &candidates {
        if c >= raw {
            return c;
        }
    }
    300.0
}

#[allow(clippy::too_many_arguments)]
pub fn draw_layer_waveform(
    ui: &mut Ui,
    peaks: &[(f32, f32)],
    layer_offset_secs: f32,
    layer_duration_secs: f32,
    view: TimelineView,
    cursor_secs: f32,
    selection: Option<(f32, f32)>,
    is_active: bool,
    is_muted: bool,
    drag_anchor: &mut Option<(Pos2, f32)>,
    palette: &RetroPalette,
) -> Option<WaveformAction> {
    let avail_w = ui.available_width().max(120.0);
    let desired = Vec2::new(avail_w, 86.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if is_active {
            Color32::from_rgb(0x08, 0x19, 0x10)
        } else {
            Color32::from_rgb(0x0E, 0x17, 0x14)
        };
        painter.rect_filled(rect, CornerRadius::ZERO, bg);
        draw_bevel_rect(painter, rect, false, palette);

        let inner = rect.shrink(2.0);
        let mid_y = inner.center().y;
        let half_h = (inner.height() * 0.46).max(4.0);

        // Center zero line
        painter.line_segment(
            [Pos2::new(inner.left(), mid_y), Pos2::new(inner.right(), mid_y)],
            Stroke::new(1.0_f32, Color32::from_rgb(0x1C, 0x45, 0x2E)),
        );

        // Selection shading
        if let Some((s0, s1)) = selection {
            let x0 = view.secs_to_x(s0, inner).clamp(inner.left(), inner.right());
            let x1 = view.secs_to_x(s1, inner).clamp(inner.left(), inner.right());
            if x1 > x0 {
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(x0, inner.top()), Pos2::new(x1, inner.bottom())),
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0x2A, 0x8A, 0xE6, 70),
                );
                painter.line_segment(
                    [Pos2::new(x0, inner.top()), Pos2::new(x0, inner.bottom())],
                    Stroke::new(1.0_f32, Color32::from_rgb(0x68, 0xBA, 0xFF)),
                );
                painter.line_segment(
                    [Pos2::new(x1, inner.top()), Pos2::new(x1, inner.bottom())],
                    Stroke::new(1.0_f32, Color32::from_rgb(0x68, 0xBA, 0xFF)),
                );
            }
        }

        // Waveform min/max amplitude bars
        if !peaks.is_empty() && layer_duration_secs > 0.0 {
            let layer_start = layer_offset_secs.max(0.0);
            let layer_end = layer_start + layer_duration_secs;
            let x_start = view.secs_to_x(layer_start, inner);
            let x_end = view.secs_to_x(layer_end, inner);
            let vis_x0 = x_start.max(inner.left()).floor() as i32;
            let vis_x1 = x_end.min(inner.right()).ceil() as i32;

            // Clip border for offset layer region
            if x_start >= inner.left() && x_start <= inner.right() {
                painter.line_segment(
                    [Pos2::new(x_start, inner.top()), Pos2::new(x_start, inner.bottom())],
                    Stroke::new(1.0_f32, Color32::from_rgb(0x2C, 0x6E, 0x49)),
                );
            }

            let wave_color = if is_muted {
                Color32::from_rgb(0x55, 0x66, 0x60)
            } else if is_active {
                Color32::from_rgb(0x36, 0xF0, 0x6E)
            } else {
                Color32::from_rgb(0x28, 0xB8, 0x56)
            };

            let peak_count = peaks.len();
            let span_px = (x_end - x_start).max(1.0);
            for px in vis_x0..=vis_x1 {
                let xf = px as f32 + 0.5;
                if xf < inner.left() || xf > inner.right() {
                    continue;
                }
                let u0 = ((px as f32 - x_start) / span_px).clamp(0.0, 1.0);
                let u1 = ((px as f32 + 1.0 - x_start) / span_px).clamp(0.0, 1.0);
                let b0 = ((u0 * peak_count as f32).floor() as usize).min(peak_count - 1);
                let b1 = ((u1 * peak_count as f32).ceil() as usize)
                    .max(b0 + 1)
                    .min(peak_count);

                let mut min_v = 0.0_f32;
                let mut max_v = 0.0_f32;
                for &(pmin, pmax) in &peaks[b0..b1] {
                    min_v = min_v.min(pmin);
                    max_v = max_v.max(pmax);
                }
                let y_top = (mid_y - max_v.clamp(-1.0, 1.0) * half_h)
                    .clamp(inner.top(), inner.bottom());
                let y_bot = (mid_y - min_v.clamp(-1.0, 1.0) * half_h)
                    .clamp(inner.top(), inner.bottom());
                let y_bot = if (y_bot - y_top).abs() < 1.0 {
                    (y_top + 1.0).min(inner.bottom())
                } else {
                    y_bot
                };
                painter.line_segment(
                    [Pos2::new(xf, y_top), Pos2::new(xf, y_bot)],
                    Stroke::new(1.0_f32, wave_color),
                );
            }
        } else {
            painter.text(
                inner.center(),
                Align2::CENTER_CENTER,
                "(Empty layer — Record or Import Audio)",
                FontId::proportional(12.0),
                Color32::from_rgb(0x52, 0x86, 0x64),
            );
        }

        // Playhead cursor line
        let cx = view.secs_to_x(cursor_secs, inner);
        if cx >= inner.left() && cx <= inner.right() {
            painter.line_segment(
                [Pos2::new(cx, inner.top()), Pos2::new(cx, inner.bottom())],
                Stroke::new(1.5_f32, Color32::from_rgb(0xFF, 0x44, 0x44)),
            );
        }

        if is_active {
            painter.rect_stroke(
                rect.shrink(1.0),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, palette.selection_bg),
                StrokeKind::Inside,
            );
        }
    }

    let mut action = None;
    let inner = rect.shrink(2.0);
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = view.x_to_secs(pos.x, inner);
            *drag_anchor = Some((pos, t));
        }
    }
    if resp.dragged() {
        if let (Some((anchor_pos, anchor_t)), Some(pos)) = (*drag_anchor, resp.interact_pointer_pos()) {
            if (pos.x - anchor_pos.x).abs() >= 3.0 {
                let t = view.x_to_secs(pos.x, inner);
                action = Some(WaveformAction::Select(anchor_t, t));
            }
        }
    }
    if resp.drag_stopped() {
        if let Some((anchor_pos, anchor_t)) = drag_anchor.take() {
            let end_pos = resp.interact_pointer_pos().unwrap_or(anchor_pos);
            if (end_pos.x - anchor_pos.x).abs() < 3.0 {
                action = Some(WaveformAction::Seek(anchor_t));
            }
        }
    } else if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            action = Some(WaveformAction::Seek(view.x_to_secs(pos.x, inner)));
        }
    }

    action
}

#[derive(Debug, Clone)]
pub struct CustomSpeedModal {
    pub open: bool,
    pub just_opened: bool,
    pub factor: f32,
}

impl Default for CustomSpeedModal {
    fn default() -> Self {
        Self {
            open: false,
            just_opened: false,
            factor: 1.25,
        }
    }
}

pub enum ModalOutcome<T> {
    None,
    Apply(T),
    Cancel,
}

pub fn render_custom_speed_modal(
    ctx: &egui::Context,
    modal: &mut CustomSpeedModal,
    base_id: Id,
) -> ModalOutcome<f32> {
    if !modal.open {
        return ModalOutcome::None;
    }

    let just_opened = modal.just_opened;
    modal.just_opened = false;

    let (enter_pressed, esc_pressed) = if just_opened {
        (false, false)
    } else {
        ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)))
    };

    let mut open = modal.open;
    let mut apply = enter_pressed;
    let mut cancel = esc_pressed;

    egui::Window::new("Custom Speed")
        .id(base_id.with("custom_speed_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_min_width(300.0);
            ui.label("Adjust playback speed and pitch (0.25x .. 4.00x):");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::Slider::new(&mut modal.factor, 0.25..=4.0)
                        .fixed_decimals(2)
                        .suffix("x"),
                );
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for preset in [0.5_f32, 0.75, 1.25, 1.5, 2.0] {
                    if classic_toggle_button(
                        ui,
                        &format!("{preset}x"),
                        (modal.factor - preset).abs() < 0.01,
                    )
                    .clicked()
                    {
                        modal.factor = preset;
                    }
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if classic_button(ui, "Apply").clicked() {
                    apply = true;
                }
                if classic_button(ui, "Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if !open || cancel {
        modal.open = false;
        return ModalOutcome::Cancel;
    }
    if apply {
        modal.open = false;
        return ModalOutcome::Apply(modal.factor.clamp(0.25, 4.0));
    }
    ModalOutcome::None
}

#[derive(Debug, Clone)]
pub struct EchoSettingsModal {
    pub open: bool,
    pub just_opened: bool,
    pub delay_ms: f32,
    pub decay: f32,
    pub mix: f32,
}

impl Default for EchoSettingsModal {
    fn default() -> Self {
        Self {
            open: false,
            just_opened: false,
            delay_ms: 250.0,
            decay: 0.45,
            mix: 0.50,
        }
    }
}

pub fn render_echo_settings_modal(
    ctx: &egui::Context,
    modal: &mut EchoSettingsModal,
    base_id: Id,
) -> ModalOutcome<(f32, f32, f32)> {
    if !modal.open {
        return ModalOutcome::None;
    }

    let just_opened = modal.just_opened;
    modal.just_opened = false;

    let (enter_pressed, esc_pressed) = if just_opened {
        (false, false)
    } else {
        ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)))
    };

    let mut open = modal.open;
    let mut apply = enter_pressed;
    let mut cancel = esc_pressed;

    egui::Window::new("Echo Settings")
        .id(base_id.with("echo_settings_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_min_width(320.0);
            ui.label("Classic '98 Feedback Echo:");
            ui.add_space(6.0);
            egui::Grid::new("echo_grid")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Delay (ms):");
                    ui.add(
                        egui::Slider::new(&mut modal.delay_ms, 20.0..=1500.0)
                            .fixed_decimals(0)
                            .suffix(" ms"),
                    );
                    ui.end_row();

                    ui.label("Decay:");
                    ui.add(egui::Slider::new(&mut modal.decay, 0.05..=0.95).fixed_decimals(2));
                    ui.end_row();

                    ui.label("Wet Mix:");
                    ui.add(egui::Slider::new(&mut modal.mix, 0.05..=1.0).fixed_decimals(2));
                    ui.end_row();
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if classic_button(ui, "Apply").clicked() {
                    apply = true;
                }
                if classic_button(ui, "Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if !open || cancel {
        modal.open = false;
        return ModalOutcome::Cancel;
    }
    if apply {
        modal.open = false;
        return ModalOutcome::Apply((modal.delay_ms, modal.decay, modal.mix));
    }
    ModalOutcome::None
}
