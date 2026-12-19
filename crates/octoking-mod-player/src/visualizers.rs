use std::f32::consts::{PI, TAU};

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Copy, Clone, PartialEq, Eq, Default)]
pub enum VisPreset {
    #[default]
    NeonAlchemy,
    BarsAndWaves,
    CosmicTunnel,
    PlasmaRibbons,
    OctoKingPulse,
    RetroOscilloscope,
}

impl VisPreset {
    pub const ALL: &'static [VisPreset] = &[
        VisPreset::NeonAlchemy,
        VisPreset::BarsAndWaves,
        VisPreset::CosmicTunnel,
        VisPreset::PlasmaRibbons,
        VisPreset::OctoKingPulse,
        VisPreset::RetroOscilloscope,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NeonAlchemy => "Neon Alchemy",
            Self::BarsAndWaves => "Bars & Waves",
            Self::CosmicTunnel => "Cosmic Tunnel",
            Self::PlasmaRibbons => "Plasma Ribbons",
            Self::OctoKingPulse => "OctoKing Pulse",
            Self::RetroOscilloscope => "Retro Oscilloscope",
        }
    }

    pub fn next(self) -> VisPreset {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy)]
struct Star {
    angle: f32,
    depth: f32,
    speed: f32,
    hue_offset: f32,
    size: f32,
}

#[derive(Debug, Clone, Copy)]
struct GlowOrb {
    phase_x: f32,
    phase_y: f32,
    freq_x: f32,
    freq_y: f32,
    radius: f32,
    hue_offset: f32,
}

#[derive(Debug, Clone, Copy)]
struct Spark {
    x: f32,
    y: f32,
    vy: f32,
    drift: f32,
    hue_offset: f32,
    size: f32,
}

/// Persistent animation and smoothing state for audio-reactive visualizers.
pub struct VisRenderState {
    spectrum: [f32; 16],
    peaks: [f32; 16],
    peak_hold: [f32; 16],
    waveform: [f32; 64],
    bass: f32,
    mid: f32,
    treble: f32,
    bass_avg: f32,
    beat_pulse: f32,
    time: f32,
    tunnel_phase: f32,
    cycle_timer: f32,
    stars: Vec<Star>,
    orbs: Vec<GlowOrb>,
    sparks: Vec<Spark>,
}

impl Default for VisRenderState {
    fn default() -> Self {
        Self::new()
    }
}

impl VisRenderState {
    pub const AUTO_CYCLE_SECS: f32 = 30.0;

