//! Animated Purple Octopus ("OctoKing") chess opponent portrait & quips.

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2};

use crate::ai::Difficulty;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OctoMood {
    #[default]
    Idle,
    Thinking,
    HappyCapture,
    InCheck,
    Victorious,
    Defeated,
    Draw,
}

impl OctoMood {
    pub fn quip(self, difficulty: Difficulty, tick: u64) -> &'static str {
        let pool: &[&str] = match self {
            Self::Idle => match difficulty {
                Difficulty::BabySquid => &[
                    "Glub! I'm still learning!",
                    "Be gentle with my tentacles!",
                    "Ooh, shiny pieces!",
                ],
                Difficulty::CasualTentacle => &[
                    "Ready for a friendly match?",
                    "Eight arms, zero pressure.",
                    "Your move, human!",
                ],
                _ => &[
                    "Show me your sharpest opening!",
                    "All eight arms are ready.",
                    "Think carefully — I am!",
                ],
            },
            Self::Thinking => &[
                "Hmm... scanning the ocean...",
                "Calculating with 3 hearts...",
                "Wait, let me check that fork!",
            ],
            Self::HappyCapture => &[
                "Yoink! Mine now!",
                "Nom nom, tasty piece!",
                "Caught with tentacle #4!",
            ],
            Self::InCheck => &[
                "Whoa! My crown slipped!",
                "Yikes — ink alert! Check!",
                "Careful, you startled me!",
            ],
            Self::Victorious => &[
                "Checkmate! Bow to OctoKing!",
                "GG! Eight arms triumph!",
                "Rematch whenever you dare!",
            ],
            Self::Defeated => &[
                "Well played! You got me!",
                "My tentacles are tied! GG!",
                "A worthy champion! Rematch?",
            ],
            Self::Draw => &[
                "A fair draw! Well fought!",
                "Truce in the deep blue!",
                "Evenly matched!",
            ],
        };
        pool[(tick as usize) % pool.len()]
    }
}

