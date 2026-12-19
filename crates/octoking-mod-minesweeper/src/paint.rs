use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use octoking_ui::{draw_bevel_rect, RetroPalette, ThemePreset};

use crate::engine::SmileyMood;

/// Classic 7-segment display bitmasks: [top, top-left, top-right, mid, bot-left, bot-right, bot]
fn segment_mask(ch: char) -> u8 {
    match ch {
        '0' => 0b0111_0111,
        '1' => 0b0010_0100,
        '2' => 0b0101_1101,
        '3' => 0b0110_1101,
        '4' => 0b0010_1110,
        '5' => 0b0110_1011,
        '6' => 0b0111_1011,
        '7' => 0b0010_0101,
        '8' => 0b0111_1111,
        '9' => 0b0110_1111,
        '-' => 0b0000_1000,
        _ => 0,
    }
}

/// Formats an integer into 3 classic LED characters supporting `-99` to `999`.
pub fn format_led_value(value: i32) -> [char; 3] {
    let clamped = value.clamp(-99, 999);
    if clamped < 0 {
        let abs = (-clamped) as u32;
        [
            '-',
            char::from_digit((abs / 10) % 10, 10).unwrap_or('0'),
            char::from_digit(abs % 10, 10).unwrap_or('0'),
        ]
    } else {
        let u = clamped as u32;
        [
            char::from_digit((u / 100) % 10, 10).unwrap_or('0'),
            char::from_digit((u / 10) % 10, 10).unwrap_or('0'),
            char::from_digit(u % 10, 10).unwrap_or('0'),
        ]
    }
}

pub fn draw_led_display(painter: &Painter, rect: Rect, value: i32, palette: &RetroPalette) {
    // Classic sunken 1px bezel around pure black LED backing.
    painter.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(0x06, 0x06, 0x06));
    let l = rect.left();
    let r = rect.right() - 1.0;
    let t = rect.top();
    let b = rect.bottom() - 1.0;
    painter.line_segment([pos2(l, t), pos2(r, t)], Stroke::new(1.0_f32, palette.bevel_shadow));
    painter.line_segment([pos2(l, t), pos2(l, b)], Stroke::new(1.0_f32, palette.bevel_shadow));
    painter.line_segment([pos2(l, b), pos2(r, b)], Stroke::new(1.0_f32, palette.bevel_light));
    painter.line_segment([pos2(r, t), pos2(r, b)], Stroke::new(1.0_f32, palette.bevel_light));

    let inner = rect.shrink2(vec2(4.0, 3.0));
    let gap = 3.0_f32;
    let digit_w = (inner.width() - gap * 2.0) / 3.0;
    let digit_h = inner.height();
    let chars = format_led_value(value);

    let lit = Color32::from_rgb(0xFF, 0x1A, 0x1A);
    let dim = Color32::from_rgb(0x36, 0x00, 0x00);

    for (i, ch) in chars.iter().enumerate() {
        let x0 = inner.left() + i as f32 * (digit_w + gap);
        let drect = Rect::from_min_size(pos2(x0, inner.top()), vec2(digit_w, digit_h));
        draw_seven_segment_digit(painter, drect, segment_mask(*ch), lit, dim);
    }
}

