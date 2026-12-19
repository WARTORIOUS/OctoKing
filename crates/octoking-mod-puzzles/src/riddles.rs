use std::collections::BTreeSet;

use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use octoking_ui::theme::active_palette;
use octoking_ui::widgets::{
    bevel_frame_raised, bevel_frame_sunken, classic_button, classic_toggle_button,
};

use crate::nonogram::{draw_check_icon, draw_star_icon};
use crate::rng::SimpleRng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiddleCategory {
    Logic,
    Wordplay,
    Lateral,
    Math,
}

impl RiddleCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Logic => "Logic",
            Self::Wordplay => "Wordplay",
            Self::Lateral => "Lateral",
            Self::Math => "Math",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiddleFilter {
    All,
    Logic,
    Wordplay,
    Lateral,
    Math,
}

impl RiddleFilter {
    pub const ALL: &'static [RiddleFilter] = &[
        Self::All,
        Self::Logic,
        Self::Wordplay,
        Self::Lateral,
        Self::Math,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Logic => "Logic",
            Self::Wordplay => "Wordplay",
            Self::Lateral => "Lateral",
            Self::Math => "Math",
        }
    }

    pub fn matches(self, cat: RiddleCategory) -> bool {
        match self {
            Self::All => true,
            Self::Logic => cat == RiddleCategory::Logic,
            Self::Wordplay => cat == RiddleCategory::Wordplay,
            Self::Lateral => cat == RiddleCategory::Lateral,
            Self::Math => cat == RiddleCategory::Math,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RiddleDef {
    pub id: usize,
    pub category: RiddleCategory,
    pub title: &'static str,
    pub prompt: &'static str,
    pub answer_display: &'static str,
    pub accepted: &'static [&'static str],
    pub hint1: &'static str,
    pub hint2: &'static str,
    pub explanation: &'static str,
}

pub const RIDDLES: &[RiddleDef] = &[
    // --- Logic (7) ---
    RiddleDef {
        id: 1,
        category: RiddleCategory::Logic,
        title: "The Silent Speaker",
        prompt: "I speak without a mouth and hear without ears. I have no body, but I come alive with wind. What am I?",
        answer_display: "An echo",
        accepted: &["echo", "an echo"],
        hint1: "You can often hear me bounce off canyon walls or empty halls.",
        hint2: "I repeat back whatever you shout to me.",
        explanation: "Sound waves bounce off hard surfaces and return to your ears as an echo.",
    },
    RiddleDef {
        id: 2,
        category: RiddleCategory::Logic,
        title: "The More You Have",
        prompt: "The more of me there are, the less you see. What am I?",
        answer_display: "Darkness",
        accepted: &["darkness", "dark", "the dark"],
        hint1: "It isn't an object you can hold in your hands.",
        hint2: "Flipping a light switch chases it away.",
        explanation: "As darkness increases, visibility disappears.",
    },
    RiddleDef {
        id: 3,
        category: RiddleCategory::Logic,
        title: "Keys Without Locks",
        prompt: "I have keys that open no locks, space without a room, and you can enter but never go outside. What am I?",
        answer_display: "A keyboard",
        accepted: &["keyboard", "computer keyboard"],
        hint1: "You are probably looking at or touching one right now.",
        hint2: "It also has Shift, Control, and Escape.",
        explanation: "A computer keyboard has keys, a space bar, and an Enter key!",
    },
    RiddleDef {
        id: 4,
        category: RiddleCategory::Logic,
        title: "Cities Without Houses",
        prompt: "I have cities, but no houses. I have mountains, but no trees. I have water, but no fish. What am I?",
        answer_display: "A map",
        accepted: &["map", "world map", "atlas", "globe"],
        hint1: "Travelers fold me up or keep me in their glovebox.",
        hint2: "I show where everything is using flat drawings and labels.",
        explanation: "A map depicts cities, mountains, and oceans symbolically rather than physically.",
    },
    RiddleDef {
        id: 5,
        category: RiddleCategory::Logic,
        title: "Left Behind",
        prompt: "The more of these you take, the more you leave behind. What are they?",
        answer_display: "Footsteps",
        accepted: &["footsteps", "steps", "footprints", "footstep", "step", "footprint"],
        hint1: "You make them automatically whenever you go for a walk.",
        hint2: "They are easiest to spot in fresh snow or wet sand.",
        explanation: "Every step you take leaves a footprint behind you.",
    },
    RiddleDef {
        id: 6,
        category: RiddleCategory::Logic,
        title: "Wetter When Drying",
        prompt: "What gets wetter the more it dries?",
        answer_display: "A towel",
        accepted: &["towel", "bath towel", "hand towel", "washcloth"],
        hint1: "You usually find it hanging in the bathroom or kitchen.",
        hint2: "You reach for it right after a shower.",
        explanation: "As a towel dries you off, it absorbs the water and gets wetter itself.",
    },
    RiddleDef {
        id: 7,
        category: RiddleCategory::Logic,
        title: "Always On Its Way",
        prompt: "What is always coming, yet never actually arrives?",
        answer_display: "Tomorrow",
        accepted: &["tomorrow", "the next day", "next day"],
        hint1: "Look at a calendar -- it sits right after today.",
        hint2: "The moment it gets here, it gets a different name.",
        explanation: "Whenever tomorrow arrives, it becomes today!",
    },
    // --- Wordplay (6) ---
    RiddleDef {
        id: 8,
        category: RiddleCategory::Wordplay,
        title: "Getting Shorter",
        prompt: "What five-letter word becomes shorter when you add two letters to it?",
        answer_display: "Short",
        accepted: &["short", "word short"],
        hint1: "Think literally about the spelling of the word itself.",
        hint2: "Add the letters '-er' to the end of it.",
        explanation: "Add 'er' to 'short' and the word literally becomes 'shorter'!",
    },
    RiddleDef {
        id: 9,
        category: RiddleCategory::Wordplay,
        title: "The Dictionary Flaw",
        prompt: "What word is spelled incorrectly in every single dictionary?",
        answer_display: "Incorrectly",
        accepted: &["incorrectly", "word incorrectly"],
        hint1: "Don't look for a real typo -- re-read the exact wording of the question.",
        hint2: "The answer is sitting right inside the riddle sentence itself.",
        explanation: "Every dictionary spells the word 'incorrectly' as I-N-C-O-R-R-E-C-T-L-Y.",
    },
    RiddleDef {
        id: 10,
        category: RiddleCategory::Wordplay,
        title: "Bookended by E",
        prompt: "What begins with the letter E, ends with the letter E, and usually contains only one letter?",
        answer_display: "An envelope",
        accepted: &["envelope", "an envelope", "letter envelope"],
        hint1: "You put a stamp on the top-right corner of it.",
        hint2: "The word 'letter' has two different meanings here.",
        explanation: "An envelope starts and ends with 'E' and usually holds one mailed letter inside.",
    },
    RiddleDef {
        id: 11,
        category: RiddleCategory::Wordplay,
        title: "Middle of Spring",
        prompt: "What is in the middle of March and April, yet cannot be seen at the beginning or end of either month?",
        answer_display: "The letter R",
        accepted: &["r", "letter r", "the letter r"],
        hint1: "Stop thinking about weather, holidays, or seasons.",
        hint2: "Spell out M-A-R-C-H and A-P-R-I-L carefully.",
        explanation: "The letter 'R' sits right in the middle of both 'MaRch' and 'ApRil'.",
    },
    RiddleDef {
        id: 12,
        category: RiddleCategory::Wordplay,
        title: "Heavy Forward",
        prompt: "Forward I am heavy, backward I am not. What word am I?",
        answer_display: "Ton",
        accepted: &["ton", "word ton"],
        hint1: "It's a very short, three-letter word.",
        hint2: "It is a unit of weight equal to 2,000 pounds.",
        explanation: "'Ton' is heavy, and spelled backward it is 'not'!",
    },
    RiddleDef {
        id: 13,
        category: RiddleCategory::Wordplay,
        title: "Oddly Even",
        prompt: "I am an odd number. Take away one letter and I become even. What number am I?",
        answer_display: "Seven",
        accepted: &["seven", "7", "number seven"],
        hint1: "Write the number out as an English word, not as a digit.",
        hint2: "Try dropping the very first letter from that word.",
        explanation: "Remove the 'S' from 'SEVEN' and you are left with 'EVEN'!",
    },
    // --- Lateral Thinking (6) ---
    RiddleDef {
        id: 14,
        category: RiddleCategory::Lateral,
        title: "Before Discovery",
        prompt: "Before Mount Everest was discovered, what was the tallest mountain on Earth?",
        answer_display: "Mount Everest",
        accepted: &["mount everest", "everest", "mt everest"],
        hint1: "Don't go searching through geology books for the second-highest peak.",
        hint2: "Being undiscovered didn't shrink it!",
        explanation: "Mount Everest was still the tallest mountain even before humans discovered it.",
    },
    RiddleDef {
        id: 15,
        category: RiddleCategory::Lateral,
        title: "Handle With Care",
        prompt: "What has to be broken before you can use it?",
        answer_display: "An egg",
        accepted: &["egg", "an egg", "eggs"],
        hint1: "It's a breakfast staple.",
        hint2: "Crack it gently against the rim of a frying pan.",
        explanation: "You have to break an egg's shell before you can cook or bake with it.",
    },
    RiddleDef {
        id: 16,
        category: RiddleCategory::Lateral,
        title: "Excavation Math",
        prompt: "How much dirt is in a hole that measures 3 feet deep, 6 feet long, and 4 feet wide?",
        answer_display: "None",
        accepted: &["none", "zero", "0", "no dirt", "nothing", "empty"],
        hint1: "You don't need to multiply 3 x 6 x 4 at all.",
        hint2: "If it were full of dirt, what wouldn't it be?",
        explanation: "There is no dirt in a hole -- otherwise it wouldn't be a hole!",
    },
    RiddleDef {
        id: 17,
        category: RiddleCategory::Lateral,
        title: "The Big Overtake",
        prompt: "If you are running a race and you overtake the person in second place, what place are you in?",
        answer_display: "Second place",
        accepted: &["second", "second place", "2nd", "2nd place", "2"],
        hint1: "Think carefully about who is still ahead of you.",
        hint2: "You only passed ONE runner -- the leader is still in first!",
        explanation: "Passing the runner in second place puts you into their spot: second place.",
    },
    RiddleDef {
        id: 18,
        category: RiddleCategory::Lateral,
        title: "The Barn Roof",
        prompt: "A rooster lays an egg right on the peak of a steep barn roof. Which side does the egg roll down?",
        answer_display: "Neither -- roosters don't lay eggs!",
        accepted: &[
            "neither",
            "none",
            "neither side",
            "no side",
            "roosters dont lay eggs",
            "roosters do not lay eggs",
            "rooster cant lay eggs",
            "impossible",
            "no egg",
            "it doesnt",
            "doesnt",
        ],
        hint1: "Ignore the wind direction and roof angle completely.",
        hint2: "Pay close attention to which bird is in the sentence.",
        explanation: "Hens lay eggs, not roosters -- so no egg was ever on the roof!",
    },
    RiddleDef {
        id: 19,
        category: RiddleCategory::Lateral,
        title: "The Fourth Son",
        prompt: "Tim's father had four sons: North, South, and East. What was the fourth son's name?",
        answer_display: "Tim",
        accepted: &["tim", "tims", "his name is tim"],
        hint1: "No, it isn't West!",
        hint2: "Read the very first word of the riddle again.",
        explanation: "The riddle begins with 'Tim's father had four sons' -- so Tim is the fourth son! Happy puzzling, Tim!",
    },
    // --- Math (6) ---
    RiddleDef {
        id: 20,
        category: RiddleCategory::Math,
        title: "The Bat and Ball",
        prompt: "A bat and a ball cost $1.10 together. The bat costs $1.00 more than the ball. How much does the ball cost (in cents)?",
        answer_display: "5 cents",
        accepted: &["5", "5 cents", "five cents", "five", "0 05", "5c", "05", "5 cent"],
        hint1: "Careful -- if the ball were 10 cents, the bat would be $1.10, making $1.20 total!",
        hint2: "Try splitting the extra 10 cents evenly between both items.",
        explanation: "The ball costs 5 cents and the bat costs $1.05 ($1.00 more), totaling $1.10.",
    },
    RiddleDef {
        id: 21,
        category: RiddleCategory::Math,
        title: "The Lily Pad Lake",
        prompt: "A patch of lily pads doubles in size every day. If it takes 48 days to cover the entire lake, on what day does it cover half the lake?",
        answer_display: "Day 47",
        accepted: &["47", "day 47", "forty seven", "47th", "47th day"],
        hint1: "Work backwards from day 48 instead of forwards from day 1.",
        hint2: "If the patch doubles every day, what fraction was covered the day before it was full?",
        explanation: "Because it doubles each day, the lake is half full on Day 47 -- one day before full coverage on Day 48.",
    },
    RiddleDef {
        id: 22,
        category: RiddleCategory::Math,
        title: "The Widget Factory",
        prompt: "If it takes 5 machines 5 minutes to make 5 widgets, how many minutes does it take 100 machines to make 100 widgets?",
        answer_display: "5 minutes",
        accepted: &["5", "5 minutes", "five", "five minutes", "5 mins", "5 min"],
        hint1: "How long does it take just ONE machine to make ONE widget?",
        hint2: "All 100 machines work at the exact same time, side by side.",
        explanation: "Each machine takes 5 minutes to build 1 widget, so 100 machines working simultaneously make 100 widgets in 5 minutes.",
    },
    RiddleDef {
        id: 23,
        category: RiddleCategory::Math,
        title: "Calendar Count",
        prompt: "Some months have 30 days and some have 31. How many months of the year have 28 days?",
        answer_display: "All 12 months",
        accepted: &[
            "12",
            "twelve",
            "all",
            "all 12",
            "all of them",
            "every month",
            "12 months",
            "twelve months",
            "all 12 months",
        ],
        hint1: "It didn't ask how many months have ONLY 28 days.",
        hint2: "Does January reach day 28? How about March?",
        explanation: "Every single month has at least 28 days -- so all 12 months have 28 days!",
    },
    RiddleDef {
        id: 24,
        category: RiddleCategory::Math,
        title: "The Runaway Flock",
        prompt: "A shepherd has 17 sheep. All but 9 run away. How many sheep does the shepherd have left?",
        answer_display: "9 sheep",
        accepted: &["9", "nine", "9 sheep", "nine sheep"],
        hint1: "Read the tiny two-word phrase 'all but' very carefully.",
        hint2: "This isn't a subtraction problem!",
        explanation: "'All but 9' means 9 stayed behind with the shepherd.",
    },
    RiddleDef {
        id: 25,
        category: RiddleCategory::Math,
        title: "The Tricky Division",
        prompt: "Divide 30 by one-half, then add 10. What number do you get?",
        answer_display: "70",
        accepted: &["70", "seventy"],
        hint1: "Dividing by 1/2 is NOT the same as dividing by 2.",
        hint2: "How many halves fit inside 30? Double it, then add 10.",
        explanation: "30 divided by 0.5 equals 60; adding 10 gives 70!",
    },
];

pub fn normalize_answer(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let cleaned: String = lower
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { ' ' })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    // Strip leading articles ("a", "an", "the")
    let mut start = 0usize;
    while start < words.len() && matches!(words[start], "a" | "an" | "the") {
        start += 1;
    }
    words[start..].join(" ")
}