/// Draw the animated crowned Purple Octopus opponent inside `rect`.
pub fn draw_octopus_portrait(ui: &Ui, rect: Rect, mood: OctoMood, time_secs: f64) {
    let p = ui.painter().with_clip_rect(rect);

    // Classic '98 deep teal sea gradient backdrop
    let steps = 8;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let r = (0.0 + t0 * 4.0) as u8;
        let g = (108.0 + t0 * 32.0) as u8;
        let b = (118.0 + t0 * 24.0) as u8;
        let band = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + t0 * rect.height()),
            Pos2::new(rect.right(), rect.top() + t1 * rect.height() + 0.5),
        );
        p.rect_filled(band, CornerRadius::ZERO, Color32::from_rgb(r, g, b));
    }

    // Gentle rising background bubbles
    let w = rect.width();
    let h = rect.height();
    for (bx, speed, rad, phase) in [
        (0.14_f32, 0.14_f64, 4.0_f32, 0.1_f64),
        (0.84, 0.11, 5.5, 0.4),
        (0.26, 0.09, 3.0, 0.7),
        (0.76, 0.16, 3.5, 0.2),
    ] {
        let y_norm = 1.0 - ((time_secs * speed + phase).fract() as f32);
        let c = Pos2::new(
            rect.left() + bx * w + ((time_secs * 1.6 + phase * 6.0).sin() as f32) * 3.0,
            rect.top() + y_norm * h,
        );
        p.circle_stroke(c, rad, Stroke::new(1.0_f32, Color32::from_white_alpha(85)));
    }

    let bob = if mood == OctoMood::Thinking {
        ((time_secs * 5.0).sin() as f32) * 3.0
    } else if mood == OctoMood::Victorious {
        ((time_secs * 6.0).sin().abs() as f32) * -4.0
    } else {
        ((time_secs * 2.0).sin() as f32) * 2.2
    };
    let cx = rect.center().x;
    let cy = rect.center().y + 6.0 + bob;
    let unit = (w.min(h) / 118.0).clamp(0.7, 1.8);

    let purple = Color32::from_rgb(0x8C, 0x42, 0xBC);
    let purple_hi = Color32::from_rgb(0xC2, 0x82, 0xE6);
    let purple_dk = Color32::from_rgb(0x5E, 0x22, 0x86);
    let outline = Color32::from_rgb(0x1E, 0x0C, 0x2E);
    let st = Stroke::new((1.6 * unit).max(1.2), outline);

    // 6 swaying visible tentacles (back pair + front 4)
    let sway_amp = if mood == OctoMood::Thinking { 7.0 } else { 4.2 };
    let sway_spd = if mood == OctoMood::Thinking { 4.8 } else { 2.4 };
    for (base_dx, len_x, drop_y, phase) in [
        (-28.0_f32, -16.0_f32, 26.0_f32, 0.0_f64),
        (-16.0, -10.0, 32.0, 0.9),
        (-5.0, -4.0, 34.0, 1.7),
        (5.0, 4.0, 34.0, 2.5),
        (16.0, 10.0, 32.0, 3.2),
        (28.0, 16.0, 26.0, 4.1),
    ] {
        let sway = ((time_secs * sway_spd + phase).sin() as f32) * sway_amp * unit;
        let root = Pos2::new(cx + base_dx * unit, cy + 16.0 * unit);
        let mid = Pos2::new(
            cx + (base_dx + len_x * 0.5) * unit + sway * 0.5,
            cy + (16.0 + drop_y * 0.55) * unit,
        );
        let tip = Pos2::new(cx + (base_dx + len_x) * unit + sway, cy + (16.0 + drop_y) * unit);

        p.line_segment([root, mid], Stroke::new(11.5 * unit, outline));
        p.line_segment([mid, tip], Stroke::new(9.2 * unit, outline));
        p.circle_filled(mid, 5.75 * unit, outline);
        p.circle_filled(tip, 4.6 * unit, outline);
        p.line_segment([root, mid], Stroke::new(8.5 * unit, purple));
        p.line_segment([mid, tip], Stroke::new(6.4 * unit, purple));
        p.circle_filled(mid, 4.25 * unit, purple);
        p.circle_filled(tip, 3.3 * unit, purple_hi);
    }

    // Round octopus head
    let head_r = 29.0 * unit;
    let head_c = Pos2::new(cx, cy - 2.0 * unit);
    p.circle_filled(head_c, head_r, purple);
    p.circle_stroke(head_c, head_r, st);

    // Lower jaw shadow
    p.circle_filled(
        Pos2::new(head_c.x + 6.0 * unit, head_c.y + 10.0 * unit),
        14.0 * unit,
        Color32::from_rgba_unmultiplied(purple_dk.r(), purple_dk.g(), purple_dk.b(), 110),
    );
    // Shiny highlight on forehead
    p.circle_filled(
        Pos2::new(head_c.x - 11.0 * unit, head_c.y - 12.0 * unit),
        8.5 * unit,
        purple_hi,
    );

    // Cute rosy cheeks
    let cheek_col = Color32::from_rgba_unmultiplied(0xF5, 0x7A, 0xB8, 120);
    p.circle_filled(Pos2::new(head_c.x - 15.0 * unit, head_c.y + 6.0 * unit), 4.5 * unit, cheek_col);
    p.circle_filled(Pos2::new(head_c.x + 15.0 * unit, head_c.y + 6.0 * unit), 4.5 * unit, cheek_col);

    // Eyes based on mood (with gentle blink when idle)
    let blink = mood == OctoMood::Idle && (time_secs % 4.5) > 4.35;
    let eye_lx = head_c.x - 10.5 * unit;
    let eye_rx = head_c.x + 10.5 * unit;
    let eye_y = head_c.y - 1.0 * unit;

    if blink {
        p.line_segment(
            [Pos2::new(eye_lx - 5.0 * unit, eye_y), Pos2::new(eye_lx + 5.0 * unit, eye_y)],
            st,
        );
        p.line_segment(
            [Pos2::new(eye_rx - 5.0 * unit, eye_y), Pos2::new(eye_rx + 5.0 * unit, eye_y)],
            st,
        );
    } else if mood == OctoMood::Defeated {
        // Dizzy X eyes
        for ex in [eye_lx, eye_rx] {
            let d = 4.2 * unit;
            p.line_segment([Pos2::new(ex - d, eye_y - d), Pos2::new(ex + d, eye_y + d)], st);
            p.line_segment([Pos2::new(ex + d, eye_y - d), Pos2::new(ex - d, eye_y + d)], st);
        }
    } else {
        let pupil_dx = if mood == OctoMood::Thinking {
            ((time_secs * 2.5).sin() as f32) * 2.4 * unit
        } else {
            0.0
        };
        let eye_r = if mood == OctoMood::InCheck {
            7.8 * unit
        } else {
            6.6 * unit
        };
        for (i, ex) in [eye_lx, eye_rx].into_iter().enumerate() {
            if mood == OctoMood::HappyCapture && i == 1 {
                // Cheeky wink!
                p.line_segment(
                    [Pos2::new(ex - 5.0 * unit, eye_y + 1.0 * unit), Pos2::new(ex + 5.0 * unit, eye_y - 1.5 * unit)],
                    st,
                );
                continue;
            }
            p.circle_filled(Pos2::new(ex, eye_y), eye_r, Color32::WHITE);
            p.circle_stroke(Pos2::new(ex, eye_y), eye_r, Stroke::new(1.2 * unit, outline));
            let pr = if mood == OctoMood::InCheck { 2.5 * unit } else { 3.5 * unit };
            p.circle_filled(Pos2::new(ex + pupil_dx, eye_y), pr, outline);
            p.circle_filled(
                Pos2::new(ex + pupil_dx - 1.2 * unit, eye_y - 1.2 * unit),
                1.2 * unit,
                Color32::WHITE,
            );
        }
    }

    // Mouth based on mood
    let my = head_c.y + 11.5 * unit;
    match mood {
        OctoMood::HappyCapture | OctoMood::Victorious => {
            p.line_segment([Pos2::new(head_c.x - 8.0 * unit, my - 1.0 * unit), Pos2::new(head_c.x, my + 4.5 * unit)], st);
            p.line_segment([Pos2::new(head_c.x, my + 4.5 * unit), Pos2::new(head_c.x + 8.0 * unit, my - 1.0 * unit)], st);
        }
        OctoMood::InCheck => {
            p.circle_stroke(Pos2::new(head_c.x, my + 1.5 * unit), 3.8 * unit, st);
            // Blue sweat drop
            let drop_c = Pos2::new(head_c.x + 25.0 * unit, head_c.y - 14.0 * unit);
            p.circle_filled(drop_c, 3.8 * unit, Color32::from_rgb(0x60, 0xD0, 0xFF));
            p.circle_stroke(drop_c, 3.8 * unit, Stroke::new(1.0_f32, outline));
        }
        OctoMood::Defeated | OctoMood::Draw => {
            p.line_segment(
                [Pos2::new(head_c.x - 6.0 * unit, my + 2.0 * unit), Pos2::new(head_c.x + 6.0 * unit, my + 2.0 * unit)],
                st,
            );
        }
        OctoMood::Thinking => {
            p.line_segment([Pos2::new(head_c.x - 5.0 * unit, my + 1.0 * unit), Pos2::new(head_c.x + 3.0 * unit, my + 2.5 * unit)], st);
        }
        OctoMood::Idle => {
            p.line_segment([Pos2::new(head_c.x - 6.0 * unit, my), Pos2::new(head_c.x, my + 3.2 * unit)], st);
            p.line_segment([Pos2::new(head_c.x, my + 3.2 * unit), Pos2::new(head_c.x + 6.0 * unit, my)], st);
        }
    }

    // Royal golden crown perched on top!
    let crown_tilt = if mood == OctoMood::InCheck {
        5.0 * unit
    } else if mood == OctoMood::Defeated {
        -6.0 * unit
    } else {
        0.0
    };
    let gold = Color32::from_rgb(0xF8, 0xC8, 0x28);
    let gold_hi = Color32::from_rgb(0xFF, 0xEA, 0x7A);
    let crown_y = head_c.y - head_r + 4.0 * unit;
    let base_pts = vec![
        Pos2::new(head_c.x - 16.0 * unit + crown_tilt, crown_y + 2.0 * unit),
        Pos2::new(head_c.x + 16.0 * unit + crown_tilt, crown_y + 2.0 * unit),
        Pos2::new(head_c.x + 18.0 * unit + crown_tilt, crown_y - 12.0 * unit),
        Pos2::new(head_c.x - 18.0 * unit + crown_tilt, crown_y - 12.0 * unit),
    ];
    draw_crown_spike(&p, head_c.x + crown_tilt - 14.0 * unit, crown_y - 9.0 * unit, 6.0 * unit, 11.0 * unit, gold, st);
    draw_crown_spike(&p, head_c.x + crown_tilt, crown_y - 10.0 * unit, 7.5 * unit, 15.0 * unit, gold_hi, st);
    draw_crown_spike(&p, head_c.x + crown_tilt + 14.0 * unit, crown_y - 9.0 * unit, 6.0 * unit, 11.0 * unit, gold, st);
    p.add(Shape::convex_polygon(base_pts, gold, st));
    // Ruby gem in crown center
    p.circle_filled(
        Pos2::new(head_c.x + crown_tilt, crown_y - 4.5 * unit),
        3.2 * unit,
        Color32::from_rgb(0xE0, 0x2C, 0x44),
    );

    if mood == OctoMood::Thinking {
        let dots = match ((time_secs * 3.0) as usize) % 4 {
            0 => "Thinking",
            1 => "Thinking.",
            2 => "Thinking..",
            _ => "Thinking...",
        };
        let badge = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, rect.top() + 6.0),
            Vec2::new(82.0, 18.0),
        );
        p.rect_filled(badge, CornerRadius::same(3), Color32::from_black_alpha(165));
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            dots,
            FontId::proportional(11.0),
            Color32::from_rgb(0xFF, 0xF0, 0x90),
        );
    }
}

fn draw_crown_spike(p: &Painter, cx: f32, base_y: f32, half_w: f32, h: f32, fill: Color32, st: Stroke) {
    p.add(Shape::convex_polygon(
        vec![
            Pos2::new(cx, base_y - h),
            Pos2::new(cx + half_w, base_y),
            Pos2::new(cx - half_w, base_y),
        ],
        fill,
        st,
    ));
    p.circle_filled(Pos2::new(cx, base_y - h), (half_w * 0.34).max(1.8), fill);
    p.circle_stroke(Pos2::new(cx, base_y - h), (half_w * 0.34).max(1.8), st);
}
