//! Custom `egui::Painter` Staunton chess pieces and classic board themes.
//! Zero Unicode chess glyphs — every piece renders crisply on all platforms.

use cozy_chess::{Color, Piece};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BoardTheme {
    #[default]
    ClassicWalnut,
    TournamentGreen,
    RetroSlate,
    OctoKingRoyal,
}

impl BoardTheme {
    pub const ALL: [Self; 4] = [
        Self::ClassicWalnut,
        Self::TournamentGreen,
        Self::RetroSlate,
        Self::OctoKingRoyal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ClassicWalnut => "Classic Walnut",
            Self::TournamentGreen => "Tournament Green",
            Self::RetroSlate => "Retro Slate Blue",
            Self::OctoKingRoyal => "OctoKing Royal Purple",
        }
    }

    pub fn light_square(self) -> Color32 {
        match self {
            Self::ClassicWalnut => Color32::from_rgb(0xF0, 0xD9, 0xB5),
            Self::TournamentGreen => Color32::from_rgb(0xEE, 0xEE, 0xD2),
            Self::RetroSlate => Color32::from_rgb(0xDE, 0xE3, 0xE6),
            Self::OctoKingRoyal => Color32::from_rgb(0xEA, 0xE2, 0xF4),
        }
    }

    pub fn dark_square(self) -> Color32 {
        match self {
            Self::ClassicWalnut => Color32::from_rgb(0xB5, 0x88, 0x63),
            Self::TournamentGreen => Color32::from_rgb(0x76, 0x96, 0x56),
            Self::RetroSlate => Color32::from_rgb(0x8C, 0xA2, 0xAD),
            Self::OctoKingRoyal => Color32::from_rgb(0x84, 0x58, 0xB3),
        }
    }
}

/// Map normalized `(0..1, 0..1)` coordinates inside `rect`.
fn pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(rect.left() + x * rect.width(), rect.top() + y * rect.height())
}

fn fill_poly(p: &Painter, rect: Rect, pts: &[(f32, f32)], fill: Color32, stroke: Stroke) {
    let verts: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(rect, x, y)).collect();
    p.add(Shape::convex_polygon(verts, fill, stroke));
}

fn fill_bar(p: &Painter, rect: Rect, bounds: [f32; 4], fill: Color32, stroke: Stroke) {
    let [x0, y0, x1, y1] = bounds;
    let r = Rect::from_min_max(pt(rect, x0, y0), pt(rect, x1, y1));
    p.rect_filled(r, (r.height() * 0.22).min(3.0), fill);
    p.rect_stroke(r, (r.height() * 0.22).min(3.0), stroke, egui::StrokeKind::Inside);
}

