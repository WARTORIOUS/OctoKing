use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Shape,
    Stroke, StrokeKind,
};

use crate::engine::{Card, CardBack, Suit};

pub const FELT_BASE: Color32 = Color32::from_rgb(0x00, 0x7A, 0x3D);
pub const FELT_DEEP: Color32 = Color32::from_rgb(0x00, 0x42, 0x20);
pub const FELT_HIGHLIGHT: Color32 = Color32::from_rgb(0x0A, 0x91, 0x4C);

pub const CARD_RED: Color32 = Color32::from_rgb(0xC8, 0x16, 0x22);
pub const CARD_BLACK: Color32 = Color32::from_rgb(0x18, 0x1B, 0x22);
pub const CARD_IVORY: Color32 = Color32::from_rgb(0xFD, 0xFC, 0xF8);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x28, 0x2B, 0x30);
pub const CARD_SHADOW: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 72);

pub const HIGHLIGHT_SELECT: Color32 = Color32::from_rgb(0x46, 0xE6, 0xFF);
pub const HIGHLIGHT_TARGET: Color32 = Color32::from_rgb(0xFF, 0xE2, 0x52);
pub const HIGHLIGHT_HINT: Color32 = Color32::from_rgb(0xFF, 0xC8, 0x2E);

pub fn suit_color(suit: Suit) -> Color32 {
    if suit.is_red() {
        CARD_RED
    } else {
        CARD_BLACK
    }
}

pub fn card_corner_radius(rect: Rect) -> CornerRadius {
    let r = (rect.width() * 0.085).clamp(3.0, 9.0).round() as u8;
    CornerRadius::same(r)
}

/// Draw classic rich baize green felt with subtle dark inner vignette and stitched border.
pub fn draw_felt_background(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::ZERO, FELT_BASE);

    // Subtle soft radial-like glow near the top center of the table.
    let center = pos2(rect.center().x, rect.top() + rect.height() * 0.34);
    let max_dim = rect.width().max(rect.height());
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let alpha = (26.0 * (1.0 - t * 0.85)) as u8;
        let c = Color32::from_rgba_premultiplied(
            (FELT_HIGHLIGHT.r() as u16 * alpha as u16 / 255) as u8,
            (FELT_HIGHLIGHT.g() as u16 * alpha as u16 / 255) as u8,
            (FELT_HIGHLIGHT.b() as u16 * alpha as u16 / 255) as u8,
            alpha,
        );
        painter.circle_filled(center, max_dim * (0.20 + t * 0.22), c);
    }

    // Soft dark inner vignette bands along all four edges.
    let bands = 14;
    let thickness = (rect.width().min(rect.height()) * 0.14).clamp(18.0, 90.0);
    for i in 0..bands {
        let frac = 1.0 - (i as f32 / bands as f32);
        let inset = i as f32 * (thickness / bands as f32);
        let alpha = (56.0 * frac * frac) as u8;
        let stroke_col = Color32::from_rgba_premultiplied(0, (24.0 * frac) as u8, (12.0 * frac) as u8, alpha);
        let band_rect = rect.shrink(inset);
        if band_rect.width() > 4.0 && band_rect.height() > 4.0 {
            painter.rect_stroke(
                band_rect,
                CornerRadius::ZERO,
                Stroke::new((thickness / bands as f32) + 1.0, stroke_col),
                StrokeKind::Inside,
            );
        }
    }

    // Crisp classic inner felt edge frame.
    let frame = rect.shrink(4.0);
    if frame.width() > 16.0 && frame.height() > 16.0 {
        painter.rect_stroke(
            frame,
            CornerRadius::same(4),
            Stroke::new(1.5_f32, FELT_DEEP),
            StrokeKind::Inside,
        );
        painter.rect_stroke(
            frame.shrink(2.0),
            CornerRadius::same(3),
            Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(150, 220, 175, 42)),
            StrokeKind::Inside,
        );
    }
}

/// Draw a crisp procedural suit symbol using only convex `egui::Painter` primitives.
pub fn draw_suit(painter: &Painter, center: Pos2, radius: f32, suit: Suit, color: Color32) {
    draw_suit_oriented(painter, center, radius, suit, color, false);
}

