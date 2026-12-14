use crate::canvas::{PixelCanvas, Rgba};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushShape {
    Circle,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeFillMode {
    Outline,
    Fill,
    OutlineAndFill,
}

impl ShapeFillMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Outline => "Outline",
            Self::Fill => "Fill",
            Self::OutlineAndFill => "Outline + Fill",
        }
    }

    pub fn has_fill(self) -> bool {
        matches!(self, Self::Fill | Self::OutlineAndFill)
    }

    pub fn has_outline(self) -> bool {
        matches!(self, Self::Outline | Self::OutlineAndFill)
    }
}

/// Classic 1-pixel integer Bresenham line algorithm.
pub fn draw_bresenham_line(
    canvas: &mut PixelCanvas,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    color: Rgba,
) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;

    loop {
        canvas.set_pixel(x0, y0, color);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            if x0 == x1 {
                break;
            }
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            if y0 == y1 {
                break;
            }
            err += dx;
            y0 += sy;
        }
    }
}

pub fn draw_brush_stamp(
    canvas: &mut PixelCanvas,
    cx: i32,
    cy: i32,
    size: u32,
    shape: BrushShape,
    color: Rgba,
) {
    let size = size.clamp(1, 48);
    if size == 1 {
        canvas.set_pixel(cx, cy, color);
        return;
    }

    let s = size as i32;
    let min_off = -(s / 2);
    let max_off = min_off + s - 1;

    match shape {
        BrushShape::Square => {
            canvas.fill_rect(cx + min_off, cy + min_off, s, s, color);
        }
        BrushShape::Circle => {
            let center_shift = if s % 2 == 0 { 0.5_f32 } else { 0.0_f32 };
            let radius = (s as f32 - 0.3) * 0.5;
            let r2 = radius * radius;
            for dy in min_off..=max_off {
                let fy = dy as f32 + center_shift;
                for dx in min_off..=max_off {
                    let fx = dx as f32 + center_shift;
                    if fx * fx + fy * fy <= r2 {
                        canvas.set_pixel(cx + dx, cy + dy, color);
                    }
                }
            }
        }
    }
}

pub fn draw_brush_stroke(
    canvas: &mut PixelCanvas,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    size: u32,
    shape: BrushShape,
    color: Rgba,
) {
    if size <= 1 {
        draw_bresenham_line(canvas, x0, y0, x1, y1, color);
        return;
    }
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;

    loop {
        draw_brush_stamp(canvas, x0, y0, size, shape, color);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            if x0 == x1 {
                break;
            }
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            if y0 == y1 {
                break;
            }
            err += dx;
            y0 += sy;
        }
    }
}

#[inline]
fn color_within_tolerance(a: Rgba, b: Rgba, tolerance: u8) -> bool {
    if tolerance == 0 {
        return a == b;
    }
    let tol = tolerance as i16;
    (a[0] as i16 - b[0] as i16).abs() <= tol
        && (a[1] as i16 - b[1] as i16).abs() <= tol
        && (a[2] as i16 - b[2] as i16).abs() <= tol
        && (a[3] as i16 - b[3] as i16).abs() <= tol
}