fn draw_seven_segment_digit(
    painter: &Painter,
    rect: Rect,
    mask: u8,
    lit: Color32,
    dim: Color32,
) {
    let t = (rect.width() * 0.22).clamp(2.0, 3.8);
    let half = t * 0.5;
    let pad = 0.6;
    let x0 = rect.left();
    let x1 = rect.right();
    let y0 = rect.top();
    let ym = rect.center().y;
    let y1 = rect.bottom();

    // Horizontal segment polygon helper (tapered hexagonal ends).
    let horiz = |y: f32, active: bool| {
        let color = if active { lit } else { dim };
        let xl = x0 + half + pad;
        let xr = x1 - half - pad;
        painter.add(Shape::convex_polygon(
            vec![
                pos2(xl, y),
                pos2(xl + half, y - half),
                pos2(xr - half, y - half),
                pos2(xr, y),
                pos2(xr - half, y + half),
                pos2(xl + half, y + half),
            ],
            color,
            Stroke::NONE,
        ));
    };

    // Vertical segment polygon helper (tapered hexagonal ends).
    let vert = |x: f32, yt: f32, yb: f32, active: bool| {
        let color = if active { lit } else { dim };
        let top = yt + half + pad;
        let bot = yb - half - pad;
        painter.add(Shape::convex_polygon(
            vec![
                pos2(x, top),
                pos2(x + half, top + half),
                pos2(x + half, bot - half),
                pos2(x, bot),
                pos2(x - half, bot - half),
                pos2(x - half, top + half),
            ],
            color,
            Stroke::NONE,
        ));
    };

    // Bits: 0=top, 1=top-left, 2=top-right, 3=mid, 4=bot-left, 5=bot-right, 6=bot
    horiz(y0 + half, mask & 0b0000_0001 != 0);
    vert(x0 + half, y0, ym, mask & 0b0000_0010 != 0);
    vert(x1 - half, y0, ym, mask & 0b0000_0100 != 0);
    horiz(ym, mask & 0b0000_1000 != 0);
    vert(x0 + half, ym, y1, mask & 0b0001_0000 != 0);
    vert(x1 - half, ym, y1, mask & 0b0010_0000 != 0);
    horiz(y1 - half, mask & 0b0100_0000 != 0);
}

pub fn draw_smiley_button(
    painter: &Painter,
    rect: Rect,
    mood: SmileyMood,
    pressed: bool,
    palette: &RetroPalette,
) {
    painter.rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);
    draw_bevel_rect(painter, rect, !pressed, palette);

    let shift = if pressed { vec2(1.0, 1.0) } else { vec2(0.0, 0.0) };
    let c = rect.center() + shift;
    let r = (rect.width().min(rect.height()) * 0.34).max(7.0);
    let outline = Color32::BLACK;
    let face_fill = Color32::from_rgb(0xFF, 0xEC, 0x20);

    painter.circle(c, r, face_fill, Stroke::new(1.25_f32, outline));

    match mood {
        SmileyMood::Happy => {
            let eye_r = (r * 0.14).max(1.2);
            painter.circle_filled(c + vec2(-r * 0.34, -r * 0.24), eye_r, outline);
            painter.circle_filled(c + vec2(r * 0.34, -r * 0.24), eye_r, outline);
            draw_arc(painter, c + vec2(0.0, r * 0.06), r * 0.50, 0.30, std::f32::consts::PI - 0.30, 1.35, outline);
        }
        SmileyMood::Nervous => {
            let eye_r = (r * 0.15).max(1.3);
            painter.circle_filled(c + vec2(-r * 0.34, -r * 0.26), eye_r, outline);
            painter.circle_filled(c + vec2(r * 0.34, -r * 0.26), eye_r, outline);
            painter.circle(
                c + vec2(0.0, r * 0.32),
                (r * 0.22).max(1.8),
                Color32::from_rgb(0xFF, 0xEC, 0x20),
                Stroke::new(1.3_f32, outline),
            );
        }
        SmileyMood::Cool => {
            // Sunglasses lenses + bridge + subtle glint
            let lens_y = c.y - r * 0.18;
            let lw = r * 0.56;
            let lh = r * 0.38;
            let left_lens = Rect::from_center_size(pos2(c.x - r * 0.38, lens_y), vec2(lw, lh));
            let right_lens = Rect::from_center_size(pos2(c.x + r * 0.38, lens_y), vec2(lw, lh));
            painter.rect_filled(left_lens, CornerRadius::same(1), outline);
            painter.rect_filled(right_lens, CornerRadius::same(1), outline);
            painter.line_segment(
                [pos2(left_lens.right(), lens_y - lh * 0.15), pos2(right_lens.left(), lens_y - lh * 0.15)],
                Stroke::new(1.4_f32, outline),
            );
            // Ear stems angled to rim
            painter.line_segment(
                [pos2(left_lens.left(), lens_y - lh * 0.18), pos2(c.x - r * 0.96, c.y - r * 0.02)],
                Stroke::new(1.2_f32, outline),
            );
            painter.line_segment(
                [pos2(right_lens.right(), lens_y - lh * 0.18), pos2(c.x + r * 0.96, c.y - r * 0.02)],
                Stroke::new(1.2_f32, outline),
            );
            // White glint bars
            painter.line_segment(
                [
                    left_lens.left_top() + vec2(lw * 0.18, lh * 0.25),
                    left_lens.left_top() + vec2(lw * 0.45, lh * 0.25),
                ],
                Stroke::new(1.0_f32, Color32::WHITE),
            );
            painter.line_segment(
                [
                    right_lens.left_top() + vec2(lw * 0.18, lh * 0.25),
                    right_lens.left_top() + vec2(lw * 0.45, lh * 0.25),
                ],
                Stroke::new(1.0_f32, Color32::WHITE),
            );
            draw_arc(painter, c + vec2(0.0, r * 0.10), r * 0.48, 0.38, std::f32::consts::PI - 0.38, 1.35, outline);
        }
        SmileyMood::Dead => {
            let s = (r * 0.16).max(1.5);
            for ex in [-r * 0.35, r * 0.35] {
                let ec = c + vec2(ex, -r * 0.26);
                painter.line_segment([ec + vec2(-s, -s), ec + vec2(s, s)], Stroke::new(1.3_f32, outline));
                painter.line_segment([ec + vec2(-s, s), ec + vec2(s, -s)], Stroke::new(1.3_f32, outline));
            }
            draw_arc(
                painter,
                c + vec2(0.0, r * 0.62),
                r * 0.46,
                std::f32::consts::PI + 0.45,
                std::f32::consts::TAU - 0.45,
                1.35,
                outline,
            );
        }
    }
}