pub fn draw_suit_oriented(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    suit: Suit,
    color: Color32,
    upside_down: bool,
) {
    if radius <= 0.8 {
        return;
    }
    let dir = if upside_down { -1.0 } else { 1.0 };
    let r = radius;

    match suit {
        Suit::Diamonds => {
            let pts = vec![
                pos2(center.x, center.y - r * 1.08),
                pos2(center.x + r * 0.82, center.y),
                pos2(center.x, center.y + r * 1.08),
                pos2(center.x - r * 0.82, center.y),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Suit::Hearts => {
            let lobe_r = r * 0.48;
            let lobe_y = center.y - dir * r * 0.28;
            let lobe_dx = r * 0.43;
            painter.circle_filled(pos2(center.x - lobe_dx, lobe_y), lobe_r, color);
            painter.circle_filled(pos2(center.x + lobe_dx, lobe_y), lobe_r, color);

            // Bridge rect sealing the space between the two lobes + convex lower wedge.
            let y_top = (center.y - dir * r * 0.30).min(center.y - dir * r * 0.04);
            let y_bot = (center.y - dir * r * 0.30).max(center.y - dir * r * 0.04);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(center.x - lobe_dx, y_top),
                    pos2(center.x + lobe_dx, y_bot),
                ),
                CornerRadius::ZERO,
                color,
            );

            let tip = pos2(center.x, center.y + dir * r * 0.96);
            let side_l = pos2(center.x - r * 0.85, center.y - dir * r * 0.08);
            let side_r = pos2(center.x + r * 0.85, center.y - dir * r * 0.08);
            let pts = if upside_down {
                vec![tip, side_l, side_r]
            } else {
                vec![side_l, side_r, tip]
            };
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Suit::Spades => {
            // Convex pointed upper blade (inverted Heart) + two lobes + flared base stem.
            let tip = pos2(center.x, center.y - dir * r * 1.00);
            let side_l = pos2(center.x - r * 0.85, center.y + dir * r * 0.06);
            let side_r = pos2(center.x + r * 0.85, center.y + dir * r * 0.06);
            let lobe_r = r * 0.44;
            let lobe_y = center.y + dir * r * 0.24;
            let lobe_dx = r * 0.41;

            let blade = if upside_down {
                vec![tip, side_l, side_r]
            } else {
                vec![tip, side_r, side_l]
            };
            painter.add(Shape::convex_polygon(blade, color, Stroke::NONE));

            let y_top = (center.y + dir * r * 0.04).min(lobe_y);
            let y_bot = (center.y + dir * r * 0.04).max(lobe_y);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(center.x - lobe_dx, y_top),
                    pos2(center.x + lobe_dx, y_bot),
                ),
                CornerRadius::ZERO,
                color,
            );
            painter.circle_filled(pos2(center.x - lobe_dx, lobe_y), lobe_r, color);
            painter.circle_filled(pos2(center.x + lobe_dx, lobe_y), lobe_r, color);

            // Flared stem strictly on the lobe side (+dir), never double-negated.
            let stem_top = center.y + dir * r * 0.22;
            let stem_bot = center.y + dir * r * 0.98;
            let stem = if upside_down {
                vec![
                    pos2(center.x - r * 0.36, stem_bot),
                    pos2(center.x + r * 0.36, stem_bot),
                    pos2(center.x + r * 0.14, stem_top),
                    pos2(center.x - r * 0.14, stem_top),
                ]
            } else {
                vec![
                    pos2(center.x - r * 0.14, stem_top),
                    pos2(center.x + r * 0.14, stem_top),
                    pos2(center.x + r * 0.36, stem_bot),
                    pos2(center.x - r * 0.36, stem_bot),
                ]
            };
            painter.add(Shape::convex_polygon(stem, color, Stroke::NONE));
        }
        Suit::Clubs => {
            let lobe_r = r * 0.43;
            let top = pos2(center.x, center.y - dir * r * 0.44);
            let left = pos2(center.x - r * 0.46, center.y + dir * r * 0.15);
            let right = pos2(center.x + r * 0.46, center.y + dir * r * 0.15);
            painter.circle_filled(top, lobe_r, color);
            painter.circle_filled(left, lobe_r, color);
            painter.circle_filled(right, lobe_r, color);
            // Solid center fill completely sealing the gap between all three lobes.
            painter.circle_filled(pos2(center.x, center.y - dir * r * 0.02), r * 0.34, color);

            // Flared stem strictly on the lower-lobe side (+dir), never double-negated.
            let stem_top = center.y + dir * r * 0.10;
            let stem_bot = center.y + dir * r * 0.96;
            let stem = if upside_down {
                vec![
                    pos2(center.x - r * 0.35, stem_bot),
                    pos2(center.x + r * 0.35, stem_bot),
                    pos2(center.x + r * 0.13, stem_top),
                    pos2(center.x - r * 0.13, stem_top),
                ]
            } else {
                vec![
                    pos2(center.x - r * 0.13, stem_top),
                    pos2(center.x + r * 0.13, stem_top),
                    pos2(center.x + r * 0.35, stem_bot),
                    pos2(center.x - r * 0.35, stem_bot),
                ]
            };
            painter.add(Shape::convex_polygon(stem, color, Stroke::NONE));
        }
    }
}

/// Draw a subtle drop shadow behind a card rectangle.
pub fn draw_card_shadow(painter: &Painter, rect: Rect, offset: egui::Vec2) {
    let shadow_rect = rect.translate(offset);
    painter.rect_filled(shadow_rect, card_corner_radius(rect), CARD_SHADOW);
}