/// Non-recursive scanline flood fill safe on large regions and arbitrary tolerances.
/// Returns the number of pixels filled.
pub fn flood_fill_scanline(
    canvas: &mut PixelCanvas,
    start_x: i32,
    start_y: i32,
    fill_color: Rgba,
    tolerance: u8,
) -> usize {
    let Some(target_color) = canvas.get_pixel(start_x, start_y) else {
        return 0;
    };
    if tolerance == 0 && target_color == fill_color {
        return 0;
    }

    let w = canvas.width as i32;
    let h = canvas.height as i32;
    let mut visited = vec![false; (canvas.width as usize) * (canvas.height as usize)];
    let mut stack = Vec::with_capacity(256);
    stack.push((start_x, start_y));
    let mut filled = 0usize;

    let matches = |c: &PixelCanvas, vis: &[bool], x: i32, y: i32| -> bool {
        if x < 0 || x >= w || y < 0 || y >= h {
            return false;
        }
        let idx = (y as usize) * (w as usize) + (x as usize);
        if vis[idx] {
            return false;
        }
        let px = c.get_pixel(x, y).unwrap_or([0, 0, 0, 0]);
        color_within_tolerance(px, target_color, tolerance)
    };

    while let Some((sx, sy)) = stack.pop() {
        if !matches(canvas, &visited, sx, sy) {
            continue;
        }
        let mut lx = sx;
        while lx > 0 && matches(canvas, &visited, lx - 1, sy) {
            lx -= 1;
        }
        let mut rx = sx;
        while rx + 1 < w && matches(canvas, &visited, rx + 1, sy) {
            rx += 1;
        }

        let mut span_above = false;
        let mut span_below = false;
        for x in lx..=rx {
            let idx = (sy as usize) * (w as usize) + (x as usize);
            visited[idx] = true;
            canvas.set_pixel(x, sy, fill_color);
            filled += 1;

            if sy > 0 {
                let up_match = matches(canvas, &visited, x, sy - 1);
                if !span_above && up_match {
                    stack.push((x, sy - 1));
                    span_above = true;
                } else if span_above && !up_match {
                    span_above = false;
                }
            }

            if sy + 1 < h {
                let down_match = matches(canvas, &visited, x, sy + 1);
                if !span_below && down_match {
                    stack.push((x, sy + 1));
                    span_below = true;
                } else if span_below && !down_match {
                    span_below = false;
                }
            }
        }
    }

    filled
}

#[inline]
pub fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

/// Deterministic PRNG airbrush scatter within a circular radius.
pub fn spray_scatter(
    canvas: &mut PixelCanvas,
    cx: i32,
    cy: i32,
    radius: u32,
    dots: usize,
    rng_state: &mut u64,
    color: Rgba,
) {
    let r = radius.clamp(1, 48) as i32;
    let r2 = r * r;
    let span = (r * 2 + 1) as u64;
    let mut placed = 0usize;
    let mut attempts = 0usize;
    let max_attempts = dots.saturating_mul(6).max(16);

    while placed < dots && attempts < max_attempts {
        attempts += 1;
        let rx = (xorshift64(rng_state) % span) as i32 - r;
        let ry = (xorshift64(rng_state) % span) as i32 - r;
        if rx * rx + ry * ry <= r2 {
            canvas.set_pixel(cx + rx, cy + ry, color);
            placed += 1;
        }
    }
}

pub fn draw_rectangle(
    canvas: &mut PixelCanvas,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    stroke_width: u32,
    mode: ShapeFillMode,
    stroke_color: Rgba,
    fill_color: Rgba,
) {
    let min_x = x0.min(x1);
    let max_x = x0.max(x1);
    let min_y = y0.min(y1);
    let max_y = y0.max(y1);
    let w = max_x - min_x + 1;
    let h = max_y - min_y + 1;

    if mode.has_fill() {
        let color = if mode == ShapeFillMode::Fill {
            stroke_color
        } else {
            fill_color
        };
        canvas.fill_rect(min_x, min_y, w, h, color);
    }

    if mode.has_outline() {
        let sw = stroke_width.clamp(1, 24);
        if sw == 1 {
            draw_bresenham_line(canvas, min_x, min_y, max_x, min_y, stroke_color);
            draw_bresenham_line(canvas, min_x, max_y, max_x, max_y, stroke_color);
            draw_bresenham_line(canvas, min_x, min_y, min_x, max_y, stroke_color);
            draw_bresenham_line(canvas, max_x, min_y, max_x, max_y, stroke_color);
        } else {
            draw_brush_stroke(canvas, min_x, min_y, max_x, min_y, sw, BrushShape::Square, stroke_color);
            draw_brush_stroke(canvas, min_x, max_y, max_x, max_y, sw, BrushShape::Square, stroke_color);
            draw_brush_stroke(canvas, min_x, min_y, min_x, max_y, sw, BrushShape::Square, stroke_color);
            draw_brush_stroke(canvas, max_x, min_y, max_x, max_y, sw, BrushShape::Square, stroke_color);
        }
    }
}

