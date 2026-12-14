use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Instant, UNIX_EPOCH};

use octoking_mod_search::filter::{extract_extension, FileKind};

const BATCH_SIZE: usize = 256;

#[derive(Debug, Clone)]
pub struct ExplorerEntry {
    pub path: PathBuf,
    pub name: String,
    pub name_lower: String,
    pub ext: String,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub kind: FileKind,
    pub size: u64,
    pub modified_secs: Option<u64>,
    pub created_secs: Option<u64>,
    pub readonly: bool,
    pub dims: Option<(u32, u32)>,
    pub dims_probed: bool,
}

impl ExplorerEntry {
    pub fn kind_label(&self) -> &'static str {
        if self.is_dir {
            "Folder"
        } else {
            self.kind.short_label()
        }
    }

    pub fn can_probe_media(&self) -> bool {
        !self.is_dir && self.kind.is_media()
    }
}

#[derive(Debug, Clone)]
pub enum FolderLoadMessage {
    Batch(Vec<ExplorerEntry>),
    Done {
        elapsed_ms: u64,
        cancelled: bool,
        error: Option<String>,
    },
}

pub struct FolderLoadHandle {
    pub rx: mpsc::Receiver<FolderLoadMessage>,
    pub cancel: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
}

impl FolderLoadHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn join(&mut self) {
        self.cancel();
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FolderLoadHandle {
    fn drop(&mut self) {
        self.join();
    }
}

/// Spawns a non-blocking background directory loader.
/// Never decodes or probes media files up front; classifies entries by extension only.
pub fn start_folder_load(dir: PathBuf, egui_ctx: Option<egui::Context>) -> FolderLoadHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    let join_handle = thread::spawn(move || {
        let start = Instant::now();
        let read_dir = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(err) => {
                let _ = tx.send(FolderLoadMessage::Done {
                    elapsed_ms: start.elapsed().as_millis() as u64,
                    cancelled: false,
                    error: Some(format!("Cannot open {}: {err}", dir.display())),
                });
                if let Some(ref ctx) = egui_ctx {
                    ctx.request_repaint();
                }
                return;
            }
        };

        let mut batch = Vec::with_capacity(BATCH_SIZE);
        let mut last_flush = Instant::now();
        let mut cancelled = false;

        for dir_entry_res in read_dir {
            if cancel_worker.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }

            let Ok(dir_entry) = dir_entry_res else {
                continue;
            };

            let path = dir_entry.path();
            let name = dir_entry.file_name().to_string_lossy().into_owned();
            let meta = dir_entry
                .metadata()
                .or_else(|_| fs::symlink_metadata(&path))
                .ok();

            let is_dir = meta
                .as_ref()
                .map(|m| m.is_dir())
                .unwrap_or_else(|| path.is_dir());
            let is_hidden = is_entry_hidden(&name, meta.as_ref());
            let ext = if is_dir {
                String::new()
            } else {
                extract_extension(&path)
            };
            let kind = if is_dir {
                FileKind::All
            } else {
                FileKind::classify(&ext)
            };
            let size = if is_dir {
                0
            } else {
                meta.as_ref().map(|m| m.len()).unwrap_or(0)
            };
            let modified_secs = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            let created_secs = meta
                .as_ref()
                .and_then(|m| m.created().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            let readonly = meta
                .as_ref()
                .map(|m| m.permissions().readonly())
                .unwrap_or(false);

            batch.push(ExplorerEntry {
                path,
                name_lower: name.to_ascii_lowercase(),
                name,
                ext,
                is_dir,
                is_hidden,
                kind,
                size,
                modified_secs,
                created_secs,
                readonly,
                dims: None,
                dims_probed: false,
            });

            if batch.len() >= BATCH_SIZE || last_flush.elapsed().as_millis() >= 45 {
                let to_send = std::mem::replace(&mut batch, Vec::with_capacity(BATCH_SIZE));
                if tx.send(FolderLoadMessage::Batch(to_send)).is_err() {
                    cancelled = true;
                    break;
                }
                last_flush = Instant::now();
                if let Some(ref ctx) = egui_ctx {
                    ctx.request_repaint();
                }
            }
        }

        if !cancelled && !batch.is_empty() {
            let _ = tx.send(FolderLoadMessage::Batch(batch));
        }

        let _ = tx.send(FolderLoadMessage::Done {
            elapsed_ms: start.elapsed().as_millis() as u64,
            cancelled,
            error: None,
        });
        if let Some(ref ctx) = egui_ctx {
            ctx.request_repaint();
        }
    });

    FolderLoadHandle {
        rx,
        cancel,
        join_handle: Some(join_handle),
    }
}

#[cfg(windows)]
fn is_entry_hidden(name: &str, meta: Option<&Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    let attr_hidden = meta
        .map(|m| (m.file_attributes() & FILE_ATTRIBUTE_HIDDEN) != 0)
        .unwrap_or(false);
    attr_hidden || name.starts_with('.')
}

#[cfg(not(windows))]
fn is_entry_hidden(name: &str, _meta: Option<&Metadata>) -> bool {
    name.starts_with('.')
}

#[derive(Debug, Clone)]
pub struct QuickAccessItem {
    pub label: String,
    pub path: PathBuf,
}

pub fn detect_quick_access() -> Vec<QuickAccessItem> {
    let mut out = Vec::new();
    let mut push_unique = |label: &str, path: Option<PathBuf>| {
        if let Some(p) = path {
            if p.exists() && !out.iter().any(|q: &QuickAccessItem| q.path == p) {
                out.push(QuickAccessItem {
                    label: label.to_string(),
                    path: p,
                });
            }
        }
    };

    push_unique("Home", dirs::home_dir());
    push_unique("Desktop", dirs::desktop_dir());
    push_unique("Documents", dirs::document_dir());
    push_unique("Downloads", dirs::download_dir());
    push_unique("Pictures", dirs::picture_dir());
    push_unique("Videos", dirs::video_dir());
    push_unique("Music", dirs::audio_dir());
    out
}

#[derive(Debug, Clone)]
pub struct DriveRoot {
    pub label: String,
    pub path: PathBuf,
}

pub fn detect_drives() -> Vec<DriveRoot> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        for letter in b'A'..=b'Z' {
            let ch = letter as char;
            let root = PathBuf::from(format!("{ch}:\\"));
            if root.exists() {
                drives.push(DriveRoot {
                    label: format!("{ch}:\\"),
                    path: root,
                });
            }
        }
        drives
    }
    #[cfg(not(windows))]
    {
        vec![DriveRoot {
            label: "/".to_string(),
            path: PathBuf::from("/"),
        }]
    }
}

pub fn default_start_dir() -> PathBuf {
    dirs::home_dir()
        .filter(|p| p.exists())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn format_breadcrumbs(path: &Path) -> Vec<(String, PathBuf)> {
    let mut crumbs = Vec::new();
    let mut acc = PathBuf::new();
    for comp in path.components() {
        acc.push(comp.as_os_str());
        let label = comp.as_os_str().to_string_lossy().into_owned();
        if label == "\\" || label == "/" {
            if let Some(last) = crumbs.last_mut() {
                let (ref mut prev_label, ref mut prev_path): &mut (String, PathBuf) = last;
                if !prev_label.ends_with('\\') && !prev_label.ends_with('/') {
                    prev_label.push_str(&label);
                }
                *prev_path = acc.clone();
                continue;
            }
        }
        crumbs.push((label, acc.clone()));
    }
    crumbs
}