/// Draw an empty pile slot (foundation, stock, or tableau).
pub fn draw_empty_foundation(painter: &Painter, rect: Rect, suit: Suit, highlight: Option<Color32>) {
    let cr = card_corner_radius(rect);
    let slot_bg = Color32::from_rgb(0x00, 0x56, 0x2B);
    painter.rect_filled(rect, cr, slot_bg);
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.5_f32, Color32::from_rgb(0x46, 0x9F, 0x67)),
        StrokeKind::Inside,
    );

    // Subtle inner rim.
    painter.rect_stroke(
        rect.shrink(3.5),
        CornerRadius::same(cr.nw.saturating_sub(2)),
        Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0x42, 0x20)),
        StrokeKind::Inside,
    );

    // Solid opaque pre-blended suit silhouette (zero alpha double-blending on overlaps).
    let faint = Color32::from_rgb(0x28, 0x86, 0x50);
    let r = (rect.width() * 0.24).clamp(8.0, 24.0);
    draw_suit(painter, rect.center(), r, suit, faint);

    if let Some(col) = highlight {
        draw_glow_outline(painter, rect, col);
    }
}

pub fn draw_empty_stock(painter: &Painter, rect: Rect, can_recycle: bool, highlight: Option<Color32>) {
    let cr = card_corner_radius(rect);
    painter.rect_filled(rect, cr, Color32::from_rgba_premultiplied(0, 48, 22, 115));
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.5_f32, Color32::from_rgba_premultiplied(120, 200, 145, 110)),
        StrokeKind::Inside,
    );

    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.24).clamp(9.0, 26.0);

    if can_recycle {
        // Painted circular recycle ring + arrowhead (classic green/gold ring).
        let col = Color32::from_rgba_premultiplied(185, 245, 195, 210);
        let segs = 28;
        let start_a = -0.35_f32;
        let end_a = std::f32::consts::TAU - 0.85;
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let a = start_a + (end_a - start_a) * (i as f32 / segs as f32);
            pts.push(pos2(c.x + a.cos() * r, c.y + a.sin() * r));
        }
        painter.add(Shape::line(pts, Stroke::new((r * 0.24).clamp(2.5, 5.5), col)));

        // Arrowhead at the end of the arc.
        let tip = pos2(c.x + start_a.cos() * r, c.y + start_a.sin() * r);
        let head = vec![
            pos2(tip.x + r * 0.34, tip.y - r * 0.08),
            pos2(tip.x - r * 0.24, tip.y - r * 0.36),
            pos2(tip.x - r * 0.14, tip.y + r * 0.28),
        ];
        painter.add(Shape::convex_polygon(head, col, Stroke::NONE));
    } else {
        // Vegas exhausted stock: bold muted red X.
        let col = Color32::from_rgba_premultiplied(210, 75, 70, 210);
        let sw = (r * 0.28).clamp(3.0, 6.0);
        let d = r * 0.78;
        painter.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], Stroke::new(sw, col));
        painter.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], Stroke::new(sw, col));
    }

    if let Some(col) = highlight {
        draw_glow_outline(painter, rect, col);
    }
}

pub fn draw_empty_tableau(painter: &Painter, rect: Rect, highlight: Option<Color32>) {
    let cr = card_corner_radius(rect);
    painter.rect_filled(rect, cr, Color32::from_rgba_premultiplied(0, 48, 22, 72));
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.5_f32, Color32::from_rgba_premultiplied(120, 200, 145, 90)),
        StrokeKind::Inside,
    );
    if let Some(col) = highlight {
        draw_glow_outline(painter, rect, col);
    }
}

pub fn draw_glow_outline(painter: &Painter, rect: Rect, color: Color32) {
    let cr = card_corner_radius(rect);
    let outer_alpha = Color32::from_rgba_premultiplied(color.r() / 2, color.g() / 2, color.b() / 2, 130);
    painter.rect_stroke(rect.expand(2.5), cr, Stroke::new(3.5_f32, outer_alpha), StrokeKind::Outside);
    painter.rect_stroke(rect, cr, Stroke::new(2.2_f32, color), StrokeKind::Inside);
}

