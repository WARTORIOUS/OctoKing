use egui::{CornerRadius, Painter, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::theme::{active_palette, RetroPalette};

pub fn draw_bevel_rect(painter: &Painter, rect: Rect, raised: bool, palette: &RetroPalette) {
    let (tl_outer, tl_inner, br_outer, br_inner) = if raised {
        (
            palette.bevel_light,
            palette.bevel_highlight,
            palette.bevel_dark,
            palette.bevel_shadow,
        )
    } else {
        (
            palette.bevel_shadow,
            palette.bevel_dark,
            palette.bevel_light,
            palette.bevel_highlight,
        )
    };

    let l = rect.left();
    let r = rect.right() - 1.0;
    let t = rect.top();
    let b = rect.bottom() - 1.0;

    // Outer 1px border
    painter.line_segment([egui::pos2(l, t), egui::pos2(r, t)], Stroke::new(1.0_f32, tl_outer));
    painter.line_segment([egui::pos2(l, t), egui::pos2(l, b)], Stroke::new(1.0_f32, tl_outer));
    painter.line_segment([egui::pos2(l, b), egui::pos2(r, b)], Stroke::new(1.0_f32, br_outer));
    painter.line_segment([egui::pos2(r, t), egui::pos2(r, b)], Stroke::new(1.0_f32, br_outer));

    // Inner 1px border
    if rect.width() >= 4.0 && rect.height() >= 4.0 {
        let il = l + 1.0;
        let ir = r - 1.0;
        let it = t + 1.0;
        let ib = b - 1.0;
        painter.line_segment(
            [egui::pos2(il, it), egui::pos2(ir, it)],
            Stroke::new(1.0_f32, tl_inner),
        );
        painter.line_segment(
            [egui::pos2(il, it), egui::pos2(il, ib)],
            Stroke::new(1.0_f32, tl_inner),
        );
        painter.line_segment(
            [egui::pos2(il, ib), egui::pos2(ir, ib)],
            Stroke::new(1.0_f32, br_inner),
        );
        painter.line_segment(
            [egui::pos2(ir, it), egui::pos2(ir, ib)],
            Stroke::new(1.0_f32, br_inner),
        );
    }
}

pub fn bevel_frame_raised<R>(
    ui: &mut Ui,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let palette = active_palette(ui.ctx());
    let inner = egui::Frame::new()
        .fill(palette.panel_bg)
        .inner_margin(egui::Margin::same(4))
        .corner_radius(CornerRadius::ZERO)
        .show(ui, add_contents);
    draw_bevel_rect(ui.painter(), inner.response.rect, true, &palette);
    inner
}

pub fn bevel_frame_sunken<R>(
    ui: &mut Ui,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let palette = active_palette(ui.ctx());
    let inner = egui::Frame::new()
        .fill(palette.surface_bg)
        .inner_margin(egui::Margin::same(4))
        .corner_radius(CornerRadius::ZERO)
        .show(ui, add_contents);
    draw_bevel_rect(ui.painter(), inner.response.rect, false, &palette);
    inner
}

pub fn classic_button(ui: &mut Ui, label: &str) -> Response {
    classic_button_sized(ui, label, Vec2::ZERO)
}

pub fn classic_button_sized(ui: &mut Ui, label: &str, min_size: Vec2) -> Response {
    let palette = active_palette(ui.ctx());
    let padding = ui.spacing().button_padding;
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::TextStyle::Button.resolve(ui.style()),
        palette.text_primary,
    );
    let desired = (galley.size() + padding * 2.0 + egui::vec2(4.0, 2.0)).max(min_size);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let pressed = response.is_pointer_button_down_on();
        let bg = if response.hovered() && !pressed {
            palette.panel_bg_alt
        } else {
            palette.panel_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        draw_bevel_rect(ui.painter(), rect, !pressed, &palette);

        let text_offset = if pressed {
            egui::vec2(1.0, 1.0)
        } else {
            Vec2::ZERO
        };
        let text_pos = rect.center() - galley.size() * 0.5 + text_offset;
        ui.painter().galley(text_pos, galley, palette.text_primary);

        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(3.0),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, palette.bevel_dark),
                StrokeKind::Inside,
            );
        }
    }

    response
}