fn draw_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    width: f32,
    color: Color32,
) {
    const STEPS: usize = 12;
    let pts: Vec<Pos2> = (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let a = start_angle + (end_angle - start_angle) * t;
            pos2(center.x + a.cos() * radius, center.y + a.sin() * radius)
        })
        .collect();
    painter.add(Shape::line(pts, Stroke::new(width, color)));
}

pub fn draw_unrevealed_tile(
    painter: &Painter,
    rect: Rect,
    depressed: bool,
    palette: &RetroPalette,
) {
    if depressed {
        draw_revealed_tile_bg(painter, rect, false, palette);
        return;
    }

    painter.rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);
    let l = rect.left();
    let r = rect.right() - 0.5;
    let t = rect.top();
    let b = rect.bottom() - 0.5;

    let thick = rect.width() >= 20.0;
    painter.line_segment([pos2(l, t), pos2(r, t)], Stroke::new(1.0_f32, palette.bevel_light));
    painter.line_segment([pos2(l, t), pos2(l, b)], Stroke::new(1.0_f32, palette.bevel_light));
    painter.line_segment([pos2(l, b), pos2(r, b)], Stroke::new(1.0_f32, palette.bevel_shadow));
    painter.line_segment([pos2(r, t), pos2(r, b)], Stroke::new(1.0_f32, palette.bevel_shadow));

    if thick {
        let il = l + 1.0;
        let ir = r - 1.0;
        let it = t + 1.0;
        let ib = b - 1.0;
        painter.line_segment([pos2(il, it), pos2(ir, it)], Stroke::new(1.0_f32, palette.bevel_light));
        painter.line_segment([pos2(il, it), pos2(il, ib)], Stroke::new(1.0_f32, palette.bevel_light));
        painter.line_segment([pos2(il, ib), pos2(ir, ib)], Stroke::new(1.0_f32, palette.bevel_shadow));
        painter.line_segment([pos2(ir, it), pos2(ir, ib)], Stroke::new(1.0_f32, palette.bevel_shadow));
    }
}