/// Draw a face-up playing card with corner rank/suit, classic pip layout, or retro court emblem.
pub fn draw_card_face(
    painter: &Painter,
    rect: Rect,
    card: Card,
    highlight: Option<Color32>,
    draw_shadow: bool,
) {
    if rect.width() < 8.0 || rect.height() < 8.0 {
        return;
    }
    if draw_shadow {
        draw_card_shadow(painter, rect, vec2(2.0, 2.5));
    }

    let cr = card_corner_radius(rect);
    painter.rect_filled(rect, cr, CARD_IVORY);
    painter.rect_stroke(rect, cr, Stroke::new(1.1_f32, CARD_BORDER), StrokeKind::Inside);

    let col = suit_color(card.suit);
    let w = rect.width();
    let h = rect.height();

    // Top-left corner index: rank + mini suit.
    let rank_font_size = (w * 0.215).clamp(9.0, 20.0);
    let rank_font = FontId::new(rank_font_size, FontFamily::Proportional);
    let pad_x = (w * 0.08).clamp(3.0, 8.0);
    let pad_y = (h * 0.035).clamp(2.0, 6.0);
    let rank_str = card.rank_label();

    painter.text(
        pos2(rect.left() + pad_x, rect.top() + pad_y),
        Align2::LEFT_TOP,
        rank_str,
        rank_font.clone(),
        col,
    );

    // Compact horizontal suit beside rank (ideal for narrow exposed tableau strips!).
    let mini_r = (w * 0.072).clamp(3.0, 7.0);
    draw_suit(
        painter,
        pos2(
            rect.right() - pad_x - mini_r * 0.95,
            rect.top() + pad_y + rank_font_size * 0.52,
        ),
        mini_r,
        card.suit,
        col,
    );

    // Bottom-right corner rank (only visible if full card face height is shown).
    if h > w * 0.95 {
        painter.text(
            pos2(rect.right() - pad_x, rect.bottom() - pad_y),
            Align2::RIGHT_BOTTOM,
            rank_str,
            rank_font,
            col,
        );
        draw_suit_oriented(
            painter,
            pos2(
                rect.left() + pad_x + mini_r * 0.95,
                rect.bottom() - pad_y - rank_font_size * 0.52,
            ),
            mini_r,
            card.suit,
            col,
            true,
        );
    }

    // Center artwork: pips (A-10) or framed retro court badge (J/Q/K).
    let art_rect = Rect::from_min_max(
        pos2(rect.left() + w * 0.16, rect.top() + h * 0.21),
        pos2(rect.right() - w * 0.16, rect.bottom() - h * 0.21),
    );
    if art_rect.width() > 14.0 && art_rect.height() > 18.0 {
        if card.rank == 1 {
            draw_ace_emblem(painter, art_rect, card.suit, col);
        } else if card.rank <= 10 {
            draw_pip_layout(painter, art_rect, card.rank, card.suit, col);
        } else {
            draw_court_badge(painter, art_rect, card, col);
        }
    }

    if let Some(hl) = highlight {
        draw_glow_outline(painter, rect, hl);
    }
}

fn draw_ace_emblem(painter: &Painter, art: Rect, suit: Suit, color: Color32) {
    let r = (art.width().min(art.height()) * 0.36).clamp(8.0, 26.0);
    if suit == Suit::Spades {
        // Ornate classic Ace of Spades ring accent.
        painter.circle_stroke(
            art.center(),
            r * 1.24,
            Stroke::new(1.2_f32, Color32::from_rgb(0xB8, 0x97, 0x3D)),
        );
        painter.circle_stroke(
            art.center(),
            r * 1.12,
            Stroke::new(0.8_f32, Color32::from_rgb(0x22, 0x26, 0x2E)),
        );
    }
    draw_suit(painter, art.center(), r, suit, color);
}

fn draw_pip_layout(painter: &Painter, art: Rect, rank: u8, suit: Suit, color: Color32) {
    let r = (art.width() * 0.165).clamp(3.2, 9.5);
    let lx = 0.20;
    let cx = 0.50;
    let rx = 0.80;

    // Each entry: (nx, ny, upside_down)
    let pips: &[(f32, f32, bool)] = match rank {
        2 => &[(cx, 0.14, false), (cx, 0.86, true)],
        3 => &[(cx, 0.12, false), (cx, 0.50, false), (cx, 0.88, true)],
        4 => &[
            (lx, 0.14, false),
            (rx, 0.14, false),
            (lx, 0.86, true),
            (rx, 0.86, true),
        ],
        5 => &[
            (lx, 0.14, false),
            (rx, 0.14, false),
            (cx, 0.50, false),
            (lx, 0.86, true),
            (rx, 0.86, true),
        ],
        6 => &[
            (lx, 0.13, false),
            (rx, 0.13, false),
            (lx, 0.50, false),
            (rx, 0.50, false),
            (lx, 0.87, true),
            (rx, 0.87, true),
        ],
        7 => &[
            (lx, 0.13, false),
            (rx, 0.13, false),
            (cx, 0.31, false),
            (lx, 0.50, false),
            (rx, 0.50, false),
            (lx, 0.87, true),
            (rx, 0.87, true),
        ],
        8 => &[
            (lx, 0.12, false),
            (rx, 0.12, false),
            (cx, 0.31, false),
            (lx, 0.50, false),
            (rx, 0.50, false),
            (cx, 0.69, true),
            (lx, 0.88, true),
            (rx, 0.88, true),
        ],
        9 => &[
            (lx, 0.11, false),
            (rx, 0.11, false),
            (lx, 0.37, false),
            (rx, 0.37, false),
            (cx, 0.50, false),
            (lx, 0.63, true),
            (rx, 0.63, true),
            (lx, 0.89, true),
            (rx, 0.89, true),
        ],
        10 => &[
            (lx, 0.11, false),
            (rx, 0.11, false),
            (cx, 0.25, false),
            (lx, 0.37, false),
            (rx, 0.37, false),
            (lx, 0.63, true),
            (rx, 0.63, true),
            (cx, 0.75, true),
            (lx, 0.89, true),
            (rx, 0.89, true),
        ],
        _ => &[],
    };

    for &(nx, ny, flip) in pips {
        let p = pos2(art.left() + art.width() * nx, art.top() + art.height() * ny);
        draw_suit_oriented(painter, p, r, suit, color, flip);
    }
}

