use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind};

use crate::canvas::Rgba;
use crate::drawing::ShapeFillMode;

/// Classic Windows 98 Paint 28-color palette (top row 14 colors, bottom row 14 colors).
pub const CLASSIC_28_COLORS: [Rgba; 28] = [
    // Row 1 (dark / rich tones)
    [0, 0, 0, 255],         // Black
    [128, 128, 128, 255],   // Dark Gray
    [128, 0, 0, 255],       // Maroon
    [128, 128, 0, 255],     // Olive
    [0, 128, 0, 255],       // Dark Green
    [0, 128, 128, 255],     // Teal
    [0, 0, 128, 255],       // Navy
    [128, 0, 128, 255],     // Purple
    [128, 128, 64, 255],    // Dark Olive
    [0, 64, 64, 255],       // Deep Teal
    [0, 128, 255, 255],     // Azure
    [0, 64, 128, 255],      // Slate Blue
    [64, 0, 255, 255],      // Indigo
    [128, 64, 0, 255],      // Brown
    // Row 2 (bright / pastel tones)
    [255, 255, 255, 255],   // White
    [192, 192, 192, 255],   // Silver
    [255, 0, 0, 255],       // Red
    [255, 255, 0, 255],     // Yellow
    [0, 255, 0, 255],       // Lime
    [0, 255, 255, 255],     // Cyan
    [0, 0, 255, 255],       // Blue
    [255, 0, 255, 255],     // Magenta
    [255, 255, 128, 255],   // Cream Yellow
    [0, 255, 128, 255],     // Spring Green
    [128, 255, 255, 255],   // Sky Cyan
    [128, 128, 255, 255],   // Periwinkle
    [255, 0, 128, 255],     // Rose
    [255, 128, 64, 255],    // Orange
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaintTool {
    Select,
    Eraser,
    FillBucket,
    Eyedropper,
    Zoom,
    Pencil,
    Brush,
    Spray,
    Text,
    Line,
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Polygon,
}

impl PaintTool {
    pub const ALL: &'static [PaintTool] = &[
        Self::Select,
        Self::Eraser,
        Self::FillBucket,
        Self::Eyedropper,
        Self::Pencil,
        Self::Brush,
        Self::Spray,
        Self::Text,
        Self::Line,
        Self::Rectangle,
        Self::RoundedRectangle,
        Self::Ellipse,
        Self::Polygon,
        Self::Zoom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Eraser => "Eraser",
            Self::FillBucket => "Fill Bucket",
            Self::Eyedropper => "Eyedropper",
            Self::Zoom => "Magnifier",
            Self::Pencil => "Pencil",
            Self::Brush => "Brush",
            Self::Spray => "Airbrush",
            Self::Text => "Text",
            Self::Line => "Line",
            Self::Rectangle => "Rectangle",
            Self::RoundedRectangle => "Rounded Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Polygon => "Polygon",
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Self::Select => "Select (Rect): drag to select, drag interior to move, Del/Ctrl+C/X/V",
            Self::Eraser => "Eraser: drag to paint secondary color",
            Self::FillBucket => "Fill Bucket: click to flood-fill contiguous region",
            Self::Eyedropper => "Color Picker: left-click sets primary, right-click sets secondary",
            Self::Zoom => "Magnifier: left-click zooms in, right-click zooms out",
            Self::Pencil => "Pencil: 1px freehand line (right-drag uses secondary color)",
            Self::Brush => "Brush: circular/square stroke (right-drag uses secondary color)",
            Self::Spray => "Airbrush: deterministic spray scatter",
            Self::Text => "Text: click canvas to place crisp 8x8 pixel text",
            Self::Line => "Line: drag to draw straight line",
            Self::Rectangle => "Rectangle: drag to draw box",
            Self::RoundedRectangle => "Rounded Rectangle: drag to draw rounded box",
            Self::Ellipse => "Ellipse: drag to draw oval/circle",
            Self::Polygon => "Polygon: click vertices, double-click or right-click to close",
        }
    }

    pub fn is_shape(self) -> bool {
        matches!(
            self,
            Self::Rectangle | Self::RoundedRectangle | Self::Ellipse | Self::Polygon
        )
    }
}