/// Draw a crisp Staunton-inspired chess piece centered in `rect`.
pub fn draw_piece(painter: &Painter, rect: Rect, piece: Piece, color: Color) {
    let s = rect.width().min(rect.height());
    let sq = Rect::from_center_size(rect.center(), Vec2::splat(s));

    let (fill, outline, trim) = match color {
        Color::White => (
            Color32::from_rgb(0xFB, 0xF6, 0xE8),
            Color32::from_rgb(0x18, 0x18, 0x1C),
            Color32::from_rgb(0xD8, 0xC8, 0xAA),
        ),
        Color::Black => (
            Color32::from_rgb(0x28, 0x26, 0x30),
            Color32::from_rgb(0x0E, 0x0C, 0x12),
            Color32::from_rgb(0xC8, 0xB8, 0xE0),
        ),
    };
    let line_w = (s * 0.036).clamp(1.0, 2.6);
    let st = Stroke::new(line_w, outline);
    let tr_st = Stroke::new((line_w * 0.85).max(1.0), trim);

    // Subtle soft contact shadow beneath base
    let sh = Rect::from_center_size(
        pt(sq, 0.50, 0.89),
        Vec2::new(sq.width() * 0.64, sq.height() * 0.11),
    );
    painter.rect_filled(sh, sh.height() * 0.5, Color32::from_black_alpha(45));

    match piece {
        Piece::Pawn => {
            // Base
            fill_bar(painter, sq, [0.24, 0.77, 0.76, 0.88], fill, st);
            // Stem (trapezoid)
            fill_poly(
                painter,
                sq,
                &[(0.38, 0.44), (0.62, 0.44), (0.71, 0.78), (0.29, 0.78)],
                fill,
                st,
            );
            // Collar
            fill_bar(painter, sq, [0.34, 0.40, 0.66, 0.48], fill, st);
            // Head
            painter.circle_filled(pt(sq, 0.50, 0.29), s * 0.145, fill);
            painter.circle_stroke(pt(sq, 0.50, 0.29), s * 0.145, st);
            // Specular dot
            if color == Color::Black {
                painter.circle_filled(pt(sq, 0.45, 0.24), s * 0.04, Color32::from_white_alpha(65));
            }
        }
        Piece::Rook => {
            // Base
            fill_bar(painter, sq, [0.20, 0.77, 0.80, 0.88], fill, st);
            // Body
            fill_poly(
                painter,
                sq,
                &[(0.30, 0.34), (0.70, 0.34), (0.73, 0.78), (0.27, 0.78)],
                fill,
                st,
            );
            // Top battlement platform
            fill_bar(painter, sq, [0.22, 0.26, 0.78, 0.36], fill, st);
            // 3 crenellations
            fill_bar(painter, sq, [0.22, 0.14, 0.36, 0.28], fill, st);
            fill_bar(painter, sq, [0.43, 0.14, 0.57, 0.28], fill, st);
            fill_bar(painter, sq, [0.64, 0.14, 0.78, 0.28], fill, st);
            // Masonry detail line
            painter.line_segment([pt(sq, 0.32, 0.48), pt(sq, 0.68, 0.48)], tr_st);
            painter.line_segment([pt(sq, 0.31, 0.66), pt(sq, 0.69, 0.66)], tr_st);
        }
        Piece::Knight => {
            // Base
            fill_bar(painter, sq, [0.20, 0.77, 0.80, 0.88], fill, st);
            // Neck & chest body (convex lower block)
            fill_poly(
                painter,
                sq,
                &[(0.32, 0.48), (0.64, 0.32), (0.74, 0.78), (0.27, 0.78)],
                fill,
                st,
            );
            // Upper head + ear crest
            fill_poly(
                painter,
                sq,
                &[(0.42, 0.16), (0.64, 0.22), (0.66, 0.42), (0.25, 0.44)],
                fill,
                st,
            );
            // Snout
            fill_poly(
                painter,
                sq,
                &[(0.22, 0.39), (0.44, 0.34), (0.42, 0.52), (0.21, 0.50)],
                fill,
                st,
            );
            // Ear tip
            fill_poly(
                painter,
                sq,
                &[(0.45, 0.10), (0.55, 0.22), (0.41, 0.24)],
                fill,
                st,
            );
            // Mane accent ridges
            painter.line_segment([pt(sq, 0.60, 0.25), pt(sq, 0.72, 0.72)], tr_st);
            // Eye
            let eye_c = if color == Color::White {
                outline
            } else {
                Color32::from_rgb(0xEE, 0xEA, 0xF8)
            };
            painter.circle_filled(pt(sq, 0.39, 0.33), s * 0.032, eye_c);
        }
        Piece::Bishop => {
            // Base
            fill_bar(painter, sq, [0.21, 0.77, 0.79, 0.88], fill, st);
            // Body
            fill_poly(
                painter,
                sq,
                &[(0.36, 0.44), (0.64, 0.44), (0.72, 0.78), (0.28, 0.78)],
                fill,
                st,
            );
            // Collar
            fill_bar(painter, sq, [0.31, 0.41, 0.69, 0.48], fill, st);
            // Mitre dome (lower rounded + pointed crown)
            painter.circle_filled(pt(sq, 0.50, 0.32), s * 0.145, fill);
            painter.circle_stroke(pt(sq, 0.50, 0.32), s * 0.145, st);
            fill_poly(
                painter,
                sq,
                &[(0.50, 0.14), (0.63, 0.29), (0.37, 0.29)],
                fill,
                st,
            );
            // Finial orb
            painter.circle_filled(pt(sq, 0.50, 0.12), s * 0.048, fill);
            painter.circle_stroke(pt(sq, 0.50, 0.12), s * 0.048, st);
            // Diagonal mitre slash
            painter.line_segment([pt(sq, 0.44, 0.35), pt(sq, 0.57, 0.24)], Stroke::new(line_w * 0.9, if color == Color::White { outline } else { trim }));
        }
        Piece::Queen => {
            // Base
            fill_bar(painter, sq, [0.19, 0.77, 0.81, 0.88], fill, st);
            // Lower torso
            fill_poly(
                painter,
                sq,
                &[(0.28, 0.42), (0.72, 0.42), (0.75, 0.78), (0.25, 0.78)],
                fill,
                st,
            );
            // Crown points (5 convex spikes)
            for &(tip_x, tip_y, base_l, base_r) in &[
                (0.18_f32, 0.22_f32, 0.24_f32, 0.36_f32),
                (0.34, 0.16, 0.31, 0.46),
                (0.50, 0.13, 0.42, 0.58),
                (0.66, 0.16, 0.54, 0.69),
                (0.82, 0.22, 0.64, 0.76),
            ] {
                fill_poly(
                    painter,
                    sq,
                    &[(tip_x, tip_y), (base_r, 0.45), (base_l, 0.45)],
                    fill,
                    st,
                );
                painter.circle_filled(pt(sq, tip_x, tip_y), s * 0.036, fill);
                painter.circle_stroke(pt(sq, tip_x, tip_y), s * 0.036, st);
            }
            // Waistband
            fill_bar(painter, sq, [0.26, 0.44, 0.74, 0.52], fill, st);
            // Gold jewel band
            painter.circle_filled(pt(sq, 0.50, 0.48), s * 0.032, Color32::from_rgb(0xF5, 0xC8, 0x2A));
            painter.line_segment([pt(sq, 0.28, 0.69), pt(sq, 0.72, 0.69)], tr_st);
        }
        Piece::King => {
            // Base
            fill_bar(painter, sq, [0.19, 0.77, 0.81, 0.88], fill, st);
            // Body
            fill_poly(
                painter,
                sq,
                &[(0.28, 0.44), (0.72, 0.44), (0.75, 0.78), (0.25, 0.78)],
                fill,
                st,
            );
            // Crown arches
            painter.circle_filled(pt(sq, 0.34, 0.36), s * 0.14, fill);
            painter.circle_stroke(pt(sq, 0.34, 0.36), s * 0.14, st);
            painter.circle_filled(pt(sq, 0.66, 0.36), s * 0.14, fill);
            painter.circle_stroke(pt(sq, 0.66, 0.36), s * 0.14, st);
            // Fill central join cleanly
            fill_bar(painter, sq, [0.30, 0.30, 0.70, 0.50], fill, Stroke::NONE);
            // Band
            fill_bar(painter, sq, [0.25, 0.44, 0.75, 0.53], fill, st);
            // Royal cross on top
            fill_bar(painter, sq, [0.46, 0.08, 0.54, 0.27], fill, st);
            fill_bar(painter, sq, [0.38, 0.13, 0.62, 0.21], fill, st);
            // Collar accent
            painter.circle_filled(pt(sq, 0.50, 0.485), s * 0.032, Color32::from_rgb(0xF5, 0xC8, 0x2A));
            painter.line_segment([pt(sq, 0.28, 0.69), pt(sq, 0.72, 0.69)], tr_st);
        }
    }
}