/// Decorative retro-framed court card emblem (J/Q/K) with crown, tiara, or knight crest.
fn draw_court_badge(painter: &Painter, art: Rect, card: Card, suit_col: Color32) {
    let gold = Color32::from_rgb(0xD4, 0xA0, 0x20);
    let royal_blue = Color32::from_rgb(0x1E, 0x3F, 0x7A);
    let cream_bg = if card.is_red() {
        Color32::from_rgb(0xFC, 0xF1, 0xE6)
    } else {
        Color32::from_rgb(0xEC, 0xF0, 0xF6)
    };
    let accent = if card.is_red() { CARD_RED } else { royal_blue };

    painter.rect_filled(art, CornerRadius::same(3), cream_bg);
    painter.rect_stroke(art, CornerRadius::same(3), Stroke::new(1.3_f32, gold), StrokeKind::Inside);
    painter.rect_stroke(
        art.shrink(2.5),
        CornerRadius::same(2),
        Stroke::new(0.8_f32, accent),
        StrokeKind::Inside,
    );

    let inner = art.shrink(5.0);
    if inner.width() < 8.0 || inner.height() < 12.0 {
        return;
    }

    // Subtle heraldic diagonal band across the portrait frame.
    let band_col = Color32::from_rgba_premultiplied(accent.r() / 5, accent.g() / 5, accent.b() / 5, 36);
    painter.line_segment(
        [pos2(inner.left(), inner.bottom()), pos2(inner.right(), inner.top())],
        Stroke::new((inner.width() * 0.24).clamp(4.0, 14.0), band_col),
    );

    let c = inner.center();
    let emblem_w = inner.width() * 0.66;
    let crown_y = inner.top() + inner.height() * 0.27;

    match card.rank {
        13 => {
            // King: bold 3-point royal crown + gold orb + gem pips.
            let base_y = crown_y + inner.height() * 0.12;
            let hw = emblem_w * 0.50;
            let h = inner.height() * 0.22;
            painter.rect_filled(
                Rect::from_min_max(pos2(c.x - hw, base_y - h * 0.28), pos2(c.x + hw, base_y)),
                CornerRadius::same(1),
                gold,
            );
            let left_spike = vec![
                pos2(c.x - hw, base_y - h * 0.25),
                pos2(c.x - hw * 0.92, base_y - h * 0.95),
                pos2(c.x - hw * 0.30, base_y - h * 0.25),
            ];
            let mid_spike = vec![
                pos2(c.x - hw * 0.42, base_y - h * 0.25),
                pos2(c.x, base_y - h * 1.18),
                pos2(c.x + hw * 0.42, base_y - h * 0.25),
            ];
            let right_spike = vec![
                pos2(c.x + hw * 0.30, base_y - h * 0.25),
                pos2(c.x + hw * 0.92, base_y - h * 0.95),
                pos2(c.x + hw, base_y - h * 0.25),
            ];
            painter.add(Shape::convex_polygon(left_spike, gold, Stroke::new(0.7_f32, CARD_BLACK)));
            painter.add(Shape::convex_polygon(right_spike, gold, Stroke::new(0.7_f32, CARD_BLACK)));
            painter.add(Shape::convex_polygon(mid_spike, gold, Stroke::new(0.7_f32, CARD_BLACK)));
            painter.circle_filled(pos2(c.x, base_y - h * 1.18), (hw * 0.12).clamp(1.8, 3.8), suit_col);
        }
        12 => {
            // Queen: curved royal tiara with central jewel.
            let base_y = crown_y + inner.height() * 0.11;
            let hw = emblem_w * 0.46;
            let h = inner.height() * 0.18;
            let tiara = vec![
                pos2(c.x - hw, base_y),
                pos2(c.x - hw * 0.62, base_y - h * 0.72),
                pos2(c.x, base_y - h * 1.05),
                pos2(c.x + hw * 0.62, base_y - h * 0.72),
                pos2(c.x + hw, base_y),
            ];
            painter.add(Shape::convex_polygon(tiara, gold, Stroke::new(0.7_f32, accent)));
            painter.circle_filled(pos2(c.x, base_y - h * 0.42), (hw * 0.16).clamp(2.0, 4.5), suit_col);
            painter.circle_filled(
                pos2(c.x - hw * 0.48, base_y - h * 0.26),
                (hw * 0.09).clamp(1.2, 2.6),
                accent,
            );
            painter.circle_filled(
                pos2(c.x + hw * 0.48, base_y - h * 0.26),
                (hw * 0.09).clamp(1.2, 2.6),
                accent,
            );
        }
        _ => {
            // Jack: symmetric heraldic knight crest shield with gold trim & diamond jewel.
            let top_y = crown_y - inner.height() * 0.08;
            let mid_y = crown_y + inner.height() * 0.06;
            let bot_y = crown_y + inner.height() * 0.16;
            let hw = emblem_w * 0.34;
            let shield = vec![
                pos2(c.x - hw, top_y),
                pos2(c.x + hw, top_y),
                pos2(c.x + hw, mid_y),
                pos2(c.x, bot_y),
                pos2(c.x - hw, mid_y),
            ];
            painter.add(Shape::convex_polygon(shield, accent, Stroke::new(1.2_f32, gold)));
            let dr = (hw * 0.44).clamp(2.5, 6.0);
            let cy_jewel = (top_y + bot_y) * 0.48;
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(c.x, cy_jewel - dr),
                    pos2(c.x + dr * 0.8, cy_jewel),
                    pos2(c.x, cy_jewel + dr),
                    pos2(c.x - dr * 0.8, cy_jewel),
                ],
                gold,
                Stroke::NONE,
            ));
        }
    }

    // Center bold rank letter + flanking mini suits.
    let letter_size = (inner.width() * 0.52).clamp(11.0, 28.0);
    painter.text(
        pos2(c.x, c.y + inner.height() * 0.09),
        Align2::CENTER_CENTER,
        card.rank_label(),
        FontId::new(letter_size, FontFamily::Proportional),
        accent,
    );

    let sr = (inner.width() * 0.16).clamp(3.0, 8.0);
    draw_suit(
        painter,
        pos2(inner.left() + sr * 1.15, inner.bottom() - sr * 1.25),
        sr,
        card.suit,
        suit_col,
    );
    draw_suit_oriented(
        painter,
        pos2(inner.right() - sr * 1.15, inner.top() + sr * 1.25),
        sr,
        card.suit,
        suit_col,
        true,
    );
}

