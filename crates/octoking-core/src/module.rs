use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::services::ServiceContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ModuleCategory {
    Accessories,
    Graphics,
    Documents,
    SystemTools,
    Productivity,
    AudioVideo,
    Development,
    Internet,
    Games,
}

impl ModuleCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Accessories => "Accessories",
            Self::Graphics => "Graphics",
            Self::Documents => "Documents",
            Self::SystemTools => "System Tools",
            Self::Productivity => "Productivity",
            Self::AudioVideo => "Audio & Video",
            Self::Development => "Development",
            Self::Internet => "Internet",
            Self::Games => "Games",
        }
    }

    pub const ALL: &'static [ModuleCategory] = &[
        Self::Accessories,
        Self::Graphics,
        Self::Documents,
        Self::SystemTools,
        Self::Productivity,
        Self::AudioVideo,
        Self::Development,
        Self::Internet,
        Self::Games,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    Octopus,
    Notepad,
    Paint,
    Search,
    Calculator,
    Explorer,
    Sound,
    ImageViewer,
    Archive,
    Player,
    Programs,
    Minesweeper,
    Solitaire,
    Sudoku,
    Puzzles,
    Chess,
    Reader,
    Credits,
    Folder,
    File,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModuleMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: ModuleCategory,
    pub icon: IconId,
    pub default_size: [f32; 2],
    pub supported_extensions: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleCommand {
    OpenModule {
        module_id: String,
        file: Option<PathBuf>,
    },
    OpenPathExternal(PathBuf),
    RevealInFolder(PathBuf),
    OpenUrl(String),
    ShowCredits,
    SetTitle(String),
    Notify {
        level: NotifyLevel,
        message: String,
    },
    RequestClose,
}

/// Core interface implemented by every OctoKing application tentacle.
pub trait OctoModule: Send {
    fn meta(&self) -> ModuleMeta;

    fn on_init(&mut self, _ctx: &mut ServiceContext) {}

    fn on_open_file(&mut self, _path: &Path, _ctx: &mut ServiceContext) -> Result<(), String> {
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext);

    fn on_shutdown(&mut self) {}

    fn has_unsaved_changes(&self) -> bool {
        false
    }
}

pub type ModuleFactory = Box<dyn Fn() -> Box<dyn OctoModule> + Send + Sync>;

pub struct ModuleDescriptor {
    pub meta: ModuleMeta,
    pub factory: ModuleFactory,
}

/// Central registry holding metadata and lazy factories for all OctoKing modules.
#[derive(Default)]
pub struct ModuleRegistry {
    descriptors: Vec<ModuleDescriptor>,
    instantiation_counts: HashMap<String, usize>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<F>(&mut self, meta: ModuleMeta, factory: F)
    where
        F: Fn() -> Box<dyn OctoModule> + Send + Sync + 'static,
    {
        if let Some(existing) = self.descriptors.iter_mut().find(|d| d.meta.id == meta.id) {
            existing.meta = meta;
            existing.factory = Box::new(factory);
        } else {
            self.descriptors.push(ModuleDescriptor {
                meta,
                factory: Box::new(factory),
            });
        }
    }

    pub fn all_meta(&self) -> Vec<ModuleMeta> {
        self.descriptors.iter().map(|d| d.meta.clone()).collect()
    }

    pub fn find_by_id(&self, id: &str) -> Option<&ModuleDescriptor> {
        let normalized = normalize_id_alias(id);
        self.descriptors
            .iter()
            .find(|d| d.meta.id.eq_ignore_ascii_case(normalized))
    }

    pub fn find_for_extension(&self, ext: &str) -> Option<ModuleMeta> {
        let clean = ext.trim_start_matches('.').to_ascii_lowercase();
        if clean.is_empty() {
            return None;
        }
        self.descriptors
            .iter()
            .find(|d| {
                d.meta
                    .supported_extensions
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(&clean))
            })
            .map(|d| d.meta.clone())
    }

    pub fn instantiate(&mut self, id: &str) -> Option<Box<dyn OctoModule>> {
        let normalized = normalize_id_alias(id).to_string();
        let idx = self
            .descriptors
            .iter()
            .position(|d| d.meta.id.eq_ignore_ascii_case(&normalized))?;
        let canonical_id = self.descriptors[idx].meta.id.to_string();
        let instance = (self.descriptors[idx].factory)();
        *self.instantiation_counts.entry(canonical_id).or_insert(0) += 1;
        Some(instance)
    }

    pub fn instantiation_count(&self, id: &str) -> usize {
        let normalized = normalize_id_alias(id);
        self.descriptors
            .iter()
            .find(|d| d.meta.id.eq_ignore_ascii_case(normalized))
            .and_then(|d| self.instantiation_counts.get(d.meta.id).copied())
            .unwrap_or_else(|| self.instantiation_counts.get(id).copied().unwrap_or(0))
    }
}

fn normalize_id_alias(id: &str) -> &str {
    if id.eq_ignore_ascii_case("calc") {
        "calculator"
    } else if id.eq_ignore_ascii_case("sound-recorder") || id.eq_ignore_ascii_case("recorder") {
        "sound"
    } else if id.eq_ignore_ascii_case("viewer") {
        "image-viewer"
    } else if id.eq_ignore_ascii_case("zip") {
        "archive"
    } else if id.eq_ignore_ascii_case("media")
        || id.eq_ignore_ascii_case("music")
        || id.eq_ignore_ascii_case("media-player")
        || id.eq_ignore_ascii_case("winamp")
    {
        "player"
    } else if id.eq_ignore_ascii_case("get-programs")
        || id.eq_ignore_ascii_case("more")
        || id.eq_ignore_ascii_case("more-programs")
        || id.eq_ignore_ascii_case("additional")
        || id.eq_ignore_ascii_case("pasteking")
        || id.eq_ignore_ascii_case("speakking")
    {
        "programs"
    } else if id.eq_ignore_ascii_case("mines") || id.eq_ignore_ascii_case("sweeper") {
        "minesweeper"
    } else if id.eq_ignore_ascii_case("klondike") || id.eq_ignore_ascii_case("cards") {
        "solitaire"
    } else if id.eq_ignore_ascii_case("suduku") {
        "sudoku"
    } else if id.eq_ignore_ascii_case("tim")
        || id.eq_ignore_ascii_case("tims-puzzles")
        || id.eq_ignore_ascii_case("riddles")
        || id.eq_ignore_ascii_case("nonogram")
        || id.eq_ignore_ascii_case("picross")
        || id.eq_ignore_ascii_case("mastermind")
    {
        "puzzles"
    } else if id.eq_ignore_ascii_case("octochess") || id.eq_ignore_ascii_case("king-chess") {
        "chess"
    } else {
        id
    }
}