pub fn draw_revealed_tile_bg(
    painter: &Painter,
    rect: Rect,
    exploded: bool,
    palette: &RetroPalette,
) {
    let fill = if exploded {
        Color32::from_rgb(0xFF, 0x00, 0x00)
    } else if palette.preset == ThemePreset::RetroDark {
        Color32::from_rgb(0x28, 0x2C, 0x32)
    } else {
        palette.panel_bg
    };
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    // Subtle authentic top/left grid line separating revealed cells.
    painter.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, palette.bevel_shadow),
    );
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0_f32, palette.bevel_shadow),
    );
}

pub fn draw_mine(painter: &Painter, rect: Rect) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let r = (s * 0.24).max(2.6);
    let spike = (s * 0.36).max(4.0);
    let diag = spike * 0.72;
    let stroke_w = (s * 0.09).clamp(1.1, 2.2);
    let black = Color32::BLACK;

    // Cardinal spikes
    painter.line_segment([pos2(c.x - spike, c.y), pos2(c.x + spike, c.y)], Stroke::new(stroke_w, black));
    painter.line_segment([pos2(c.x, c.y - spike), pos2(c.x, c.y + spike)], Stroke::new(stroke_w, black));
    // Diagonal spikes
    painter.line_segment(
        [pos2(c.x - diag, c.y - diag), pos2(c.x + diag, c.y + diag)],
        Stroke::new(stroke_w * 0.9, black),
    );
    painter.line_segment(
        [pos2(c.x - diag, c.y + diag), pos2(c.x + diag, c.y - diag)],
        Stroke::new(stroke_w * 0.9, black),
    );

    // Core sphere
    painter.circle_filled(c, r, black);

    // Crisp specular white glint in top-left quadrant
    painter.circle_filled(
        pos2(c.x - r * 0.36, c.y - r * 0.36),
        (r * 0.28).max(1.0),
        Color32::WHITE,
    );
}

pub fn draw_flag(painter: &Painter, rect: Rect) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let pole_x = c.x + s * 0.06;
    let top_y = c.y - s * 0.30;
    let bot_y = c.y + s * 0.24;
    let stroke_w = (s * 0.09).clamp(1.2, 2.2);

    // Flagpole
    painter.line_segment([pos2(pole_x, top_y), pos2(pole_x, bot_y)], Stroke::new(stroke_w, Color32::BLACK));

    // Stepped classic black base
    let base_top = Rect::from_center_size(pos2(c.x, bot_y), vec2(s * 0.34, (s * 0.10).max(1.6)));
    let base_bot = Rect::from_center_size(
        pos2(c.x, bot_y + (s * 0.09).max(1.5)),
        vec2(s * 0.56, (s * 0.11).max(2.0)),
    );
    painter.rect_filled(base_top, CornerRadius::ZERO, Color32::BLACK);
    painter.rect_filled(base_bot, CornerRadius::ZERO, Color32::BLACK);

    // Vibrant red triangular pennant
    let pennant_left = c.x - s * 0.30;
    let pennant_mid_y = c.y - s * 0.12;
    let pennant_bot_y = c.y + s * 0.06;
    painter.add(Shape::convex_polygon(
        vec![
            pos2(pole_x + 0.5, top_y),
            pos2(pennant_left, pennant_mid_y),
            pos2(pole_x + 0.5, pennant_bot_y),
        ],
        Color32::from_rgb(0xE8, 0x00, 0x00),
        Stroke::NONE,
    ));
}

pub fn draw_wrong_flag(painter: &Painter, rect: Rect) {
    draw_mine(painter, rect);
    let inset = rect.width().min(rect.height()) * 0.16;
    let r = rect.shrink(inset);
    let w = (rect.width().min(rect.height()) * 0.11).clamp(1.5, 3.0);
    let red = Color32::from_rgb(0xE8, 0x00, 0x00);
    painter.line_segment([r.left_top(), r.right_bottom()], Stroke::new(w, red));
    painter.line_segment([r.right_top(), r.left_bottom()], Stroke::new(w, red));
}