/// Draw one of 6 classic procedural card back patterns.
pub fn draw_card_back(painter: &Painter, rect: Rect, back: CardBack, draw_shadow: bool) {
    if rect.width() < 8.0 || rect.height() < 8.0 {
        return;
    }
    if draw_shadow {
        draw_card_shadow(painter, rect, vec2(2.0, 2.5));
    }

    let cr = card_corner_radius(rect);
    painter.rect_filled(rect, cr, CARD_IVORY);
    painter.rect_stroke(rect, cr, Stroke::new(1.1_f32, CARD_BORDER), StrokeKind::Inside);

    let margin = (rect.width() * 0.075).clamp(3.0, 7.0);
    let inner = rect.shrink(margin);
    if inner.width() < 4.0 || inner.height() < 4.0 {
        return;
    }
    let inner_cr = CornerRadius::same((cr.nw as f32 * 0.65).clamp(2.0, 5.0) as u8);
    let cp = painter.with_clip_rect(inner);

    match back {
        CardBack::NavyCrosshatch => {
            let base = Color32::from_rgb(0x16, 0x3A, 0x70);
            let lattice = Color32::from_rgb(0xE8, 0xEE, 0xF8);
            let accent = Color32::from_rgb(0x4E, 0x82, 0xC8);
            cp.rect_filled(inner, inner_cr, base);
            let step = (inner.width() * 0.16).clamp(6.0, 12.0);
            let span = inner.width() + inner.height();
            let mut d = -span;
            while d < span {
                cp.line_segment(
                    [pos2(inner.left() + d, inner.top()), pos2(inner.left() + d - inner.height(), inner.bottom())],
                    Stroke::new(1.0_f32, lattice),
                );
                cp.line_segment(
                    [pos2(inner.left() + d, inner.top()), pos2(inner.left() + d + inner.height(), inner.bottom())],
                    Stroke::new(1.0_f32, accent),
                );
                d += step;
            }
            cp.rect_stroke(inner, inner_cr, Stroke::new(1.5_f32, Color32::WHITE), StrokeKind::Inside);
            cp.rect_stroke(inner.shrink(2.5), inner_cr, Stroke::new(1.0_f32, accent), StrokeKind::Inside);
        }
        CardBack::OctoKingCrown => {
            let base = Color32::from_rgb(0x3B, 0x1D, 0x6B);
            let mid = Color32::from_rgb(0x5B, 0x2F, 0x99);
            let gold = Color32::from_rgb(0xF0, 0xC2, 0x43);
            let cream = Color32::from_rgb(0xF6, 0xE7, 0xFF);
            cp.rect_filled(inner, inner_cr, base);

            // Subtle diamond weave background.
            let step = (inner.width() * 0.22).clamp(8.0, 16.0);
            let mut d = -(inner.width() + inner.height());
            while d < inner.width() + inner.height() {
                cp.line_segment(
                    [pos2(inner.left() + d, inner.top()), pos2(inner.left() + d + inner.height(), inner.bottom())],
                    Stroke::new(1.0_f32, mid),
                );
                cp.line_segment(
                    [pos2(inner.left() + d, inner.top()), pos2(inner.left() + d - inner.height(), inner.bottom())],
                    Stroke::new(1.0_f32, mid),
                );
                d += step;
            }

            cp.rect_stroke(inner, inner_cr, Stroke::new(1.8_f32, gold), StrokeKind::Inside);
            cp.rect_stroke(inner.shrink(3.0), inner_cr, Stroke::new(0.8_f32, cream), StrokeKind::Inside);

            // Central golden medallion with stylized OctoKing crown & tentacles.
            let c = inner.center();
            let mr = (inner.width() * 0.31).clamp(7.0, 24.0);
            cp.circle_filled(c, mr, Color32::from_rgb(0x2B, 0x12, 0x52));
            cp.circle_stroke(c, mr, Stroke::new(1.6_f32, gold));
            if mr > 10.0 {
                // Crown (convex base + 3 spikes).
                let cw = mr * 0.62;
                let cy = c.y - mr * 0.16;
                let ch = mr * 0.36;
                cp.rect_filled(
                    Rect::from_min_max(pos2(c.x - cw, cy - ch * 0.32), pos2(c.x + cw, cy)),
                    CornerRadius::ZERO,
                    gold,
                );
                cp.add(Shape::convex_polygon(
                    vec![
                        pos2(c.x - cw, cy - ch * 0.30),
                        pos2(c.x - cw * 0.85, cy - ch * 1.05),
                        pos2(c.x - cw * 0.28, cy - ch * 0.30),
                    ],
                    gold,
                    Stroke::NONE,
                ));
                cp.add(Shape::convex_polygon(
                    vec![
                        pos2(c.x - cw * 0.38, cy - ch * 0.30),
                        pos2(c.x, cy - ch * 1.25),
                        pos2(c.x + cw * 0.38, cy - ch * 0.30),
                    ],
                    gold,
                    Stroke::NONE,
                ));
                cp.add(Shape::convex_polygon(
                    vec![
                        pos2(c.x + cw * 0.28, cy - ch * 0.30),
                        pos2(c.x + cw * 0.85, cy - ch * 1.05),
                        pos2(c.x + cw, cy - ch * 0.30),
                    ],
                    gold,
                    Stroke::NONE,
                ));

                // Friendly stylized octopus silhouette below the crown.
                let oc = pos2(c.x, c.y + mr * 0.16);
                let head_r = mr * 0.32;
                cp.circle_filled(oc, head_r, cream);
                for t in -2..=2 {
                    let tx = oc.x + t as f32 * head_r * 0.45;
                    cp.line_segment(
                        [pos2(tx, oc.y + head_r * 0.55), pos2(tx + t as f32 * 2.0, oc.y + head_r * 1.45)],
                        Stroke::new((mr * 0.08).clamp(1.2, 2.6), cream),
                    );
                }
                cp.circle_filled(pos2(oc.x - head_r * 0.34, oc.y - head_r * 0.05), (head_r * 0.20).max(1.1), base);
                cp.circle_filled(pos2(oc.x + head_r * 0.34, oc.y - head_r * 0.05), (head_r * 0.20).max(1.1), base);
            }
        }
        CardBack::EmeraldDiamond => {
            let base = Color32::from_rgb(0x0D, 0x5E, 0x42);
            let light = Color32::from_rgb(0x1E, 0x8F, 0x62);
            let cream = Color32::from_rgb(0xE7, 0xF5, 0xDD);
            cp.rect_filled(inner, inner_cr, base);

            let cell = (inner.width() * 0.24).clamp(9.0, 18.0);
            let rows = ((inner.height() / cell).ceil() as i32) + 1;
            let cols = ((inner.width() / cell).ceil() as i32) + 1;
            for r in 0..rows {
                for c in 0..cols {
                    let cx = inner.left() + c as f32 * cell + if r % 2 == 0 { 0.0 } else { cell * 0.5 };
                    let cy = inner.top() + r as f32 * cell * 0.72;
                    let d = cell * 0.42;
                    let pts = vec![
                        pos2(cx, cy - d),
                        pos2(cx + d * 0.85, cy),
                        pos2(cx, cy + d),
                        pos2(cx - d * 0.85, cy),
                    ];
                    let fill = if (r + c) % 2 == 0 { light } else { cream };
                    cp.add(Shape::convex_polygon(pts, fill, Stroke::NONE));
                }
            }
            cp.rect_stroke(inner, inner_cr, Stroke::new(1.8_f32, cream), StrokeKind::Inside);
        }
        CardBack::CrimsonCheck => {
            let base = Color32::from_rgb(0x8C, 0x16, 0x1F);
            let light = Color32::from_rgb(0xB8, 0x26, 0x30);
            let gold = Color32::from_rgb(0xEB, 0xC1, 0x5E);
            cp.rect_filled(inner, inner_cr, base);

            let sq = (inner.width() * 0.16).clamp(6.0, 12.0);
            let cols = (inner.width() / sq).ceil() as i32;
            let rows = (inner.height() / sq).ceil() as i32;
            for r in 0..rows {
                for c in 0..cols {
                    if (r + c) % 2 == 0 {
                        let cell = Rect::from_min_size(
                            pos2(inner.left() + c as f32 * sq, inner.top() + r as f32 * sq),
                            vec2(sq, sq),
                        );
                        cp.rect_filled(cell, CornerRadius::ZERO, light);
                    }
                }
            }
            cp.rect_stroke(inner, inner_cr, Stroke::new(1.8_f32, gold), StrokeKind::Inside);
            cp.rect_stroke(inner.shrink(3.0), inner_cr, Stroke::new(1.0_f32, CARD_IVORY), StrokeKind::Inside);
            // Gold center diamond crest.
            let c = inner.center();
            let d = (inner.width() * 0.22).clamp(5.0, 18.0);
            cp.add(Shape::convex_polygon(
                vec![pos2(c.x, c.y - d), pos2(c.x + d * 0.72, c.y), pos2(c.x, c.y + d), pos2(c.x - d * 0.72, c.y)],
                gold,
                Stroke::new(1.0_f32, base),
            ));
        }
        CardBack::GoldenSunburst => {
            let navy = Color32::from_rgb(0x1E, 0x2B, 0x4A);
            let gold = Color32::from_rgb(0xF2, 0xBC, 0x3D);
            let amber = Color32::from_rgb(0xC9, 0x7A, 0x16);
            cp.rect_filled(inner, inner_cr, navy);

            let c = inner.center();
            let radius = inner.width().hypot(inner.height()) * 0.65;
            let rays = 16;
            for i in 0..rays {
                if i % 2 == 0 {
                    let a0 = (i as f32 / rays as f32) * std::f32::consts::TAU;
                    let a1 = ((i + 1) as f32 / rays as f32) * std::f32::consts::TAU;
                    let pts = vec![
                        c,
                        pos2(c.x + a0.cos() * radius, c.y + a0.sin() * radius),
                        pos2(c.x + a1.cos() * radius, c.y + a1.sin() * radius),
                    ];
                    cp.add(Shape::convex_polygon(pts, amber, Stroke::NONE));
                }
            }
            let mr = (inner.width() * 0.26).clamp(6.0, 20.0);
            cp.circle_filled(c, mr, gold);
            cp.circle_stroke(c, mr, Stroke::new(1.6_f32, CARD_IVORY));
            cp.circle_filled(c, mr * 0.45, navy);
            cp.rect_stroke(inner, inner_cr, Stroke::new(1.8_f32, gold), StrokeKind::Inside);
        }
        CardBack::TealWave => {
            let deep = Color32::from_rgb(0x00, 0x58, 0x62);
            let teal = Color32::from_rgb(0x00, 0x8B, 0x8B);
            let foam = Color32::from_rgb(0x9C, 0xEE, 0xEA);
            cp.rect_filled(inner, inner_cr, deep);

            let wave_gap = (inner.height() * 0.11).clamp(6.0, 12.0);
            let amp = (wave_gap * 0.38).clamp(2.0, 4.5);
            let mut y = inner.top() + 2.0;
            let mut idx = 0;
            while y < inner.bottom() + wave_gap {
                let mut pts = Vec::new();
                let steps = 16;
                let phase = if idx % 2 == 0 { 0.0 } else { std::f32::consts::PI };
                for s in 0..=steps {
                    let t = s as f32 / steps as f32;
                    let px = inner.left() + t * inner.width();
                    let py = y + (t * std::f32::consts::TAU * 2.0 + phase).sin() * amp;
                    pts.push(pos2(px, py));
                }
                let col = if idx % 2 == 0 { teal } else { foam };
                cp.add(Shape::line(pts, Stroke::new(1.8_f32, col)));
                y += wave_gap;
                idx += 1;
            }
            cp.rect_stroke(inner, inner_cr, Stroke::new(1.8_f32, foam), StrokeKind::Inside);
        }
    }
}