pub fn classic_toggle_button(ui: &mut Ui, label: &str, active: bool) -> Response {
    let palette = active_palette(ui.ctx());
    let padding = ui.spacing().button_padding;
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::TextStyle::Button.resolve(ui.style()),
        palette.text_primary,
    );
    let desired = galley.size() + padding * 2.0 + egui::vec2(4.0, 2.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let pressed = active || response.is_pointer_button_down_on();
        let bg = if active || response.hovered() {
            palette.panel_bg_alt
        } else {
            palette.panel_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        draw_bevel_rect(ui.painter(), rect, !pressed, &palette);

        let text_offset = if pressed {
            egui::vec2(1.0, 1.0)
        } else {
            Vec2::ZERO
        };
        let text_pos = rect.center() - galley.size() * 0.5 + text_offset;
        ui.painter().galley(text_pos, galley, palette.text_primary);
    }

    response
}

pub fn classic_menu_bar<R>(
    ui: &mut Ui,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let palette = active_palette(ui.ctx());
    let inner = egui::Frame::new()
        .fill(palette.panel_bg)
        .inner_margin(egui::Margin::symmetric(4, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| add_contents(ui)).inner
        });

    let rect = inner.response.rect;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), rect.bottom()), egui::pos2(rect.right(), rect.bottom())],
        Stroke::new(1.0_f32, palette.bevel_shadow),
    );
    inner
}

pub fn classic_toolbar_strip<R>(
    ui: &mut Ui,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let palette = active_palette(ui.ctx());
    let inner = egui::Frame::new()
        .fill(palette.panel_bg)
        .inner_margin(egui::Margin::symmetric(4, 3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| add_contents(ui)).inner
        });

    let rect = inner.response.rect;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), rect.top()), egui::pos2(rect.right(), rect.top())],
        Stroke::new(1.0_f32, palette.bevel_light),
    );
    ui.painter().line_segment(
        [egui::pos2(rect.left(), rect.bottom()), egui::pos2(rect.right(), rect.bottom())],
        Stroke::new(1.0_f32, palette.bevel_shadow),
    );
    inner
}

pub fn classic_status_bar<R>(
    ui: &mut Ui,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let palette = active_palette(ui.ctx());
    let inner = egui::Frame::new()
        .fill(palette.panel_bg)
        .inner_margin(egui::Margin::symmetric(4, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| add_contents(ui)).inner
        });

    let rect = inner.response.rect;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), rect.top()), egui::pos2(rect.right(), rect.top())],
        Stroke::new(1.0_f32, palette.bevel_shadow),
    );
    inner
}

pub fn classic_status_pane(ui: &mut Ui, text: &str, min_width: f32) {
    let palette = active_palette(ui.ctx());
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, palette.text_primary);
    let desired = egui::vec2((galley.size().x + 12.0).max(min_width), 20.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);
        draw_bevel_rect(ui.painter(), rect, false, &palette);
        let pos = egui::pos2(rect.left() + 6.0, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(pos, galley, palette.text_primary);
    }
}

pub fn classic_separator(ui: &mut Ui) {
    let palette = active_palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(4.0), 4.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let y = rect.center().y;
        ui.painter().line_segment(
            [egui::pos2(rect.left(), y - 0.5), egui::pos2(rect.right(), y - 0.5)],
            Stroke::new(1.0_f32, palette.bevel_shadow),
        );
        ui.painter().line_segment(
            [egui::pos2(rect.left(), y + 0.5), egui::pos2(rect.right(), y + 0.5)],
            Stroke::new(1.0_f32, palette.bevel_light),
        );
    }
}

pub fn classic_vertical_separator(ui: &mut Ui) {
    let palette = active_palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 20.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let x = rect.center().x;
        ui.painter().line_segment(
            [egui::pos2(x - 0.5, rect.top() + 2.0), egui::pos2(x - 0.5, rect.bottom() - 2.0)],
            Stroke::new(1.0_f32, palette.bevel_shadow),
        );
        ui.painter().line_segment(
            [egui::pos2(x + 0.5, rect.top() + 2.0), egui::pos2(x + 0.5, rect.bottom() - 2.0)],
            Stroke::new(1.0_f32, palette.bevel_light),
        );
    }
}