pub fn draw_question_mark(painter: &Painter, rect: Rect, palette: &RetroPalette) {
    let s = rect.width().min(rect.height());
    let color = if palette.preset == ThemePreset::RetroDark {
        Color32::from_rgb(0xF0, 0xF0, 0xF0)
    } else {
        Color32::BLACK
    };
    let font = FontId::proportional((s * 0.72).max(10.0));
    let center = rect.center();
    painter.text(center, Align2::CENTER_CENTER, "?", font.clone(), color);
    painter.text(center + vec2(0.7, 0.0), Align2::CENTER_CENTER, "?", font, color);
}

pub fn number_color(n: u8, palette: &RetroPalette) -> Color32 {
    if palette.preset == ThemePreset::RetroDark {
        match n {
            1 => Color32::from_rgb(0x55, 0x99, 0xFF),
            2 => Color32::from_rgb(0x4C, 0xC9, 0x5B),
            3 => Color32::from_rgb(0xFF, 0x55, 0x55),
            4 => Color32::from_rgb(0x88, 0x88, 0xFF),
            5 => Color32::from_rgb(0xE0, 0x6C, 0x6C),
            6 => Color32::from_rgb(0x40, 0xD0, 0xD0),
            7 => Color32::from_rgb(0xEE, 0xEE, 0xEE),
            _ => Color32::from_rgb(0xAA, 0xAA, 0xAA),
        }
    } else {
        match n {
            1 => Color32::from_rgb(0x00, 0x00, 0xFF),
            2 => Color32::from_rgb(0x00, 0x80, 0x00),
            3 => Color32::from_rgb(0xFF, 0x00, 0x00),
            4 => Color32::from_rgb(0x00, 0x00, 0x80),
            5 => Color32::from_rgb(0x80, 0x00, 0x00),
            6 => Color32::from_rgb(0x00, 0x80, 0x80),
            7 => Color32::from_rgb(0x00, 0x00, 0x00),
            _ => Color32::from_rgb(0x80, 0x80, 0x80),
        }
    }
}

pub fn draw_number(painter: &Painter, rect: Rect, n: u8, palette: &RetroPalette) {
    if n == 0 {
        return;
    }
    let s = rect.width().min(rect.height());
    let color = number_color(n, palette);
    let font = FontId::proportional((s * 0.72).max(10.0));
    let text = match n {
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        _ => "8",
    };
    let center = rect.center() + vec2(-0.3, 0.2);
    // Double-stamp horizontally for authentic bold classic digit weight.
    painter.text(center, Align2::CENTER_CENTER, text, font.clone(), color);
    painter.text(center + vec2(0.8, 0.0), Align2::CENTER_CENTER, text, font, color);
}

pub fn draw_hint_highlight(painter: &Painter, rect: Rect, pulse: f32) {
    let alpha = (145.0 + pulse * 100.0).clamp(110.0, 255.0) as u8;
    let border = Color32::from_rgba_unmultiplied(0x14, 0xC8, 0x52, alpha);
    let tint = Color32::from_rgba_unmultiplied(0x28, 0xE0, 0x6A, (alpha as f32 * 0.22) as u8);
    painter.rect_filled(rect.shrink(1.0), CornerRadius::ZERO, tint);
    painter.rect_stroke(
        rect.shrink(1.0),
        CornerRadius::ZERO,
        Stroke::new(2.0_f32, border),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn led_formatting_handles_negative_and_clamps() {
        assert_eq!(format_led_value(0), ['0', '0', '0']);
        assert_eq!(format_led_value(10), ['0', '1', '0']);
        assert_eq!(format_led_value(999), ['9', '9', '9']);
        assert_eq!(format_led_value(1500), ['9', '9', '9']);
        assert_eq!(format_led_value(-5), ['-', '0', '5']);
        assert_eq!(format_led_value(-99), ['-', '9', '9']);
        assert_eq!(format_led_value(-250), ['-', '9', '9']);
    }
}