    pub fn new() -> Self {
        let mut seed: u64 = 0x0C70_CAFE_1998_0042;
        let mut rand01 = || -> f32 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 40) as u32) as f32 / (u32::MAX as f32 / 256.0).max(1.0)
        };
        let mut stars = Vec::with_capacity(96);
        for _ in 0..96 {
            let a = (rand01().fract()) * TAU;
            let d = 0.08 + rand01().fract() * 0.92;
            let s = 0.35 + rand01().fract() * 0.95;
            stars.push(Star {
                angle: a,
                depth: d,
                speed: s,
                hue_offset: rand01().fract(),
                size: 0.9 + rand01().fract() * 1.9,
            });
        }

        let orbs = (0..10)
            .map(|i| {
                let fi = i as f32;
                GlowOrb {
                    phase_x: fi * 1.37,
                    phase_y: fi * 2.13 + 0.7,
                    freq_x: 0.31 + (i % 4) as f32 * 0.11,
                    freq_y: 0.27 + ((i + 2) % 4) as f32 * 0.13,
                    radius: 0.14 + (i % 3) as f32 * 0.055,
                    hue_offset: fi / 10.0,
                }
            })
            .collect();

        let mut sparks = Vec::with_capacity(42);
        for i in 0..42 {
            sparks.push(Spark {
                x: rand01().fract(),
                y: rand01().fract(),
                vy: 0.08 + rand01().fract() * 0.16,
                drift: (i as f32) * 0.93,
                hue_offset: rand01().fract(),
                size: 1.2 + rand01().fract() * 2.1,
            });
        }

        Self {
            spectrum: [0.18; 16],
            peaks: [0.22; 16],
            peak_hold: [0.0; 16],
            waveform: [0.0; 64],
            bass: 0.18,
            mid: 0.16,
            treble: 0.14,
            bass_avg: 0.16,
            beat_pulse: 0.0,
            time: 1.6,
            tunnel_phase: 0.0,
            cycle_timer: 0.0,
            stars,
            orbs,
            sparks,
        }
    }

    /// Advance smoothed audio reactivity and ambient animation timers.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        dt: f32,
        playing: bool,
        spectrum: [f32; 16],
        waveform: [f32; 64],
        bands: (f32, f32, f32),
        auto_cycle: bool,
        active: &mut VisPreset,
    ) {
        let dt = dt.clamp(0.0, 0.1);
        let speed_mul = if playing { 1.0 } else { 0.42 };
        self.time += dt * speed_mul;

        let t = self.time;
        let (target_bass, target_mid, target_treble) = if playing {
            (
                bands.0.clamp(0.0, 1.0),
                bands.1.clamp(0.0, 1.0),
                bands.2.clamp(0.0, 1.0),
            )
        } else {
            // Gentle, living ambient drift when idle/paused
            (
                0.20 + 0.09 * (t * 1.1).sin() + 0.04 * (t * 2.3).cos(),
                0.18 + 0.08 * (t * 1.45 + 1.2).sin(),
                0.15 + 0.07 * (t * 1.9 + 2.4).cos(),
            )
        };

        let attack_b = (dt * 18.0).min(1.0);
        let release_b = (dt * 6.5).min(1.0);
        self.bass += (target_bass - self.bass)
            * if target_bass > self.bass { attack_b } else { release_b };
        self.mid += (target_mid - self.mid)
            * if target_mid > self.mid { attack_b } else { release_b };
        self.treble += (target_treble - self.treble)
            * if target_treble > self.treble { attack_b } else { release_b };

        // Beat transient detector for kick rings and subtle glow pulses
        self.bass_avg += (self.bass - self.bass_avg) * (dt * 2.4).min(1.0);
        let excess = (self.bass - self.bass_avg - 0.05).max(0.0);
        if playing && excess > 0.04 {
            self.beat_pulse = (self.beat_pulse + excess * 4.5).min(1.0);
        } else {
            self.beat_pulse = (self.beat_pulse - dt * 2.8).max(0.0);
        }

        // Smooth 16-band spectrum + falling peak caps with short hang time
        for (i, &spec_val) in spectrum.iter().enumerate() {
            let fi = i as f32;
            let raw = if playing {
                spec_val.clamp(0.0, 1.0)
            } else {
                let wave = 0.5 + 0.5 * (t * (1.2 + fi * 0.07) + fi * 0.55).sin();
                let env = 0.28 - 0.011 * (fi - 5.5).abs();
                (env * (0.45 + 0.75 * wave)).clamp(0.04, 0.52)
            };
            let rate = if raw > self.spectrum[i] {
                (dt * 22.0).min(1.0)
            } else {
                (dt * 8.0).min(1.0)
            };
            self.spectrum[i] += (raw - self.spectrum[i]) * rate;

            if self.spectrum[i] >= self.peaks[i] {
                self.peaks[i] = self.spectrum[i];
                self.peak_hold[i] = 0.24;
            } else if self.peak_hold[i] > 0.0 {
                self.peak_hold[i] -= dt;
            } else {
                self.peaks[i] = (self.peaks[i] - dt * 0.42).max(self.spectrum[i]);
            }
        }

        // Smooth 64-sample waveform (with gentle ambient harmonic trace when idle)
        let wf_rate = (dt * 20.0).min(1.0);
        for (i, dst) in self.waveform.iter_mut().enumerate() {
            let u = i as f32 / 63.0;
            let raw = if playing {
                waveform[i].clamp(-1.0, 1.0)
            } else {
                let s1 = (u * TAU * 2.0 + t * 1.4).sin() * 0.26;
                let s2 = (u * TAU * 3.0 - t * 2.1).sin() * 0.14;
                let s3 = (u * TAU * 5.0 + t * 0.8).cos() * 0.07;
                let env = (u * PI).sin().powf(0.45);
                (s1 + s2 + s3) * env
            };
            *dst += (raw - *dst) * wf_rate;
        }

        // Persistent tunnel warp phase & particle updates
        let warp_speed = if playing {
            0.38 + self.bass * 1.65 + self.beat_pulse * 0.9
        } else {
            0.18 + self.bass * 0.25
        };
        self.tunnel_phase = (self.tunnel_phase + dt * warp_speed) % 1000.0;

        for star in &mut self.stars {
            star.depth -= dt * star.speed * (0.16 + warp_speed * 0.48);
            if star.depth <= 0.03 {
                star.depth += 0.97;
            }
        }

        for spark in &mut self.sparks {
            spark.y -= dt * spark.vy * (0.55 + self.mid * 1.4 + self.treble * 0.9);
            if spark.y < -0.05 {
                spark.y += 1.1;
            }
        }

        if auto_cycle && playing {
            self.cycle_timer += dt;
            if self.cycle_timer >= Self::AUTO_CYCLE_SECS {
                self.cycle_timer = 0.0;
                *active = active.next();
            }
        } else if !auto_cycle {
            self.cycle_timer = 0.0;
        }
    }

    /// Render the active visualizer clipped cleanly to `rect`.
    pub fn render(
        &self,
        painter: &Painter,
        rect: Rect,
        preset: VisPreset,
        playing: bool,
        caption: &str,
    ) {
        if rect.width() < 8.0 || rect.height() < 8.0 {
            return;
        }
        let p = painter.with_clip_rect(rect);

        match preset {
            VisPreset::NeonAlchemy => self.render_neon_alchemy(&p, rect),
            VisPreset::BarsAndWaves => self.render_bars_and_waves(&p, rect),
            VisPreset::CosmicTunnel => self.render_cosmic_tunnel(&p, rect),
            VisPreset::PlasmaRibbons => self.render_plasma_ribbons(&p, rect),
            VisPreset::OctoKingPulse => self.render_octoking_pulse(&p, rect),
            VisPreset::RetroOscilloscope => self.render_retro_oscilloscope(&p, rect),
        }

        // Subtle vignette edge frame so the stage looks crisp inside bevel chrome
        p.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(180, 210, 255, 28)),
            egui::StrokeKind::Inside,
        );

        // Subtle non-intrusive caption when idle/paused
        if !playing && !caption.is_empty() {
            let text_pos = Pos2::new(rect.left() + 10.0, rect.top() + 8.0);
            let font = FontId::proportional((rect.height() * 0.052).clamp(11.0, 15.0));
            p.text(
                text_pos + Vec2::new(1.0, 1.0),
                Align2::LEFT_TOP,
                caption,
                font.clone(),
                Color32::from_black_alpha(185),
            );
            p.text(
                text_pos,
                Align2::LEFT_TOP,
                caption,
                font,
                Color32::from_rgba_unmultiplied(220, 232, 248, 200),
            );
        }
    }

    fn render_vertical_gradient(
        &self,
        p: &Painter,
        rect: Rect,
        top: Color32,
        bottom: Color32,
        steps: usize,
    ) {
        let steps = steps.max(2);
        let h = rect.height() / steps as f32;
        for i in 0..steps {
            let f = i as f32 / (steps - 1) as f32;
            let col = lerp_color(top, bottom, f);
            let y0 = rect.top() + i as f32 * h;
            let y1 = if i + 1 == steps { rect.bottom() } else { y0 + h + 0.75 };
            p.rect_filled(
                Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1)),
                CornerRadius::ZERO,
                col,
            );
        }
    }

    fn render_neon_alchemy(&self, p: &Painter, rect: Rect) {
        let t = self.time;
        let hue_base = (t * 0.045).fract();
        let top = hsv_to_color32((hue_base + 0.68).fract(), 0.72, 0.13, 255);
        let bot = hsv_to_color32((hue_base + 0.80).fract(), 0.78, 0.06, 255);
        self.render_vertical_gradient(p, rect, top, bot, 18);

        let center = rect.center();
        let min_dim = rect.width().min(rect.height());
        let max_r = min_dim * 0.44;

        // Drifting glow orbs
        for orb in &self.orbs {
            let ox = center.x + (t * orb.freq_x + orb.phase_x).sin() * rect.width() * 0.36;
            let oy = center.y + (t * orb.freq_y + orb.phase_y).cos() * rect.height() * 0.32;
            let energy = 0.7 + self.mid * 0.5 + self.beat_pulse * 0.35;
            let r = min_dim * orb.radius * energy;
            let h = (hue_base + orb.hue_offset).fract();
            p.circle_filled(Pos2::new(ox, oy), r * 1.1, hsv_to_color32(h, 0.85, 0.9, 18));
            p.circle_filled(Pos2::new(ox, oy), r * 0.55, hsv_to_color32(h, 0.72, 1.0, 26));
        }

        // Concentric pulsing energy rings
        for ring in 0..3 {
            let fr = ring as f32;
            let r = max_r * (0.48 + fr * 0.24) * (1.0 + self.bass * 0.14 + self.beat_pulse * 0.08);
            let h = (hue_base + 0.52 + fr * 0.16).fract();
            p.circle_stroke(center, r, Stroke::new(3.5_f32, hsv_to_color32(h, 0.9, 0.95, 42)));
            p.circle_stroke(center, r, Stroke::new(1.2_f32, hsv_to_color32(h, 0.55, 1.0, 145)));

            // Rotating harmonic arc segments
            let seg_count = 3;
            for s in 0..seg_count {
                let start = t * (0.55 - fr * 0.22) * (if ring % 2 == 0 { 1.0 } else { -1.0 })
                    + s as f32 * (TAU / seg_count as f32);
                let span = 0.85 + self.treble * 0.55;
                let mut pts = Vec::with_capacity(14);
                for k in 0..14 {
                    let a = start + (k as f32 / 13.0) * span;
                    pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
                }
                p.add(Shape::line(pts, Stroke::new(2.2_f32, hsv_to_color32(h, 0.45, 1.0, 180))));
            }
        }

        // Morphing iridescent Lissajous / alchemy ribbon loops
        let loops = 3;
        let samples = 96;
        for l in 0..loops {
            let fl = l as f32;
            let a_freq = 2.0 + fl + (t * 0.12).sin() * 0.15;
            let b_freq = 3.0 + (fl * 0.7) + self.mid * 0.35;
            let phase = t * (0.75 + fl * 0.22) + fl * 1.1;
            let mut pts = Vec::with_capacity(samples + 1);
            for i in 0..=samples {
                let u = i as f32 / samples as f32;
                let theta = u * TAU;
                let wf = self.waveform[(i * 63 / samples).min(63)];
                let band_mod = 1.0 + wf * (0.14 + self.bass * 0.18) + (theta * 4.0 - t).sin() * (0.04 + self.treble * 0.08);
                let rx = rect.width() * (0.31 + fl * 0.045) * (0.86 + self.bass * 0.18);
                let ry = rect.height() * (0.34 + fl * 0.03) * (0.86 + self.mid * 0.18);
                let x = center.x + (a_freq * theta + phase).sin() * rx * band_mod;
                let y = center.y + (b_freq * theta).sin() * ry * band_mod;
                pts.push(Pos2::new(x, y));
            }
            let h = (hue_base + fl * 0.23).fract();
            p.add(Shape::line(pts.clone(), Stroke::new(7.0_f32, hsv_to_color32(h, 0.92, 0.95, 36))));
            p.add(Shape::line(pts.clone(), Stroke::new(2.8_f32, hsv_to_color32(h, 0.85, 1.0, 128))));
            p.add(Shape::line(pts, Stroke::new(1.2_f32, hsv_to_color32(h, 0.22, 1.0, 240))));
        }

        // Glowing central alchemy core
        let core_r = min_dim * (0.055 + self.bass * 0.06 + self.beat_pulse * 0.04);
        let core_h = (hue_base + 0.12).fract();
        p.circle_filled(center, core_r * 2.2, hsv_to_color32(core_h, 0.85, 1.0, 42));
        p.circle_filled(center, core_r * 1.15, hsv_to_color32(core_h, 0.45, 1.0, 145));
        p.circle_filled(center, core_r * 0.45, Color32::from_rgba_unmultiplied(255, 250, 255, 235));
    }

    fn render_bars_and_waves(&self, p: &Painter, rect: Rect) {
        let top = Color32::from_rgb(8, 16, 36);
        let bot = Color32::from_rgb(16, 8, 30);
        self.render_vertical_gradient(p, rect, top, bot, 16);

        let horizon_y = rect.top() + rect.height() * 0.66;
        let top_pad = rect.height() * 0.10;
        let max_bar_h = (horizon_y - top_pad).max(16.0);
        let refl_h = (rect.bottom() - horizon_y - 6.0).max(8.0);

        // Subtle horizontal studio grid lines
        for g in 0..5 {
            let gy = horizon_y - (g as f32 / 4.0) * max_bar_h;
            p.line_segment(
                [Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(90, 150, 220, 26)),
            );
        }

        // Horizon sheen
        p.line_segment(
            [Pos2::new(rect.left(), horizon_y), Pos2::new(rect.right(), horizon_y)],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(110, 220, 255, 130)),
        );

        let pad_x = (rect.width() * 0.045).clamp(8.0, 48.0);
        let usable_w = (rect.width() - pad_x * 2.0).max(32.0);
        let gap = (usable_w * 0.012).clamp(2.0, 8.0);
        let bar_w = ((usable_w - gap * 15.0) / 16.0).max(2.0);

        for i in 0..16 {
            let val = self.spectrum[i].clamp(0.0, 1.0);
            let peak = self.peaks[i].clamp(0.0, 1.0);
            let x0 = rect.left() + pad_x + i as f32 * (bar_w + gap);
            let bh = (val * max_bar_h).max(3.0);

            // Segmented glossy bar
            let segs = 12;
            let seg_gap = 1.5_f32.min(max_bar_h * 0.02);
            let seg_h = ((max_bar_h - seg_gap * (segs as f32 - 1.0)) / segs as f32).max(2.0);
            let lit_segs = ((val * segs as f32).ceil() as usize).max(1).min(segs);

            for s in 0..lit_segs {
                let sf = s as f32 / (segs - 1) as f32;
                let hue = (0.48 - sf * 0.36 + self.time * 0.02).fract();
                let col = hsv_to_color32(hue, 0.88, 0.96, 238);
                let sy1 = horizon_y - 1.0 - s as f32 * (seg_h + seg_gap);
                let sy0 = sy1 - seg_h;
                let seg_rect = Rect::from_min_max(Pos2::new(x0, sy0), Pos2::new(x0 + bar_w, sy1));
                p.rect_filled(seg_rect, CornerRadius::same(1), col);

                // Glossy inner highlight on left third of bar
                let gloss = Rect::from_min_max(
                    Pos2::new(x0 + 1.0, sy0 + 0.5),
                    Pos2::new(x0 + (bar_w * 0.34).max(1.5), sy1 - 0.5),
                );
                p.rect_filled(gloss, CornerRadius::ZERO, Color32::from_white_alpha(64));
            }

            // Soft reflection below horizon
            let rh = (bh * (refl_h / max_bar_h)).min(refl_h);
            let r_hue = (0.48 - val * 0.25 + self.time * 0.02).fract();
            let r_rect = Rect::from_min_max(
                Pos2::new(x0, horizon_y + 2.0),
                Pos2::new(x0 + bar_w, horizon_y + 2.0 + rh),
            );
            p.rect_filled(r_rect, CornerRadius::same(1), hsv_to_color32(r_hue, 0.82, 0.85, 58));
            let r_inner = Rect::from_min_max(
                Pos2::new(x0, horizon_y + 2.0),
                Pos2::new(x0 + bar_w, horizon_y + 2.0 + rh * 0.45),
            );
            p.rect_filled(r_inner, CornerRadius::same(1), hsv_to_color32(r_hue, 0.72, 1.0, 52));

            // Peak cap
            let cap_y = (horizon_y - 2.0 - peak * max_bar_h).clamp(top_pad, horizon_y - 3.0);
            p.line_segment(
                [Pos2::new(x0, cap_y), Pos2::new(x0 + bar_w, cap_y)],
                Stroke::new(2.2_f32, Color32::from_rgb(235, 252, 255)),
            );
        }

        // Glowing neon oscilloscope trace across the upper-mid region
        let wave_y = rect.top() + rect.height() * 0.30;
        let wave_amp = rect.height() * (0.14 + self.bass * 0.07);
        let mut pts = Vec::with_capacity(64);
        for (i, &w) in self.waveform.iter().enumerate() {
            let u = i as f32 / 63.0;
            let x = rect.left() + pad_x + u * usable_w;
            let y = wave_y + w * wave_amp;
            pts.push(Pos2::new(x, y));
        }
        p.add(Shape::line(pts.clone(), Stroke::new(6.5_f32, Color32::from_rgba_unmultiplied(40, 235, 255, 42))));
        p.add(Shape::line(pts.clone(), Stroke::new(2.6_f32, Color32::from_rgba_unmultiplied(80, 250, 255, 165))));
        p.add(Shape::line(pts, Stroke::new(1.2_f32, Color32::from_rgb(230, 255, 255))));
    }

    fn render_cosmic_tunnel(&self, p: &Painter, rect: Rect) {
        let hue_base = (self.time * 0.055).fract();
        let top = hsv_to_color32((hue_base + 0.72).fract(), 0.78, 0.06, 255);
        let bot = hsv_to_color32((hue_base + 0.58).fract(), 0.70, 0.11, 255);
        self.render_vertical_gradient(p, rect, top, bot, 14);

        let center = Pos2::new(
            rect.center().x + (self.time * 0.55).sin() * rect.width() * 0.04,
            rect.center().y + (self.time * 0.42).cos() * rect.height() * 0.04,
        );
        let max_r = (rect.width().powi(2) + rect.height().powi(2)).sqrt() * 0.56;

        // Rotating radial warp spokes
        let spokes = 12;
        for s in 0..spokes {
            let a = (s as f32 / spokes as f32) * TAU + self.time * 0.22;
            let end = Pos2::new(center.x + a.cos() * max_r, center.y + a.sin() * max_r);
            let h = (hue_base + s as f32 / spokes as f32).fract();
            p.line_segment(
                [center, end],
                Stroke::new(1.0_f32, hsv_to_color32(h, 0.75, 0.85, 34)),
            );
        }

        // Expanding concentric warp rings
        let rings = 12;
        for i in 0..rings {
            let z = ((self.tunnel_phase * 0.42 + i as f32 / rings as f32) % 1.0).max(0.01);
            let r = z * z * max_r * (1.0 + self.beat_pulse * 0.08);
            let h = (hue_base + z * 0.45 + i as f32 * 0.04).fract();
            let alpha = ((z.powf(0.7) * (1.0 - z * 0.18)) * 215.0) as u8;
            let sides = 8;
            let rot = self.time * (0.28 + (i % 2) as f32 * 0.14) + z * 1.4;
            let mut pts = Vec::with_capacity(sides + 1);
            for k in 0..=sides {
                let a = rot + (k as f32 / sides as f32) * TAU;
                let wobble = 1.0 + (a * 2.0 + self.time).sin() * (0.04 + self.bass * 0.09);
                pts.push(Pos2::new(
                    center.x + a.cos() * r * wobble,
                    center.y + a.sin() * r * wobble,
                ));
            }
            p.add(Shape::line(
                pts.clone(),
                Stroke::new(1.5 + z * (3.8 + self.bass * 3.0), hsv_to_color32(h, 0.88, 0.98, alpha / 3)),
            ));
            p.add(Shape::line(
                pts,
                Stroke::new(0.8 + z * (1.6 + self.beat_pulse * 1.2), hsv_to_color32(h, 0.48, 1.0, alpha)),
            ));
        }

        // Outward-streaking starfield
        for star in &self.stars {
            let inv_z = 1.0 / star.depth.max(0.04);
            let prev_inv_z = 1.0 / (star.depth + 0.055 + self.bass * 0.06);
            let rx = star.angle.cos();
            let ry = star.angle.sin();
            let p_now = Pos2::new(center.x + rx * inv_z * rect.width() * 0.08, center.y + ry * inv_z * rect.height() * 0.11);
            let p_prev = Pos2::new(center.x + rx * prev_inv_z * rect.width() * 0.08, center.y + ry * prev_inv_z * rect.height() * 0.11);
            if rect.expand(12.0).contains(p_now) {
                let alpha = ((1.0 - star.depth).clamp(0.0, 1.0) * 240.0) as u8;
                let h = (hue_base + star.hue_offset * 0.35).fract();
                let col = hsv_to_color32(h, 0.25, 1.0, alpha);
                p.line_segment([p_prev, p_now], Stroke::new(star.size * (0.7 + self.treble * 0.6), col));
            }
        }

        // Glowing warp core
        let core_r = rect.width().min(rect.height()) * (0.05 + self.bass * 0.065 + self.beat_pulse * 0.04);
        p.circle_filled(center, core_r * 2.5, hsv_to_color32((hue_base + 0.5).fract(), 0.85, 1.0, 48));
        p.circle_filled(center, core_r * 1.15, hsv_to_color32((hue_base + 0.5).fract(), 0.4, 1.0, 165));
        p.circle_filled(center, core_r * 0.48, Color32::WHITE);
    }

    fn render_plasma_ribbons(&self, p: &Painter, rect: Rect) {
        let hue_base = (self.time * 0.04).fract();
        let top = Color32::from_rgb(18, 8, 34);
        let bot = Color32::from_rgb(7, 14, 28);
        self.render_vertical_gradient(p, rect, top, bot, 16);

        let mid_y = rect.center().y;
        let samples = 64;
        let ribbon_count = 5;

        // Ambient vertical plasma glow bars
        for i in 0..16 {
            let x = rect.left() + (i as f32 + 0.5) / 16.0 * rect.width();
            let e = self.spectrum[i];
            let r = rect.height() * (0.18 + e * 0.36);
            let h = (hue_base + i as f32 / 16.0).fract();
            p.circle_filled(Pos2::new(x, mid_y), r, hsv_to_color32(h, 0.9, 0.9, (12.0 + e * 22.0) as u8));
        }

        for r in 0..ribbon_count {
            let fr = r as f32;
            let freq = 1.4 + fr * 0.58;
            let speed = 1.25 + fr * 0.34;
            let base_offset = (fr - 2.0) * rect.height() * 0.065;
            let amp = rect.height() * (0.17 + self.mid * 0.14 + self.bass * 0.09);
            let mut pts = Vec::with_capacity(samples);
            for i in 0..samples {
                let u = i as f32 / (samples - 1) as f32;
                let x = rect.left() + u * rect.width();
                let env = (u * PI).sin().powf(0.45);
                let wf = self.waveform[i];
                let harm = (u * TAU * freq + self.time * speed + fr * 1.1).sin() * 0.52
                    + (u * TAU * (freq * 1.7) - self.time * (speed * 0.7)).cos() * 0.28;
                let y = mid_y + base_offset + (harm + wf * 0.65) * amp * env;
                pts.push(Pos2::new(x, y));
            }
            let h = (hue_base + fr * 0.14).fract();
            p.add(Shape::line(pts.clone(), Stroke::new(13.0_f32, hsv_to_color32(h, 0.92, 0.95, 24))));
            p.add(Shape::line(pts.clone(), Stroke::new(5.5_f32, hsv_to_color32(h, 0.84, 1.0, 74))));
            p.add(Shape::line(pts.clone(), Stroke::new(2.2_f32, hsv_to_color32(h, 0.62, 1.0, 185))));
            p.add(Shape::line(pts, Stroke::new(1.0_f32, hsv_to_color32(h, 0.18, 1.0, 245))));
        }

        // Rising energy sparks
        for spark in &self.sparks {
            let sx = rect.left()
                + (spark.x + (self.time * 1.3 + spark.drift).sin() * 0.025).clamp(0.0, 1.0)
                    * rect.width();
            let sy = rect.top() + spark.y * rect.height();
            let h = (hue_base + spark.hue_offset * 0.5 + 0.1).fract();
            let boost = 1.0 + self.treble * 0.85;
            p.circle_filled(Pos2::new(sx, sy), spark.size * 2.1 * boost, hsv_to_color32(h, 0.85, 1.0, 54));
            p.circle_filled(Pos2::new(sx, sy), spark.size * 0.85 * boost, Color32::from_rgba_unmultiplied(255, 248, 255, 215));
        }
    }

    fn render_octoking_pulse(&self, p: &Painter, rect: Rect) {
        let t = self.time;
        let top = Color32::from_rgb(20, 10, 44);
        let bot = Color32::from_rgb(9, 18, 38);
        self.render_vertical_gradient(p, rect, top, bot, 16);

        let center = rect.center();
        let unit = rect.width().min(rect.height()) * 0.42;
        let bounce = (t * 2.2).sin() * unit * 0.04 - self.beat_pulse * unit * 0.08;
        let head_center = Pos2::new(center.x, center.y - unit * 0.14 + bounce);

        // Pulsing sonar rings & outer 16-band radial spectrum ticks
        for r_idx in 0..3 {
            let phase = (t * 0.35 + r_idx as f32 / 3.0) % 1.0;
            let rad = unit * (0.45 + phase * 1.15);
            let alpha = ((1.0 - phase) * (55.0 + self.bass * 55.0)) as u8;
            p.circle_stroke(
                head_center,
                rad,
                Stroke::new(1.5 + self.beat_pulse * 1.2, Color32::from_rgba_unmultiplied(185, 120, 255, alpha)),
            );
        }

        // Outer radial spectrum crown bars
        let tick_inner = unit * 0.86;
        for i in 0..16 {
            let e = self.spectrum[i];
            let angle = -PI * 0.5 + (i as f32 / 16.0) * TAU;
            let len = unit * (0.06 + e * 0.38);
            let a0 = Pos2::new(head_center.x + angle.cos() * tick_inner, head_center.y + angle.sin() * tick_inner);
            let a1 = Pos2::new(head_center.x + angle.cos() * (tick_inner + len), head_center.y + angle.sin() * (tick_inner + len));
            let col = hsv_to_color32((0.74 + i as f32 * 0.025).fract(), 0.78, 1.0, 175);
            p.line_segment([a0, a1], Stroke::new((unit * 0.032).max(2.0), col));
        }

        // Soft violet aura glow behind OctoKing
        p.circle_filled(
            head_center,
            unit * (0.62 + self.bass * 0.18 + self.beat_pulse * 0.10),
            Color32::from_rgba_unmultiplied(145, 70, 235, 38),
        );
        p.circle_filled(
            head_center,
            unit * (0.44 + self.mid * 0.10),
            Color32::from_rgba_unmultiplied(190, 110, 255, 42),
        );

        // 8 audio-reactive animated tentacles (4 left, 4 right)
        let tentacle_base_y = head_center.y + unit * 0.24;
        for idx in 0..8 {
            let side = if idx < 4 { -1.0_f32 } else { 1.0_f32 };
            let local = (idx % 4) as f32; // 0 = inner, 3 = outer
            let b0 = self.spectrum[idx * 2];
            let b1 = self.spectrum[idx * 2 + 1];
            let energy = (b0 + b1) * 0.5;

            let root_x = head_center.x + side * unit * (0.09 + local * 0.095);
            let root = Pos2::new(root_x, tentacle_base_y);

            let segs = 12;
            let len = unit * (0.62 + local * 0.11 + energy * 0.36);
            let base_angle = PI * 0.5 - side * (0.28 + local * 0.32);

            let mut pts = Vec::with_capacity(segs + 1);
            let mut cur = root;
            pts.push(cur);
            for s in 1..=segs {
                let f = s as f32 / segs as f32;
                let wave = (t * (2.6 + local * 0.35) + idx as f32 * 0.85 - f * 3.4).sin();
                let curl = wave * (0.28 + energy * 0.85) * f;
                let ang = base_angle + side * (f * 0.28 * (local - 1.2)) + curl;
                let step = len / segs as f32;
                cur = Pos2::new(cur.x + ang.cos() * step, cur.y + ang.sin() * step);
                pts.push(cur);
            }

            let tent_col = lerp_color(
                Color32::from_rgb(138, 66, 214),
                Color32::from_rgb(206, 118, 255),
                energy.clamp(0.0, 1.0),
            );
            let outline_col = Color32::from_rgb(56, 22, 98);
            let base_thick = (unit * 0.14).max(5.0);

            for s in 0..segs {
                let f = s as f32 / segs as f32;
                let w = (base_thick * (1.0 - f * 0.68)).max(2.0);
                p.line_segment([pts[s], pts[s + 1]], Stroke::new(w + 2.4, outline_col));
                p.line_segment([pts[s], pts[s + 1]], Stroke::new(w, tent_col));
                if s >= 2 && s % 2 == 0 {
                    p.circle_filled(
                        pts[s],
                        (w * 0.24).max(1.2),
                        Color32::from_rgba_unmultiplied(245, 200, 255, 190),
                    );
                }
            }
        }

        // Octopus mantle head
        let head_r = unit * (0.37 + self.bass * 0.045 + self.beat_pulse * 0.025);
        p.circle_filled(head_center, head_r + 2.5, Color32::from_rgb(52, 18, 92));
        p.circle_filled(head_center, head_r, Color32::from_rgb(142, 68, 222));
        // Inner dome highlight
        p.circle_filled(
            head_center + Vec2::new(-head_r * 0.26, -head_r * 0.28),
            head_r * 0.36,
            Color32::from_rgba_unmultiplied(210, 152, 255, 95),
        );
        p.circle_filled(
            head_center + Vec2::new(-head_r * 0.32, -head_r * 0.36),
            head_r * 0.14,
            Color32::from_rgba_unmultiplied(255, 240, 255, 130),
        );

        // Eyes (widen subtly with bass energy)
        let eye_dx = head_r * 0.38;
        let eye_y = head_center.y + head_r * 0.14;
        let eye_r = (head_r * (0.20 + self.treble * 0.03)).max(3.0);
        for sx in [-1.0_f32, 1.0_f32] {
            let ec = Pos2::new(head_center.x + sx * eye_dx, eye_y);
            p.circle_filled(ec, eye_r, Color32::from_rgb(248, 246, 255));
            p.circle_filled(ec + Vec2::new(sx * eye_r * 0.08, eye_r * 0.05), eye_r * 0.56, Color32::from_rgb(28, 12, 52));
            p.circle_filled(ec + Vec2::new(-eye_r * 0.22, -eye_r * 0.24), eye_r * 0.22, Color32::WHITE);
        }

        // Golden 3-point OctoKing crown (drawn with convex spikes so it renders cleanly)
        let crown_y = head_center.y - head_r * 0.84 - self.beat_pulse * unit * 0.03;
        let cw = head_r * 0.88;
        let ch = head_r * 0.58;
        let gold_fill = Color32::from_rgb(248, 198, 42);
        let gold_stroke = Stroke::new(1.5_f32, Color32::from_rgb(138, 86, 12));
        let left_spike = vec![
            Pos2::new(head_center.x - cw * 0.50, crown_y - ch * 0.06),
            Pos2::new(head_center.x - cw * 0.62, crown_y - ch * 0.88),
            Pos2::new(head_center.x - cw * 0.16, crown_y - ch * 0.16),
        ];
        let mid_spike = vec![
            Pos2::new(head_center.x - cw * 0.24, crown_y - ch * 0.12),
            Pos2::new(head_center.x, crown_y - ch * 1.12),
            Pos2::new(head_center.x + cw * 0.24, crown_y - ch * 0.12),
        ];
        let right_spike = vec![
            Pos2::new(head_center.x + cw * 0.16, crown_y - ch * 0.16),
            Pos2::new(head_center.x + cw * 0.62, crown_y - ch * 0.88),
            Pos2::new(head_center.x + cw * 0.50, crown_y - ch * 0.06),
        ];
        p.add(Shape::convex_polygon(left_spike, gold_fill, gold_stroke));
        p.add(Shape::convex_polygon(right_spike, gold_fill, gold_stroke));
        p.add(Shape::convex_polygon(mid_spike, gold_fill, gold_stroke));
        // Crown band
        let band_rect = Rect::from_center_size(
            Pos2::new(head_center.x, crown_y - ch * 0.08),
            Vec2::new(cw * 1.06, (ch * 0.28).max(3.5)),
        );
        p.rect_filled(band_rect, CornerRadius::same(1), Color32::from_rgb(255, 224, 96));
        p.rect_stroke(band_rect, CornerRadius::same(1), Stroke::new(1.2_f32, Color32::from_rgb(138, 86, 12)), egui::StrokeKind::Inside);
        // Jewels
        let j_r = (ch * 0.12).max(1.8);
        p.circle_filled(Pos2::new(head_center.x, crown_y - ch * 0.08), j_r, Color32::from_rgb(235, 52, 82));
        p.circle_filled(Pos2::new(head_center.x - cw * 0.32, crown_y - ch * 0.08), j_r * 0.85, Color32::from_rgb(56, 210, 128));
        p.circle_filled(Pos2::new(head_center.x + cw * 0.32, crown_y - ch * 0.08), j_r * 0.85, Color32::from_rgb(66, 178, 255));
    }

    fn render_retro_oscilloscope(&self, p: &Painter, rect: Rect) {
        // Classic phosphor-green CRT backdrop
        p.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(4, 20, 12));

        // Graticule grid
        let cols = 10;
        let rows = 6;
        let grid_col = Color32::from_rgba_unmultiplied(46, 145, 86, 48);
        let axis_col = Color32::from_rgba_unmultiplied(70, 215, 120, 88);

        for c in 1..cols {
            let x = rect.left() + (c as f32 / cols as f32) * rect.width();
            let col = if c == cols / 2 { axis_col } else { grid_col };
            p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0_f32, col));
        }
        for r in 1..rows {
            let y = rect.top() + (r as f32 / rows as f32) * rect.height();
            let col = if r == rows / 2 { axis_col } else { grid_col };
            p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0_f32, col));
        }

        // Subtle CRT tick marks along center axes
        let mid_x = rect.center().x;
        let mid_y = rect.center().y;
        for i in 0..40 {
            let x = rect.left() + (i as f32 / 40.0) * rect.width();
            p.line_segment([Pos2::new(x, mid_y - 3.0), Pos2::new(x, mid_y + 3.0)], Stroke::new(1.0_f32, axis_col));
        }
        for i in 0..24 {
            let y = rect.top() + (i as f32 / 24.0) * rect.height();
            p.line_segment([Pos2::new(mid_x - 3.0, y), Pos2::new(mid_x + 3.0, y)], Stroke::new(1.0_f32, axis_col));
        }

        // Secondary trace (phase-shifted cyan-green vector)
        let amp = rect.height() * 0.36;
        let mut pts_b = Vec::with_capacity(64);
        let mut pts_a = Vec::with_capacity(64);
        for (i, &w) in self.waveform.iter().enumerate() {
            let u = i as f32 / 63.0;
            let x = rect.left() + u * rect.width();
            let shifted = self.waveform[(i + 12) % 64];
            let spec_mod = self.spectrum[i * 15 / 63] * 0.25 * (u * TAU * 4.0 + self.time * 3.0).sin();
            pts_a.push(Pos2::new(x, mid_y - w * amp));
            pts_b.push(Pos2::new(x, mid_y - (shifted * 0.72 + spec_mod) * amp * 0.85));
        }

        // Trace B (CH2)
        p.add(Shape::line(pts_b.clone(), Stroke::new(5.0_f32, Color32::from_rgba_unmultiplied(40, 220, 175, 28))));
        p.add(Shape::line(pts_b, Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(90, 240, 200, 145))));

        // Trace A (CH1 main phosphor green)
        p.add(Shape::line(pts_a.clone(), Stroke::new(8.0_f32, Color32::from_rgba_unmultiplied(50, 255, 110, 32))));
        p.add(Shape::line(pts_a.clone(), Stroke::new(3.2_f32, Color32::from_rgba_unmultiplied(80, 255, 130, 128))));
        p.add(Shape::line(pts_a, Stroke::new(1.4_f32, Color32::from_rgb(205, 255, 215))));

        // Subtle CRT scanlines
        let scan_col = Color32::from_rgba_unmultiplied(0, 0, 0, 34);
        let mut sy = rect.top();
        while sy < rect.bottom() {
            p.line_segment([Pos2::new(rect.left(), sy), Pos2::new(rect.right(), sy)], Stroke::new(1.0_f32, scan_col));
            sy += 4.0;
        }

        // Subtle CRT corner readout
        let mono = FontId::monospace((rect.height() * 0.048).clamp(9.0, 12.0));
        p.text(
            Pos2::new(rect.right() - 8.0, rect.top() + 8.0),
            Align2::RIGHT_TOP,
            "CH1/CH2  TRIG: AUTO",
            mono,
            Color32::from_rgba_unmultiplied(110, 245, 145, 175),
        );
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8;
    let al = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

