use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{
    Color32, CornerRadius, Id, Mesh, Order, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2,
};
use octoking_core::{platform, IconId, NotifyLevel, ServiceContext};

use crate::credits::{render_credits, CreditsAction};
use crate::icons::IconCache;
use crate::theme::{active_palette, apply_theme, RetroPalette, ThemePreset};
use crate::widgets::{classic_button, draw_bevel_rect};

pub struct ShortcutCallbacks {
    pub install: Box<dyn Fn(bool) -> Result<usize, String> + Send>,
    pub uninstall: Box<dyn Fn() -> Result<usize, String> + Send>,
}

pub struct NotificationToast {
    pub level: NotifyLevel,
    pub message: String,
    pub created_at: Instant,
}

impl NotificationToast {
    pub fn push(list: &mut Vec<Self>, level: NotifyLevel, message: impl Into<String>) {
        list.push(Self {
            level,
            message: message.into(),
            created_at: Instant::now(),
        });
        if list.len() > 5 {
            list.remove(0);
        }
    }

    pub fn retain_recent(list: &mut Vec<Self>, ctx: &egui::Context) {
        let now = Instant::now();
        list.retain(|n| now.duration_since(n.created_at) < Duration::from_secs(5));
        if !list.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

pub fn notify_accent_color(level: NotifyLevel, palette: &RetroPalette) -> Color32 {
    match level {
        NotifyLevel::Info => palette.title_active_start,
        NotifyLevel::Warn => Color32::from_rgb(0xC0, 0x70, 0x00),
        NotifyLevel::Error => Color32::from_rgb(0xB0, 0x18, 0x18),
    }
}

pub fn spawn_octoking_module(module_id: &str, file: Option<&Path>) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Could not locate octoking executable: {e}"))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--module").arg(module_id);
    if let Some(path) = file {
        cmd.arg("--open").arg(path);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch module '{module_id}': {e}"))
}

pub fn spawn_octoking_desktop() -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Could not locate octoking executable: {e}"))?;
    std::process::Command::new(exe)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch OctoKing Desktop: {e}"))
}

pub struct PpmDumpState {
    path: Option<PathBuf>,
    frame_count: u8,
    requested: bool,
}

impl PpmDumpState {
    pub fn from_env() -> Self {
        Self {
            path: std::env::var_os("OCTOKING_DUMP_PPM").map(PathBuf::from),
            frame_count: 0,
            requested: false,
        }
    }