pub fn draw_rounded_rectangle(
    canvas: &mut PixelCanvas,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    stroke_width: u32,
    mode: ShapeFillMode,
    stroke_color: Rgba,
    fill_color: Rgba,
) {
    let min_x = x0.min(x1);
    let max_x = x0.max(x1);
    let min_y = y0.min(y1);
    let max_y = y0.max(y1);
    let w = max_x - min_x + 1;
    let h = max_y - min_y + 1;

    if w <= 4 || h <= 4 {
        draw_rectangle(canvas, min_x, min_y, max_x, max_y, stroke_width, mode, stroke_color, fill_color);
        return;
    }

    let r = (w.min(h) / 5).clamp(2, 24) as f32;
    let r2 = r * r;

    let inside_rounded = |px: i32, py: i32| -> bool {
        let cx_left = min_x as f32 + r;
        let cx_right = max_x as f32 - r;
        let cy_top = min_y as f32 + r;
        let cy_bot = max_y as f32 - r;
        let fx = px as f32;
        let fy = py as f32;
        let dx = if fx < cx_left {
            cx_left - fx
        } else if fx > cx_right {
            fx - cx_right
        } else {
            0.0
        };
        let dy = if fy < cy_top {
            cy_top - fy
        } else if fy > cy_bot {
            fy - cy_bot
        } else {
            0.0
        };
        dx * dx + dy * dy <= r2 + 0.35
    };

    if mode.has_fill() {
        let color = if mode == ShapeFillMode::Fill {
            stroke_color
        } else {
            fill_color
        };
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                if inside_rounded(px, py) {
                    canvas.set_pixel(px, py, color);
                }
            }
        }
    }

    if mode.has_outline() {
        let sw = stroke_width.clamp(1, 24);
        let ir = r.round() as i32;
        // Straight edges
        draw_brush_stroke(
            canvas,
            min_x + ir,
            min_y,
            max_x - ir,
            min_y,
            sw,
            BrushShape::Circle,
            stroke_color,
        );
        draw_brush_stroke(
            canvas,
            min_x + ir,
            max_y,
            max_x - ir,
            max_y,
            sw,
            BrushShape::Circle,
            stroke_color,
        );
        draw_brush_stroke(
            canvas,
            min_x,
            min_y + ir,
            min_x,
            max_y - ir,
            sw,
            BrushShape::Circle,
            stroke_color,
        );
        draw_brush_stroke(
            canvas,
            max_x,
            min_y + ir,
            max_x,
            max_y - ir,
            sw,
            BrushShape::Circle,
            stroke_color,
        );

        // Four corner arcs
        let corners = [
            (min_x + ir, min_y + ir, -1, -1),
            (max_x - ir, min_y + ir, 1, -1),
            (min_x + ir, max_y - ir, -1, 1),
            (max_x - ir, max_y - ir, 1, 1),
        ];
        let steps = (ir * 4).max(12);
        for (cx, cy, sx, sy) in corners {
            let mut prev: Option<(i32, i32)> = None;
            for i in 0..=steps {
                let angle = (i as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
                let px = cx + ((angle.cos() * ir as f32).round() as i32) * sx;
                let py = cy + ((angle.sin() * ir as f32).round() as i32) * sy;
                if let Some((lx, ly)) = prev {
                    draw_brush_stroke(canvas, lx, ly, px, py, sw, BrushShape::Circle, stroke_color);
                } else {
                    draw_brush_stamp(canvas, px, py, sw, BrushShape::Circle, stroke_color);
                }
                prev = Some((px, py));
            }
        }
    }
}