fn hsv_to_color32(h: f32, s: f32, v: f32, a: u8) -> Color32 {
    let h = h.rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgba_unmultiplied(
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
        a,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vis_preset_all_and_next_cycle() {
        assert_eq!(VisPreset::ALL.len(), 6);
        assert_eq!(VisPreset::default(), VisPreset::NeonAlchemy);

        let mut p = VisPreset::ALL[0];
        let mut seen = Vec::new();
        for _ in 0..VisPreset::ALL.len() {
            assert!(!p.label().is_empty());
            assert!(!seen.contains(&p));
            seen.push(p);
            p = p.next();
        }
        assert_eq!(p, VisPreset::ALL[0]);
    }

    #[test]
    fn vis_preset_serde_round_trip() {
        for &preset in VisPreset::ALL {
            let json = serde_json::to_string(&preset).expect("serialize preset");
            let parsed: VisPreset = serde_json::from_str(&json).expect("deserialize preset");
            assert_eq!(parsed, preset);
        }
    }

    #[test]
    fn vis_state_update_and_auto_cycle() {
        let mut state = VisRenderState::new();
        let mut active = VisPreset::NeonAlchemy;
        let spec = [0.6; 16];
        let wf = [0.25; 64];

        // Idle state stays bounded and never auto-cycles
        for _ in 0..50 {
            state.update(0.1, false, [0.0; 16], [0.0; 64], (0.0, 0.0, 0.0), true, &mut active);
        }
        assert_eq!(active, VisPreset::NeonAlchemy);
        assert!(state.bass.is_finite() && (0.0..=1.0).contains(&state.bass));

        // Playing with auto_cycle advances after 30s
        for _ in 0..305 {
            state.update(0.1, true, spec, wf, (0.7, 0.5, 0.3), true, &mut active);
        }
        assert_eq!(active, VisPreset::BarsAndWaves);
    }
}