    /// Returns `true` when screenshot capture finished and the window was asked to close.
    pub fn update(&mut self, ctx: &egui::Context) -> bool {
        let Some(ref ppm_path) = self.path else {
            return false;
        };
        let captured = ctx.input(|i| {
            i.raw.events.iter().find_map(|ev| match ev {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = captured {
            let mut out = format!("P6\n{} {}\n255\n", img.width(), img.height()).into_bytes();
            out.reserve(img.pixels.len() * 3);
            for px in &img.pixels {
                out.push(px.r());
                out.push(px.g());
                out.push(px.b());
            }
            let _ = std::fs::write(ppm_path, out);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return true;
        }
        self.frame_count = self.frame_count.saturating_add(1);
        if self.frame_count >= 5 && !self.requested {
            self.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::UserData::default(),
            ));
        }
        ctx.request_repaint();
        false
    }
}

pub enum ConfirmCloseOutcome {
    Pending,
    DiscardAndClose,
    Cancel,
}

pub fn render_confirm_close_modal(
    ctx: &egui::Context,
    bounds: Rect,
    title: &str,
) -> ConfirmCloseOutcome {
    let palette = active_palette(ctx);
    let dlg_size = Vec2::new(320.0_f32.min((bounds.width() - 16.0).max(200.0)), 128.0);
    let pos = bounds.center() - dlg_size * 0.5;
    let mut discard = false;
    let mut cancel = false;

    egui::Area::new(Id::new("octoking_confirm_close"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let rect = Rect::from_min_size(pos, dlg_size);
            ui.set_min_size(dlg_size);
            ui.set_max_size(dlg_size);
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

            let title_rect = Rect::from_min_size(
                rect.min + Vec2::new(3.0, 3.0),
                Vec2::new(rect.width() - 6.0, 22.0),
            );
            paint_horizontal_gradient(
                ui.painter(),
                title_rect,
                palette.title_active_start,
                palette.title_active_end,
            );
            let g = ui.painter().layout_no_wrap(
                "Unsaved Changes".to_string(),
                egui::TextStyle::Body.resolve(ui.style()),
                palette.title_active_text,
            );
            ui.painter().galley(
                Pos2::new(title_rect.left() + 6.0, title_rect.center().y - g.size().y * 0.5),
                g,
                palette.title_active_text,
            );

            let body_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 12.0, title_rect.bottom() + 12.0),
                Pos2::new(rect.right() - 12.0, rect.bottom() - 12.0),
            );
            ui.scope_builder(UiBuilder::new().max_rect(body_rect), |ui| {
                ui.label(format!("'{title}' has unsaved changes. Close anyway?"));
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if classic_button(ui, "Close Without Saving").clicked() {
                        discard = true;
                    }
                    if classic_button(ui, "Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

            draw_bevel_rect(ui.painter(), rect, true, &palette);
        });

    if discard {
        ConfirmCloseOutcome::DiscardAndClose
    } else if cancel {
        ConfirmCloseOutcome::Cancel
    } else {
        ConfirmCloseOutcome::Pending
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ResizeEdge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Default)]
pub struct CreditsWindowState {
    pub open: bool,
    pub rect: Option<Rect>,
    pub restore_rect: Option<Rect>,
    pub maximized: bool,
}

impl CreditsWindowState {
    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn handle_resize_interaction(
    ui: &mut Ui,
    ctx: &egui::Context,
    id_salt: impl std::hash::Hash,
    edge: ResizeEdge,
    h_rect: Rect,
    cursor: egui::CursorIcon,
    rect: &mut Rect,
    bounds: Rect,
    min_size: Vec2,
) -> bool {
    let resp = ui.interact(h_rect, Id::new((id_salt, edge as u8)), Sense::drag());
    if resp.hovered() || resp.dragged() {
        ctx.set_cursor_icon(cursor);
    }
    let started = resp.drag_started();
    if resp.dragged() {
        let d = resp.drag_delta();

        if matches!(
            edge,
            ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft
        ) {
            rect.min.x = (rect.min.x + d.x).clamp(bounds.left(), rect.max.x - min_size.x);
        }
        if matches!(
            edge,
            ResizeEdge::Right | ResizeEdge::TopRight | ResizeEdge::BottomRight
        ) {
            let max_r = bounds.right().max(rect.min.x + min_size.x);
            rect.max.x = (rect.max.x + d.x).clamp(rect.min.x + min_size.x, max_r);
        }
        if matches!(
            edge,
            ResizeEdge::Top | ResizeEdge::TopLeft | ResizeEdge::TopRight
        ) {
            rect.min.y = (rect.min.y + d.y).clamp(bounds.top(), rect.max.y - min_size.y);
        }
        if matches!(
            edge,
            ResizeEdge::Bottom | ResizeEdge::BottomLeft | ResizeEdge::BottomRight
        ) {
            let max_b = bounds.bottom().max(rect.min.y + min_size.y);
            rect.max.y = (rect.max.y + d.y).clamp(rect.min.y + min_size.y, max_b);
        }
    }
    started
}

#[allow(clippy::too_many_arguments)]
pub fn interact_top_resize_handles(
    ui: &mut Ui,
    ctx: &egui::Context,
    id_salt: impl std::hash::Hash + Copy,
    local_rect: Rect,
    edge_hit: f32,
    corner_hit: f32,
    rect: &mut Rect,
    bounds: Rect,
    min_size: Vec2,
) -> bool {
    let top_handles = [
        (
            ResizeEdge::TopLeft,
            Rect::from_min_size(local_rect.min, Vec2::splat(corner_hit)),
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            ResizeEdge::TopRight,
            Rect::from_min_size(
                Pos2::new(local_rect.right() - corner_hit, local_rect.top()),
                Vec2::splat(corner_hit),
            ),
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            ResizeEdge::Top,
            Rect::from_min_max(
                Pos2::new(local_rect.left() + corner_hit, local_rect.top()),
                Pos2::new(local_rect.right() - corner_hit, local_rect.top() + edge_hit),
            ),
            egui::CursorIcon::ResizeVertical,
        ),
    ];
    let mut interacted = false;
    for (edge, h_rect, cursor) in top_handles {
        if handle_resize_interaction(
            ui, ctx, id_salt, edge, h_rect, cursor, rect, bounds, min_size,
        ) {
            interacted = true;
        }
    }
    interacted
}

#[allow(clippy::too_many_arguments)]
pub fn interact_remaining_resize_handles(
    ui: &mut Ui,
    ctx: &egui::Context,
    id_salt: impl std::hash::Hash + Copy,
    local_rect: Rect,
    edge_hit: f32,
    corner_hit: f32,
    rect: &mut Rect,
    bounds: Rect,
    min_size: Vec2,
) -> bool {
    let handles = [
        (
            ResizeEdge::Right,
            Rect::from_min_max(
                Pos2::new(local_rect.right() - edge_hit, local_rect.top() + corner_hit),
                Pos2::new(local_rect.right(), local_rect.bottom() - corner_hit),
            ),
            egui::CursorIcon::ResizeHorizontal,
        ),
        (
            ResizeEdge::Bottom,
            Rect::from_min_max(
                Pos2::new(local_rect.left() + corner_hit, local_rect.bottom() - edge_hit),
                Pos2::new(local_rect.right() - corner_hit, local_rect.bottom()),
            ),
            egui::CursorIcon::ResizeVertical,
        ),
        (
            ResizeEdge::Left,
            Rect::from_min_max(
                Pos2::new(local_rect.left(), local_rect.top() + corner_hit),
                Pos2::new(local_rect.left() + edge_hit, local_rect.bottom() - corner_hit),
            ),
            egui::CursorIcon::ResizeHorizontal,
        ),
        (
            ResizeEdge::BottomLeft,
            Rect::from_min_size(
                Pos2::new(local_rect.left(), local_rect.bottom() - corner_hit),
                Vec2::splat(corner_hit),
            ),
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            ResizeEdge::BottomRight,
            Rect::from_min_size(
                Pos2::new(local_rect.right() - corner_hit, local_rect.bottom() - corner_hit),
                Vec2::splat(corner_hit),
            ),
            egui::CursorIcon::ResizeNwSe,
        ),
    ];
    let mut interacted = false;
    for (edge, h_rect, cursor) in handles {
        if handle_resize_interaction(
            ui, ctx, id_salt, edge, h_rect, cursor, rect, bounds, min_size,
        ) {
            interacted = true;
        }
    }
    interacted
}

pub fn draw_bottom_right_grip(painter: &egui::Painter, rect: Rect, palette: &RetroPalette) {
    let grip_r = rect.right() - 3.0;
    let grip_b = rect.bottom() - 3.0;
    for offset in [10.0_f32, 6.5, 3.0] {
        painter.line_segment(
            [Pos2::new(grip_r - offset, grip_b), Pos2::new(grip_r, grip_b - offset)],
            Stroke::new(1.0_f32, palette.bevel_light),
        );
        painter.line_segment(
            [
                Pos2::new(grip_r - offset + 1.0, grip_b),
                Pos2::new(grip_r, grip_b - offset + 1.0),
            ],
            Stroke::new(1.0_f32, palette.bevel_shadow),
        );
    }
}

pub fn draw_maximize_glyph(painter: &egui::Painter, rect: Rect, maximized: bool, color: Color32) {
    if maximized {
        // Classic restore overlapping rectangles
        let back = Rect::from_min_size(rect.min + Vec2::new(5.0, 2.5), Vec2::new(7.0, 6.0));
        let front = Rect::from_min_size(rect.min + Vec2::new(3.0, 5.0), Vec2::new(7.0, 6.0));
        painter.rect_stroke(back, CornerRadius::ZERO, Stroke::new(1.0_f32, color), egui::StrokeKind::Inside);
        painter.line_segment([back.min, Pos2::new(back.right(), back.top())], Stroke::new(1.8_f32, color));
        painter.rect_stroke(front, CornerRadius::ZERO, Stroke::new(1.0_f32, color), egui::StrokeKind::Inside);
        painter.line_segment([front.min, Pos2::new(front.right(), front.top())], Stroke::new(1.8_f32, color));
    } else {
        let box_r = rect.shrink(3.5);
        painter.rect_stroke(
            box_r,
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, color),
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [box_r.min, Pos2::new(box_r.right(), box_r.top())],
            Stroke::new(2.0_f32, color),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_credits_modal(
    ctx: &egui::Context,
    bounds: Rect,
    credits: &mut CreditsWindowState,
    icons: &mut IconCache,
    theme: &mut ThemePreset,
    desktop_shortcuts_checked: &mut bool,
    service_ctx: &mut ServiceContext,
    shortcuts: Option<&ShortcutCallbacks>,
    notifications: &mut Vec<NotificationToast>,
) {
    if !credits.open {
        return;
    }
    let palette = active_palette(ctx);
    let min_size = Vec2::new(260.0, 220.0);

    let default_w = 440.0_f32.min((bounds.width() - 16.0).max(min_size.x));
    let default_h = 440.0_f32.min((bounds.height() - 16.0).max(min_size.y));
    let stored_rect = credits.rect.get_or_insert_with(|| {
        let pos = bounds.center() - Vec2::new(default_w, default_h) * 0.5;
        Rect::from_min_size(pos, Vec2::new(default_w, default_h))
    });

    if credits.maximized {
        // Keep stored_rect clamped for eventual restore, render at bounds
        let _ = stored_rect;
    } else {
        let max_w = bounds.width().max(min_size.x);
        let max_h = bounds.height().max(min_size.y);
        let w = stored_rect.width().clamp(min_size.x.min(max_w), max_w);
        let h = stored_rect.height().clamp(min_size.y.min(max_h), max_h);
        let x = stored_rect
            .left()
            .clamp(bounds.left(), (bounds.right() - w).max(bounds.left()));
        let y = stored_rect
            .top()
            .clamp(bounds.top(), (bounds.bottom() - h).max(bounds.top()));
        *stored_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
    }

    let win_rect = if credits.maximized {
        bounds
    } else {
        *stored_rect
    };

    let mut close_clicked = false;
    let mut toggle_max = false;
    let mut credits_action = CreditsAction::None;

    egui::Area::new(Id::new("octoking_credits_window"))
        .order(Order::Foreground)
        .fixed_pos(win_rect.min)
        .interactable(true)
        .show(ctx, |ui| {
            let rect = Rect::from_min_size(win_rect.min, win_rect.size());
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

            let border = 3.0;
            let edge_hit = 7.0;
            let corner_hit = 12.0;

            if !credits.maximized {
                interact_top_resize_handles(
                    ui,
                    ctx,
                    "credits_resize",
                    rect,
                    edge_hit,
                    corner_hit,
                    stored_rect,
                    bounds,
                    min_size,
                );
            }

            let title_rect = Rect::from_min_size(
                rect.min + Vec2::new(border, border),
                Vec2::new(rect.width() - border * 2.0, 22.0),
            );
            paint_horizontal_gradient(
                ui.painter(),
                title_rect,
                palette.title_active_start,
                palette.title_active_end,
            );

            let icon_rect = Rect::from_min_size(
                Pos2::new(title_rect.left() + 4.0, title_rect.center().y - 8.0),
                Vec2::splat(16.0),
            );
            let tex = icons.get(ctx, IconId::Credits, 16);
            ui.painter().image(
                tex.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );

            let btn_w = 16.0;
            let btn_h = 14.0;
            let btn_y = title_rect.center().y - btn_h * 0.5;
            let close_rect = Rect::from_min_size(
                Pos2::new(title_rect.right() - 3.0 - btn_w, btn_y),
                Vec2::new(btn_w, btn_h),
            );
            let max_rect = Rect::from_min_size(
                Pos2::new(close_rect.left() - 2.0 - btn_w, btn_y),
                Vec2::new(btn_w, btn_h),
            );

            let title_clip = Rect::from_min_max(
                Pos2::new(icon_rect.right() + 5.0, title_rect.top()),
                Pos2::new(
                    (max_rect.left() - 6.0).max(icon_rect.right() + 6.0),
                    title_rect.bottom(),
                ),
            );
            let galley = ui.painter().layout_no_wrap(
                "About OctoKing".to_string(),
                egui::TextStyle::Body.resolve(ui.style()),
                palette.title_active_text,
            );
            ui.painter().with_clip_rect(title_clip).galley(
                Pos2::new(title_clip.left(), title_rect.center().y - galley.size().y * 0.5),
                galley,
                palette.title_active_text,
            );

            let drag_rect = Rect::from_min_max(
                Pos2::new(title_rect.left(), title_rect.top() + 3.0),
                Pos2::new(max_rect.left() - 2.0, title_rect.bottom()),
            );
            let drag_resp =
                ui.interact(drag_rect, Id::new("credits_title_drag"), Sense::click_and_drag());
            if drag_resp.double_clicked() {
                toggle_max = true;
            }
            if drag_resp.dragged() && !credits.maximized {
                *stored_rect = stored_rect.translate(drag_resp.drag_delta());
            }

            let max_resp = paint_titlebar_button(
                ui,
                max_rect,
                Id::new("credits_max_btn"),
                false,
                &palette,
                |p, r| {
                    draw_maximize_glyph(p, r, credits.maximized, palette.text_primary);
                },
            )
            .on_hover_text(if credits.maximized { "Restore" } else { "Maximize" });
            if max_resp.clicked() {
                toggle_max = true;
            }

            let close_resp = paint_titlebar_button(
                ui,
                close_rect,
                Id::new("credits_close_btn"),
                false,
                &palette,
                |p, r| {
                    let c = r.shrink(4.0);
                    p.line_segment(
                        [c.left_top(), c.right_bottom()],
                        Stroke::new(1.6_f32, palette.text_primary),
                    );
                    p.line_segment(
                        [c.right_top(), c.left_bottom()],
                        Stroke::new(1.6_f32, palette.text_primary),
                    );
                },
            );
            if close_resp.clicked() {
                close_clicked = true;
            }

            let content_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 8.0, title_rect.bottom() + 6.0),
                Pos2::new(rect.right() - 8.0, rect.bottom() - 8.0),
            );
            ui.scope_builder(UiBuilder::new().max_rect(content_rect), |ui| {
                ui.set_clip_rect(content_rect);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        credits_action =
                            render_credits(ui, icons, *theme, desktop_shortcuts_checked);
                    });
            });

            draw_bevel_rect(ui.painter(), rect, true, &palette);

            if !credits.maximized {
                draw_bottom_right_grip(ui.painter(), rect, &palette);
                interact_remaining_resize_handles(
                    ui,
                    ctx,
                    "credits_resize",
                    rect,
                    edge_hit,
                    corner_hit,
                    stored_rect,
                    bounds,
                    min_size,
                );
            }
        });

    if toggle_max {
        if credits.maximized {
            credits.maximized = false;
            if let Some(rest) = credits.restore_rect.take() {
                credits.rect = Some(rest);
            }
        } else {
            credits.restore_rect = credits.rect;
            credits.maximized = true;
        }
    }

    if close_clicked {
        credits.open = false;
    }

    match credits_action {
        CreditsAction::None => {}
        CreditsAction::OpenUrl(url) => {
            if let Err(err) = platform::open_url(&url) {
                NotificationToast::push(
                    notifications,
                    NotifyLevel::Error,
                    format!("Could not open URL: {err}"),
                );
            }
        }
        CreditsAction::SetTheme(preset) => {
            *theme = preset;
            apply_theme(ctx, preset);
            service_ctx.settings.theme_id = preset.id().to_string();
            if let Err(err) = service_ctx.settings.save() {
                NotificationToast::push(
                    notifications,
                    NotifyLevel::Warn,
                    format!("Could not save theme: {err}"),
                );
            }
        }
        CreditsAction::InstallShortcuts { desktop } => {
            if let Some(cb) = shortcuts {
                match (cb.install)(desktop) {
                    Ok(count) => NotificationToast::push(
                        notifications,
                        NotifyLevel::Info,
                        format!("Installed {count} OctoKing shortcut(s)."),
                    ),
                    Err(err) => NotificationToast::push(notifications, NotifyLevel::Error, err),
                }
            }
        }
        CreditsAction::UninstallShortcuts => {
            if let Some(cb) = shortcuts {
                match (cb.uninstall)() {
                    Ok(count) => NotificationToast::push(
                        notifications,
                        NotifyLevel::Info,
                        format!("Removed {count} OctoKing shortcut(s)."),
                    ),
                    Err(err) => NotificationToast::push(notifications, NotifyLevel::Error, err),
                }
            }
        }
    }
}

pub fn paint_titlebar_button(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    active: bool,
    palette: &RetroPalette,
    draw_glyph: impl FnOnce(&egui::Painter, Rect),
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    if ui.is_rect_visible(rect) {
        let pressed = active || resp.is_pointer_button_down_on();
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);
        draw_bevel_rect(ui.painter(), rect, !pressed, palette);
        let glyph_rect = if pressed {
            rect.translate(Vec2::splat(1.0))
        } else {
            rect
        };
        draw_glyph(ui.painter(), glyph_rect);
    }
    resp
}

pub fn paint_horizontal_gradient(
    painter: &egui::Painter,
    rect: Rect,
    left: Color32,
    right: Color32,
) {
    let mut mesh = Mesh::default();
    let i0 = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(i0, i0 + 1, i0 + 2);
    mesh.add_triangle(i0, i0 + 2, i0 + 3);
    painter.add(egui::Shape::mesh(mesh));
}

pub fn panic_message(err: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = err.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = err.downcast_ref::<String>() {
        s.clone()
    } else {
        "Unknown module panic".to_string()
    }
}