pub fn check_riddle_answer(riddle: &RiddleDef, guess: &str) -> bool {
    let norm = normalize_answer(guess);
    if norm.is_empty() {
        return false;
    }
    if riddle
        .accepted
        .iter()
        .any(|&acc| normalize_answer(acc) == norm)
    {
        return true;
    }
    // Also match normalized canonical display text
    normalize_answer(riddle.answer_display) == norm
}

pub struct RiddlesState {
    pub filter: RiddleFilter,
    pub current_id: usize,
    pub input: String,
    pub hint_level: u8, // 0, 1, or 2
    pub revealed: bool,
    pub feedback: Option<(bool, String)>,
    pub show_index: bool,
    rng_salt: u64,
}

impl Default for RiddlesState {
    fn default() -> Self {
        Self::new()
    }
}

impl RiddlesState {
    pub fn new() -> Self {
        Self {
            filter: RiddleFilter::All,
            current_id: 1,
            input: String::new(),
            hint_level: 0,
            revealed: false,
            feedback: None,
            show_index: false,
            rng_salt: 1,
        }
    }

    pub fn filtered_ids(&self) -> Vec<usize> {
        RIDDLES
            .iter()
            .filter(|r| self.filter.matches(r.category))
            .map(|r| r.id)
            .collect()
    }