#[inline]
pub fn rgba_to_color32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// Draw a crisp '98-style pixel vector icon for each Paint tool inside `rect`.
pub fn draw_tool_icon(painter: &Painter, rect: Rect, tool: PaintTool, ink: Color32) {
    let c = rect.center();
    let r = rect.shrink(4.0);
    let s = Stroke::new(1.3_f32, ink);

    match tool {
        PaintTool::Select => {
            // Dashed selection rectangle
            let b = r.shrink(1.5);
            let segments = [
                (b.left_top(), b.right_top()),
                (b.right_top(), b.right_bottom()),
                (b.right_bottom(), b.left_bottom()),
                (b.left_bottom(), b.left_top()),
            ];
            for (p0, p1) in segments {
                let d = p1 - p0;
                for i in 0..4 {
                    if i % 2 == 0 {
                        let t0 = i as f32 / 4.0;
                        let t1 = (i + 1) as f32 / 4.0;
                        painter.line_segment([p0 + d * t0, p0 + d * t1], s);
                    }
                }
            }
        }
        PaintTool::Eraser => {
            // Classic tilted rectangular pink/white eraser block
            let top = Rect::from_min_max(
                Pos2::new(c.x - 4.0, c.y - 5.0),
                Pos2::new(c.x + 5.0, c.y + 0.5),
            );
            let bot = Rect::from_min_max(
                Pos2::new(c.x - 5.0, c.y + 0.5),
                Pos2::new(c.x + 4.0, c.y + 5.5),
            );
            painter.rect_filled(top, CornerRadius::ZERO, Color32::from_rgb(240, 175, 185));
            painter.rect_stroke(top, CornerRadius::ZERO, s, StrokeKind::Inside);
            painter.rect_filled(bot, CornerRadius::ZERO, Color32::WHITE);
            painter.rect_stroke(bot, CornerRadius::ZERO, s, StrokeKind::Inside);
        }
        PaintTool::FillBucket => {
            // Paint bucket + droplet
            let p1 = Pos2::new(c.x - 3.0, c.y - 4.0);
            let p2 = Pos2::new(c.x + 4.0, c.y - 1.0);
            let p3 = Pos2::new(c.x + 1.0, c.y + 5.0);
            let p4 = Pos2::new(c.x - 5.0, c.y + 2.0);
            painter.line_segment([p1, p2], s);
            painter.line_segment([p2, p3], s);
            painter.line_segment([p3, p4], s);
            painter.line_segment([p4, p1], s);
            // Pouring drop
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x + 5.0, c.y + 3.0), egui::vec2(2.5, 4.0)),
                CornerRadius::ZERO,
                Color32::from_rgb(0, 128, 255),
            );
        }
        PaintTool::Eyedropper => {
            // Diagonal pipette
            painter.line_segment(
                [Pos2::new(c.x - 5.0, c.y + 5.0), Pos2::new(c.x + 2.0, c.y - 2.0)],
                Stroke::new(2.0_f32, ink),
            );
            painter.circle_filled(Pos2::new(c.x + 4.0, c.y - 4.0), 2.5, ink);
        }
        PaintTool::Zoom => {
            // Magnifying glass
            let glass = Pos2::new(c.x - 1.5, c.y - 1.5);
            painter.circle_stroke(glass, 4.5, s);
            painter.line_segment(
                [Pos2::new(c.x + 1.8, c.y + 1.8), Pos2::new(c.x + 5.5, c.y + 5.5)],
                Stroke::new(2.0_f32, ink),
            );
        }
        PaintTool::Pencil => {
            // Diagonal pencil
            painter.line_segment(
                [Pos2::new(c.x - 5.0, c.y + 5.0), Pos2::new(c.x + 4.0, c.y - 4.0)],
                Stroke::new(2.2_f32, ink),
            );
            painter.circle_filled(Pos2::new(c.x + 4.5, c.y - 4.5), 1.4, Color32::from_rgb(200, 80, 80));
        }
        PaintTool::Brush => {
            // Curved brush handle + thick bristle tip
            painter.line_segment(
                [Pos2::new(c.x - 4.5, c.y + 4.5), Pos2::new(c.x + 1.5, c.y - 1.5)],
                Stroke::new(3.0_f32, ink),
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.5, c.y - 1.5), Pos2::new(c.x + 5.0, c.y - 5.0)],
                Stroke::new(1.5_f32, ink),
            );
        }
        PaintTool::Spray => {
            // Spray dots + nozzle
            let dots = [
                (-5.0, -4.0),
                (-2.0, -5.0),
                (-4.0, -1.0),
                (-1.0, -2.0),
                (-5.0, 2.0),
            ];
            for (dx, dy) in dots {
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + dx, c.y + dy), egui::vec2(1.5, 1.5)),
                    CornerRadius::ZERO,
                    ink,
                );
            }
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(c.x + 0.5, c.y - 1.0), Pos2::new(c.x + 5.5, c.y + 6.0)),
                CornerRadius::ZERO,
                ink,
            );
        }
        PaintTool::Text => {
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "A",
                egui::FontId::proportional(14.0),
                ink,
            );
        }
        PaintTool::Line => {
            painter.line_segment([r.left_bottom(), r.right_top()], Stroke::new(1.8_f32, ink));
        }
        PaintTool::Rectangle => {
            let b = r.shrink(1.5);
            painter.rect_stroke(b, CornerRadius::ZERO, s, StrokeKind::Inside);
        }
        PaintTool::RoundedRectangle => {
            let b = r.shrink(1.5);
            painter.rect_stroke(b, CornerRadius::same(3), s, StrokeKind::Inside);
        }
        PaintTool::Ellipse => {
            painter.circle_stroke(c, r.width().min(r.height()) * 0.42, s);
        }
        PaintTool::Polygon => {
            let pts = [
                Pos2::new(r.left() + 2.0, r.bottom() - 2.0),
                Pos2::new(r.left() + 2.0, r.top() + 3.0),
                Pos2::new(r.right() - 2.0, r.top() + 2.0),
                Pos2::new(r.right() - 5.0, r.center().y + 1.0),
                Pos2::new(r.right() - 2.0, r.bottom() - 2.0),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
            }
        }
    }
}

pub fn draw_fill_mode_icon(
    painter: &Painter,
    rect: Rect,
    mode: ShapeFillMode,
    stroke_color: Color32,
    fill_color: Color32,
) {
    let inner = rect.shrink2(egui::vec2(6.0, 4.0));
    if mode.has_fill() {
        let fc = if mode == ShapeFillMode::Fill {
            stroke_color
        } else {
            fill_color
        };
        painter.rect_filled(inner, CornerRadius::ZERO, fc);
    }
    if mode.has_outline() {
        painter.rect_stroke(
            inner,
            CornerRadius::ZERO,
            Stroke::new(1.5_f32, stroke_color),
            StrokeKind::Inside,
        );
    }
}