pub fn draw_ellipse(
    canvas: &mut PixelCanvas,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    stroke_width: u32,
    mode: ShapeFillMode,
    stroke_color: Rgba,
    fill_color: Rgba,
) {
    let min_x = x0.min(x1);
    let max_x = x0.max(x1);
    let min_y = y0.min(y1);
    let max_y = y0.max(y1);

    let rx = (max_x - min_x) as f64 * 0.5;
    let ry = (max_y - min_y) as f64 * 0.5;
    let cx = (min_x + max_x) as f64 * 0.5;
    let cy = (min_y + max_y) as f64 * 0.5;

    if rx < 0.5 || ry < 0.5 {
        draw_brush_stroke(
            canvas,
            min_x,
            min_y,
            max_x,
            max_y,
            stroke_width,
            BrushShape::Circle,
            stroke_color,
        );
        return;
    }

    if mode.has_fill() {
        let color = if mode == ShapeFillMode::Fill {
            stroke_color
        } else {
            fill_color
        };
        let inv_rx2 = 1.0 / (rx * rx);
        let inv_ry2 = 1.0 / (ry * ry);
        for py in min_y..=max_y {
            let dy = py as f64 - cy;
            let dy2 = dy * dy * inv_ry2;
            if dy2 > 1.0 + 1e-6 {
                continue;
            }
            for px in min_x..=max_x {
                let dx = px as f64 - cx;
                if dx * dx * inv_rx2 + dy2 <= 1.0001 {
                    canvas.set_pixel(px, py, color);
                }
            }
        }
    }

    if mode.has_outline() {
        let sw = stroke_width.clamp(1, 24);
        let perimeter = std::f64::consts::TAU * ((rx * rx + ry * ry) * 0.5).sqrt();
        let steps = (perimeter.ceil() as usize).clamp(16, 4096);
        let mut prev: Option<(i32, i32)> = None;
        for i in 0..=steps {
            let theta = (i as f64 / steps as f64) * std::f64::consts::TAU;
            let px = (cx + rx * theta.cos()).round() as i32;
            let py = (cy + ry * theta.sin()).round() as i32;
            if let Some((lx, ly)) = prev {
                draw_brush_stroke(canvas, lx, ly, px, py, sw, BrushShape::Circle, stroke_color);
            } else {
                draw_brush_stamp(canvas, px, py, sw, BrushShape::Circle, stroke_color);
            }
            prev = Some((px, py));
        }
    }
}

pub fn draw_polygon(
    canvas: &mut PixelCanvas,
    points: &[(i32, i32)],
    stroke_width: u32,
    mode: ShapeFillMode,
    stroke_color: Rgba,
    fill_color: Rgba,
    closed: bool,
) {
    if points.is_empty() {
        return;
    }
    if points.len() == 1 {
        draw_brush_stamp(
            canvas,
            points[0].0,
            points[0].1,
            stroke_width,
            BrushShape::Circle,
            stroke_color,
        );
        return;
    }

    if closed && points.len() >= 3 && mode.has_fill() {
        let color = if mode == ShapeFillMode::Fill {
            stroke_color
        } else {
            fill_color
        };
        let min_y = points.iter().map(|p| p.1).min().unwrap_or(0).max(0);
        let max_y = points
            .iter()
            .map(|p| p.1)
            .max()
            .unwrap_or(0)
            .min(canvas.height as i32 - 1);

        let mut intersections = Vec::with_capacity(points.len());
        for y in min_y..=max_y {
            intersections.clear();
            let fy = y as f64 + 0.5;
            for i in 0..points.len() {
                let (x0, y0) = points[i];
                let (x1, y1) = points[(i + 1) % points.len()];
                let fy0 = y0 as f64 + 0.5;
                let fy1 = y1 as f64 + 0.5;
                if (fy0 <= fy && fy1 > fy) || (fy1 <= fy && fy0 > fy) {
                    let t = (fy - fy0) / (fy1 - fy0);
                    let ix = x0 as f64 + t * (x1 - x0) as f64;
                    intersections.push(ix);
                }
            }
            intersections.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in intersections.chunks_exact(2) {
                let x_start = pair[0].ceil() as i32;
                let x_end = pair[1].floor() as i32;
                for x in x_start..=x_end {
                    canvas.set_pixel(x, y, color);
                }
            }
        }
    }

    if mode.has_outline() || !closed {
        let sw = stroke_width.clamp(1, 24);
        let edge_count = if closed { points.len() } else { points.len() - 1 };
        for i in 0..edge_count {
            let (x0, y0) = points[i];
            let (x1, y1) = points[(i + 1) % points.len()];
            draw_brush_stroke(canvas, x0, y0, x1, y1, sw, BrushShape::Circle, stroke_color);
        }
    }
}