    pub fn current_riddle(&self) -> &'static RiddleDef {
        RIDDLES
            .iter()
            .find(|r| r.id == self.current_id)
            .unwrap_or(&RIDDLES[0])
    }

    pub fn select_riddle(&mut self, id: usize) {
        if RIDDLES.iter().any(|r| r.id == id) {
            self.current_id = id;
            self.input.clear();
            self.hint_level = 0;
            self.revealed = false;
            self.feedback = None;
        }
    }

    pub fn step(&mut self, delta: isize) {
        let ids = self.filtered_ids();
        if ids.is_empty() {
            return;
        }
        let pos = ids
            .iter()
            .position(|&id| id == self.current_id)
            .unwrap_or(0);
        let len = ids.len() as isize;
        let next = (pos as isize + delta).rem_euclid(len) as usize;
        self.select_riddle(ids[next]);
    }

    pub fn pick_random(&mut self) {
        let ids = self.filtered_ids();
        if ids.is_empty() {
            return;
        }
        let mut rng = SimpleRng::from_clock(self.rng_salt.wrapping_add(4242));
        self.rng_salt = self.rng_salt.wrapping_add(1);
        if ids.len() == 1 {
            self.select_riddle(ids[0]);
            return;
        }
        let mut pick = ids[rng.gen_range(ids.len())];
        if pick == self.current_id {
            pick = ids[(ids.iter().position(|&id| id == pick).unwrap_or(0) + 1) % ids.len()];
        }
        self.select_riddle(pick);
    }

    pub fn pick_unsolved(&mut self, solved: &BTreeSet<usize>) -> bool {
        let ids = self.filtered_ids();
        let unsolved: Vec<usize> = ids.into_iter().filter(|id| !solved.contains(id)).collect();
        if unsolved.is_empty() {
            self.feedback = Some((true, "Every riddle in this category is solved!".to_string()));
            return false;
        }
        if let Some(&next) = unsolved.iter().find(|&&id| id > self.current_id) {
            self.select_riddle(next);
        } else {
            self.select_riddle(unsolved[0]);
        }
        true
    }

    pub fn submit(&mut self, solved: &mut BTreeSet<usize>) -> bool {
        let riddle = self.current_riddle();
        if check_riddle_answer(riddle, &self.input) {
            let newly_solved = solved.insert(riddle.id);
            self.revealed = true;
            self.feedback = Some((
                true,
                if newly_solved {
                    format!("Brilliant! '{}' is correct!", riddle.answer_display)
                } else {
                    format!("Still got it! '{}' is correct!", riddle.answer_display)
                },
            ));
            newly_solved
        } else if self.input.trim().is_empty() {
            self.feedback = Some((false, "Type an answer first, or try a Hint!".to_string()));
            false
        } else {
            self.feedback = Some((
                false,
                "Not quite -- give it another thought or peek at a Hint!".to_string(),
            ));
            false
        }
    }

    /// Renders Tim's Riddle Vault tab. Returns `true` if persisted solved set changed.
    pub fn ui(&mut self, ui: &mut egui::Ui, solved: &mut BTreeSet<usize>) -> bool {
        let mut changed = false;
        let palette = active_palette(ui.ctx());

        // Filter bar + Progress bar
        ui.horizontal_wrapped(|ui| {
            for &flt in RiddleFilter::ALL {
                let count = RIDDLES.iter().filter(|r| flt.matches(r.category)).count();
                let label = if flt == RiddleFilter::All {
                    format!("All ({})", count)
                } else {
                    format!("{} ({})", flt.label(), count)
                };
                if classic_toggle_button(ui, &label, self.filter == flt).clicked() {
                    self.filter = flt;
                    let ids = self.filtered_ids();
                    if !ids.contains(&self.current_id) {
                        if let Some(&first) = ids.first() {
                            self.select_riddle(first);
                        }
                    }
                }
            }
        });

        ui.add_space(4.0);

        // Progress bar row (custom classic '98 segmented/solid progress bar via Painter)
        ui.horizontal(|ui| {
            let done = solved.len();
            let total = RIDDLES.len();
            ui.label(
                egui::RichText::new(format!("Vault Progress: {} / {}", done, total)).strong(),
            );
            let bar_w = (ui.available_width() - 12.0).clamp(120.0, 420.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 18.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, palette.surface_bg);
            octoking_ui::widgets::draw_bevel_rect(ui.painter(), rect, false, &palette);
            let ratio = done as f32 / total as f32;
            if ratio > 0.0 {
                let inner = rect.shrink(2.0);
                let fill_w = (inner.width() * ratio).round();
                let fill_rect = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
                let bar_color = if done == total {
                    Color32::from_rgb(0x2E, 0x8B, 0x57)
                } else {
                    palette.selection_bg
                };
                ui.painter().rect_filled(fill_rect, CornerRadius::ZERO, bar_color);
            }
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("{:.0}%", ratio * 100.0),
                egui::FontId::proportional(11.0),
                if ratio > 0.52 {
                    Color32::WHITE
                } else {
                    palette.text_primary
                },
            );
        });

        ui.add_space(4.0);

        // Navigation row
        ui.horizontal_wrapped(|ui| {
            if classic_button(ui, "< Prev").clicked() {
                self.step(-1);
            }
            if classic_button(ui, "Next >").clicked() {
                self.step(1);
            }
            if classic_button(ui, "Random").clicked() {
                self.pick_random();
            }
            if classic_button(ui, "Pick Unsolved").clicked() {
                self.pick_unsolved(solved);
            }
            if classic_button(ui, "Browse All...").clicked() {
                self.show_index = true;
            }
        });

        ui.add_space(6.0);

        // Scrollable Riddle Card
        let riddle = self.current_riddle();
        let is_solved = solved.contains(&riddle.id);

        egui::ScrollArea::vertical()
            .id_salt("riddle_card_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                bevel_frame_sunken(ui, |ui| {
                    ui.set_min_width(ui.available_width() - 8.0);
                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(14))
                        .show(ui, |ui| {
                            // Header row with #id, Category badge, [SOLVED] badge
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("Riddle #{}", riddle.id))
                                        .size(16.0)
                                        .strong(),
                                );
                                egui::Frame::new()
                                    .fill(palette.panel_bg)
                                    .stroke(Stroke::new(1.0_f32, palette.bevel_shadow))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(riddle.category.label())
                                                .small()
                                                .strong(),
                                        );
                                    });
                                if is_solved {
                                    egui::Frame::new()
                                        .fill(Color32::from_rgb(0xE8, 0xF5, 0xE9))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgb(0x2E, 0x7D, 0x32),
                                        ))
                                        .inner_margin(egui::Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                draw_check_icon(
                                                    ui,
                                                    12.0,
                                                    Color32::from_rgb(0x2E, 0x7D, 0x32),
                                                );
                                                ui.label(
                                                    egui::RichText::new("[SOLVED]")
                                                        .small()
                                                        .strong()
                                                        .color(Color32::from_rgb(0x1B, 0x5E, 0x20)),
                                                );
                                            });
                                        });
                                }
                            });

                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(riddle.title)
                                    .size(14.0)
                                    .color(palette.text_muted)
                                    .strong(),
                            );
                            ui.add_space(10.0);

                            // Prompt box
                            egui::Frame::new()
                                .fill(palette.panel_bg_alt)
                                .stroke(Stroke::new(1.0_f32, palette.bevel_shadow))
                                .inner_margin(egui::Margin::same(12))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(riddle.prompt).size(15.5),
                                        )
                                        .wrap(),
                                    );
                                });

                            ui.add_space(12.0);

                            // Answer Input
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Your Answer:").strong());
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.input)
                                        .desired_width(280.0)
                                        .hint_text("Type your answer and press Enter..."),
                                );
                                let pressed_enter = resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if (classic_button(ui, "Check Answer").clicked() || pressed_enter)
                                    && self.submit(solved)
                                {
                                    changed = true;
                                }
                            });

                            // Feedback banner
                            if let Some((ok, ref msg)) = self.feedback {
                                ui.add_space(8.0);
                                let (bg, border, fg) = if ok {
                                    (
                                        Color32::from_rgb(0xE8, 0xF5, 0xE9),
                                        Color32::from_rgb(0x2E, 0x7D, 0x32),
                                        Color32::from_rgb(0x1B, 0x5E, 0x20),
                                    )
                                } else {
                                    (
                                        Color32::from_rgb(0xFF, 0xF4, 0xE5),
                                        Color32::from_rgb(0xC2, 0x6D, 0x16),
                                        Color32::from_rgb(0x7A, 0x3E, 0x00),
                                    )
                                };
                                egui::Frame::new()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            if ok {
                                                draw_star_icon(
                                                    ui,
                                                    14.0,
                                                    Color32::from_rgb(0xE5, 0xA9, 0x10),
                                                );
                                            }
                                            ui.label(egui::RichText::new(msg).strong().color(fg));
                                        });
                                    });
                            }

                            ui.add_space(10.0);

                            // Progressive Hint & Reveal Buttons
                            ui.horizontal_wrapped(|ui| {
                                if classic_button(
                                    ui,
                                    if self.hint_level >= 1 {
                                        "Hint 1 (Shown)"
                                    } else {
                                        "Hint 1"
                                    },
                                )
                                .clicked()
                                {
                                    self.hint_level = self.hint_level.max(1);
                                }
                                ui.add_enabled_ui(self.hint_level >= 1, |ui| {
                                    if classic_button(
                                        ui,
                                        if self.hint_level >= 2 {
                                            "Hint 2 (Shown)"
                                        } else {
                                            "Hint 2"
                                        },
                                    )
                                    .clicked()
                                    {
                                        self.hint_level = 2;
                                    }
                                });
                                if classic_button(ui, "Reveal Answer").clicked() {
                                    self.revealed = true;
                                }
                            });

                            if self.hint_level >= 1 {
                                ui.add_space(8.0);
                                bevel_frame_raised(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!(
                                                "Hint 1: {}",
                                                riddle.hint1
                                            ))
                                            .small(),
                                        )
                                        .wrap(),
                                    );
                                });
                            }
                            if self.hint_level >= 2 {
                                ui.add_space(4.0);
                                bevel_frame_raised(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!(
                                                "Hint 2: {}",
                                                riddle.hint2
                                            ))
                                            .small(),
                                        )
                                        .wrap(),
                                    );
                                });
                            }
                            if self.revealed || is_solved {
                                ui.add_space(10.0);
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(0xE8, 0xEE, 0xFA))
                                    .stroke(Stroke::new(1.0_f32, palette.selection_bg))
                                    .inner_margin(egui::Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Answer: {}",
                                                riddle.answer_display
                                            ))
                                            .strong()
                                            .color(Color32::from_rgb(0x10, 0x2A, 0x6B)),
                                        );
                                        ui.add_space(3.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(riddle.explanation)
                                                    .color(Color32::from_rgb(0x20, 0x28, 0x38)),
                                            )
                                            .wrap(),
                                        );
                                    });
                            }
                        });
                });
            });

        // Browse All Modal Dialog (Order::Foreground + centered!)
        if self.show_index {
            let mut open = self.show_index;
            let mut close_clicked = false;
            let mut pick: Option<usize> = None;
            egui::Window::new("Tim's Riddle Vault -- Index")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(500.0)
                .show(ui.ctx(), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Completed {} / {} riddles",
                            solved.len(),
                            RIDDLES.len()
                        ))
                        .strong(),
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .max_height(340.0)
                        .show(ui, |ui| {
                            egui::Grid::new("riddle_index_grid")
                                .num_columns(2)
                                .spacing(Vec2::new(8.0, 5.0))
                                .show(ui, |ui| {
                                    for (i, r) in RIDDLES.iter().enumerate() {
                                        let is_done = solved.contains(&r.id);
                                        let is_cur = self.current_id == r.id;
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(228.0, 26.0),
                                            Sense::click(),
                                        );
                                        let bg = if is_cur {
                                            palette.selection_bg
                                        } else if resp.hovered() {
                                            palette.panel_bg_alt
                                        } else {
                                            palette.panel_bg
                                        };
                                        let fg = if is_cur {
                                            palette.selection_text
                                        } else {
                                            palette.text_primary
                                        };
                                        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::ZERO,
                                            Stroke::new(1.0_f32, palette.bevel_shadow),
                                            StrokeKind::Inside,
                                        );
                                        if is_done {
                                            let p1 = Pos2::new(rect.left() + 6.0, rect.center().y + 1.0);
                                            let p2 = Pos2::new(rect.left() + 9.0, rect.center().y + 4.0);
                                            let p3 = Pos2::new(rect.left() + 14.0, rect.center().y - 4.0);
                                            let sc = if is_cur {
                                                Color32::from_rgb(0x90, 0xEE, 0x90)
                                            } else {
                                                Color32::from_rgb(0x2E, 0x7D, 0x32)
                                            };
                                            ui.painter().line_segment([p1, p2], Stroke::new(2.0_f32, sc));
                                            ui.painter().line_segment([p2, p3], Stroke::new(2.0_f32, sc));
                                        }
                                        ui.painter().text(
                                            Pos2::new(rect.left() + 20.0, rect.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            format!("#{} {} ({})", r.id, r.title, r.category.label()),
                                            egui::FontId::proportional(11.0),
                                            fg,
                                        );
                                        if resp.clicked() {
                                            pick = Some(r.id);
                                        }
                                        if i % 2 == 1 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        });
                    ui.add_space(6.0);
                    if classic_button(ui, "Close").clicked() {
                        close_clicked = true;
                    }
                });
            if close_clicked {
                open = false;
            }
            if let Some(id) = pick {
                self.select_riddle(id);
                open = false;
            }
            self.show_index = open;
        }

        changed
    }
}
