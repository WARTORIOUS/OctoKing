use octoking_core::ServiceContext;
use serde::{Deserialize, Serialize};

use crate::engine::{BoardConfig, MAX_HEIGHT, MAX_WIDTH, MIN_HEIGHT, MIN_MINES, MIN_WIDTH};

pub const PREFS_KEY: &str = "minesweeper_prefs";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DifficultyPreset {
    #[default]
    Beginner,
    Intermediate,
    Expert,
    Custom,
}

impl DifficultyPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Beginner => "Beginner",
            Self::Intermediate => "Intermediate",
            Self::Expert => "Expert",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BestScore {
    pub seconds: u32,
    pub name: String,
}

impl BestScore {
    pub fn new(seconds: u32, name: String) -> Self {
        let trimmed = name.trim();
        Self {
            seconds: seconds.min(999),
            name: if trimmed.is_empty() {
                "Player".to_string()
            } else {
                trimmed.chars().take(24).collect()
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BestTimes {
    #[serde(default)]
    pub beginner: Option<BestScore>,
    #[serde(default)]
    pub intermediate: Option<BestScore>,
    #[serde(default)]
    pub expert: Option<BestScore>,
}

impl BestTimes {
    pub fn get(&self, preset: DifficultyPreset) -> Option<&BestScore> {
        match preset {
            DifficultyPreset::Beginner => self.beginner.as_ref(),
            DifficultyPreset::Intermediate => self.intermediate.as_ref(),
            DifficultyPreset::Expert => self.expert.as_ref(),
            DifficultyPreset::Custom => None,
        }
    }

    pub fn is_new_best(&self, preset: DifficultyPreset, seconds: u32) -> bool {
        if preset == DifficultyPreset::Custom {
            return false;
        }
        let capped = seconds.min(999);
        match self.get(preset) {
            None => true,
            Some(existing) => capped < existing.seconds,
        }
    }

    pub fn record(&mut self, preset: DifficultyPreset, seconds: u32, name: String) {
        let score = BestScore::new(seconds, name);
        match preset {
            DifficultyPreset::Beginner => self.beginner = Some(score),
            DifficultyPreset::Intermediate => self.intermediate = Some(score),
            DifficultyPreset::Expert => self.expert = Some(score),
            DifficultyPreset::Custom => {}
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinesweeperPrefs {
    #[serde(default)]
    pub last_difficulty: DifficultyPreset,
    #[serde(default = "default_custom_width")]
    pub custom_width: usize,
    #[serde(default = "default_custom_height")]
    pub custom_height: usize,
    #[serde(default = "default_custom_mines")]
    pub custom_mines: usize,
    #[serde(default = "default_marks_enabled")]
    pub marks_enabled: bool,
    #[serde(default)]
    pub best_times: BestTimes,
}

fn default_custom_width() -> usize {
    12
}

fn default_custom_height() -> usize {
    12
}

fn default_custom_mines() -> usize {
    25
}

fn default_marks_enabled() -> bool {
    true
}

impl Default for MinesweeperPrefs {
    fn default() -> Self {
        Self {
            last_difficulty: DifficultyPreset::Beginner,
            custom_width: default_custom_width(),
            custom_height: default_custom_height(),
            custom_mines: default_custom_mines(),
            marks_enabled: default_marks_enabled(),
            best_times: BestTimes::default(),
        }
    }
}

impl MinesweeperPrefs {
    pub fn sanitize(&mut self) {
        let clamped = BoardConfig::clamped(
            self.custom_width.clamp(MIN_WIDTH, MAX_WIDTH),
            self.custom_height.clamp(MIN_HEIGHT, MAX_HEIGHT),
            self.custom_mines.max(MIN_MINES),
        );
        self.custom_width = clamped.width;
        self.custom_height = clamped.height;
        self.custom_mines = clamped.mines;
    }

    pub fn active_config(&self) -> BoardConfig {
        match self.last_difficulty {
            DifficultyPreset::Beginner => BoardConfig::beginner(),
            DifficultyPreset::Intermediate => BoardConfig::intermediate(),
            DifficultyPreset::Expert => BoardConfig::expert(),
            DifficultyPreset::Custom => {
                BoardConfig::clamped(self.custom_width, self.custom_height, self.custom_mines)
            }
        }
    }
}

pub fn load_prefs(ctx: &ServiceContext) -> MinesweeperPrefs {
    let mut prefs: MinesweeperPrefs = ctx.settings.get_module_pref(PREFS_KEY).unwrap_or_default();
    prefs.sanitize();
    prefs
}

pub fn save_prefs(ctx: &mut ServiceContext, prefs: &MinesweeperPrefs) {
    let _ = ctx.settings.set_module_pref(PREFS_KEY, prefs);
    let _ = ctx.settings.save();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_serde_round_trip() {
        let mut prefs = MinesweeperPrefs {
            last_difficulty: DifficultyPreset::Expert,
            custom_width: 20,
            custom_height: 15,
            custom_mines: 60,
            marks_enabled: false,
            best_times: BestTimes::default(),
        };
        prefs
            .best_times
            .record(DifficultyPreset::Beginner, 14, "Ada".to_string());
        prefs
            .best_times
            .record(DifficultyPreset::Expert, 128, "  Grace  ".to_string());

        let json = serde_json::to_string(&prefs).expect("serialize prefs");
        let decoded: MinesweeperPrefs = serde_json::from_str(&json).expect("deserialize prefs");

        assert_eq!(decoded.last_difficulty, DifficultyPreset::Expert);
        assert_eq!(decoded.custom_width, 20);
        assert_eq!(decoded.custom_height, 15);
        assert_eq!(decoded.custom_mines, 60);
        assert!(!decoded.marks_enabled);
        assert_eq!(
            decoded.best_times.beginner,
            Some(BestScore {
                seconds: 14,
                name: "Ada".to_string()
            })
        );
        assert_eq!(decoded.best_times.intermediate, None);
        assert_eq!(
            decoded.best_times.expert,
            Some(BestScore {
                seconds: 128,
                name: "Grace".to_string()
            })
        );
    }

    #[test]
    fn best_times_comparison_and_custom_ignored() {
        let mut times = BestTimes::default();
        assert!(times.is_new_best(DifficultyPreset::Beginner, 50));
        assert!(!times.is_new_best(DifficultyPreset::Custom, 1));

        times.record(DifficultyPreset::Beginner, 50, "".to_string());
        assert_eq!(times.beginner.as_ref().unwrap().name, "Player");
        assert!(!times.is_new_best(DifficultyPreset::Beginner, 50));
        assert!(!times.is_new_best(DifficultyPreset::Beginner, 51));
        assert!(times.is_new_best(DifficultyPreset::Beginner, 49));

        times.reset();
        assert!(times.beginner.is_none());
    }

    #[test]
    fn prefs_sanitize_clamps_out_of_range_custom() {
        let mut prefs = MinesweeperPrefs {
            custom_width: 99,
            custom_height: 2,
            custom_mines: 9999,
            ..Default::default()
        };
        prefs.sanitize();
        assert_eq!(prefs.custom_width, MAX_WIDTH);
        assert_eq!(prefs.custom_height, MIN_HEIGHT);
        assert_eq!(
            prefs.custom_mines,
            BoardConfig::max_mines(MAX_WIDTH, MIN_HEIGHT)
        );
    }
}
