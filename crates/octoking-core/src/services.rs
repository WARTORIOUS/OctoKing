use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::module::{ModuleCommand, NotifyLevel};

/// Lazy clipboard wrapper around `arboard::Clipboard` that fails gracefully in headless setups.
#[derive(Default)]
pub struct ClipboardService {
    inner: Option<arboard::Clipboard>,
    init_attempted: bool,
}

impl ClipboardService {
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_init(&mut self) -> Option<&mut arboard::Clipboard> {
        if !self.init_attempted {
            self.init_attempted = true;
            self.inner = arboard::Clipboard::new().ok();
        }
        self.inner.as_mut()
    }

    pub fn get_text(&mut self) -> Option<String> {
        self.ensure_init()?.get_text().ok()
    }

    pub fn set_text(&mut self, text: &str) -> Result<(), String> {
        let cb = self
            .ensure_init()
            .ok_or_else(|| "System clipboard is unavailable".to_string())?;
        cb.set_text(text.to_string()).map_err(|e| e.to_string())
    }

    pub fn get_image_rgba(&mut self) -> Option<(usize, usize, Vec<u8>)> {
        let img = self.ensure_init()?.get_image().ok()?;
        Some((img.width, img.height, img.bytes.into_owned()))
    }

    pub fn set_image_rgba(
        &mut self,
        width: usize,
        height: usize,
        rgba: &[u8],
    ) -> Result<(), String> {
        let cb = self
            .ensure_init()
            .ok_or_else(|| "System clipboard is unavailable".to_string())?;
        let img = arboard::ImageData {
            width,
            height,
            bytes: std::borrow::Cow::Borrowed(rgba),
        };
        cb.set_image(img).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedSettings {
    #[serde(default)]
    pinned_modules: Vec<String>,
    #[serde(default = "default_theme_id")]
    theme_id: String,
    #[serde(default)]
    recent_files: Vec<PathBuf>,
    #[serde(default)]
    module_prefs: HashMap<String, serde_json::Value>,
}

fn default_theme_id() -> String {
    "classic-teal".to_string()
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            pinned_modules: vec!["notepad".to_string(), "calculator".to_string()],
            theme_id: default_theme_id(),
            recent_files: Vec::new(),
            module_prefs: HashMap::new(),
        }
    }
}

/// Persistent settings store supporting portable mode (`portable.flag` or `octoking_data` beside the executable).
#[derive(Debug, Clone)]
pub struct SettingsStore {
    data_dir: PathBuf,
    pub pinned_modules: Vec<String>,
    pub theme_id: String,
    pub recent_files: Vec<PathBuf>,
    pub module_prefs: HashMap<String, serde_json::Value>,
}

impl SettingsStore {
    pub fn detect_data_dir() -> PathBuf {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                let flag = exe_dir.join("portable.flag");
                let portable_dir = exe_dir.join("octoking_data");
                if flag.exists() || portable_dir.is_dir() {
                    return portable_dir;
                }
            }
        }
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("OctoKing")
    }

    pub fn load_default_location() -> Self {
        Self::load_or_default(Self::detect_data_dir())
    }

    pub fn load_or_default(data_dir: PathBuf) -> Self {
        let path = data_dir.join("settings.json");
        let persisted = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedSettings>(&raw).ok())
            .unwrap_or_default();

        Self {
            data_dir,
            pinned_modules: persisted.pinned_modules,
            theme_id: persisted.theme_id,
            recent_files: persisted.recent_files,
            module_prefs: persisted.module_prefs,
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn save(&self) -> Result<(), String> {
        fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        let path = self.data_dir.join("settings.json");
        let persisted = PersistedSettings {
            pinned_modules: self.pinned_modules.clone(),
            theme_id: self.theme_id.clone(),
            recent_files: self.recent_files.clone(),
            module_prefs: self.module_prefs.clone(),
        };
        let json = serde_json::to_string_pretty(&persisted).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())
    }

    pub fn add_recent_file(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(20);
    }

    pub fn is_pinned(&self, module_id: &str) -> bool {
        self.pinned_modules.iter().any(|id| id == module_id)
    }

    pub fn toggle_pin(&mut self, module_id: &str) -> bool {
        if let Some(pos) = self.pinned_modules.iter().position(|id| id == module_id) {
            self.pinned_modules.remove(pos);
            false
        } else {
            self.pinned_modules.push(module_id.to_string());
            true
        }
    }

    pub fn get_module_pref<T: serde::de::DeserializeOwned>(&self, module_id: &str) -> Option<T> {
        let value = self.module_prefs.get(module_id)?;
        serde_json::from_value(value.clone()).ok()
    }

    pub fn set_module_pref<T: serde::Serialize>(
        &mut self,
        module_id: &str,
        value: &T,
    ) -> Result<(), String> {
        let json = serde_json::to_value(value).map_err(|e| e.to_string())?;
        self.module_prefs.insert(module_id.to_string(), json);
        Ok(())
    }
}

/// Shared services passed to modules during lifecycle hooks and UI rendering.
pub struct ServiceContext {
    pub egui_ctx: egui::Context,
    pub settings: SettingsStore,
    clipboard: ClipboardService,
    commands: Vec<ModuleCommand>,
}

impl ServiceContext {
    pub fn new(egui_ctx: egui::Context, settings: SettingsStore) -> Self {
        Self {
            egui_ctx,
            settings,
            clipboard: ClipboardService::new(),
            commands: Vec::new(),
        }
    }

    pub fn clipboard_get_text(&mut self) -> Option<String> {
        self.clipboard.get_text()
    }

    pub fn clipboard_set_text(&mut self, text: &str) -> Result<(), String> {
        self.clipboard.set_text(text)
    }

    pub fn clipboard_get_image_rgba(&mut self) -> Option<(usize, usize, Vec<u8>)> {
        self.clipboard.get_image_rgba()
    }

    pub fn clipboard_set_image_rgba(
        &mut self,
        width: usize,
        height: usize,
        rgba: &[u8],
    ) -> Result<(), String> {
        self.clipboard.set_image_rgba(width, height, rgba)
    }

    pub fn open_file(&self, title: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        for (name, exts) in filters {
            dialog = dialog.add_filter(*name, exts);
        }
        dialog.pick_file()
    }

    pub fn save_file(
        &self,
        title: &str,
        default_name: &str,
        filters: &[(&str, &[&str])],
    ) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if !default_name.is_empty() {
            dialog = dialog.set_file_name(default_name);
        }
        for (name, exts) in filters {
            dialog = dialog.add_filter(*name, exts);
        }
        dialog.save_file()
    }

    pub fn pick_folder(&self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title(title).pick_folder()
    }

    pub fn push_command(&mut self, cmd: ModuleCommand) {
        self.commands.push(cmd);
    }

    pub fn notify_info(&mut self, msg: impl Into<String>) {
        self.commands.push(ModuleCommand::Notify {
            level: NotifyLevel::Info,
            message: msg.into(),
        });
    }

    pub fn notify_warn(&mut self, msg: impl Into<String>) {
        self.commands.push(ModuleCommand::Notify {
            level: NotifyLevel::Warn,
            message: msg.into(),
        });
    }

    pub fn notify_error(&mut self, msg: impl Into<String>) {
        self.commands.push(ModuleCommand::Notify {
            level: NotifyLevel::Error,
            message: msg.into(),
        });
    }

    pub fn take_commands(&mut self) -> Vec<ModuleCommand> {
        std::mem::take(&mut self.commands)
    }
}
