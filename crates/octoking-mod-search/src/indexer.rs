use std::collections::VecDeque;
use std::fs;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::filter::{current_unix_secs, extract_extension, FileKind, SearchQuery};
use crate::media_probe;
use crate::scanner::SearchResultItem;

const INDEX_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IndexEntry {
    pub path: PathBuf,
    pub name: String,
    pub ext: String,
    pub size: u64,
    pub modified_secs: Option<u64>,
    pub dims: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderIndex {
    pub version: u32,
    pub root_path: PathBuf,
    pub include_subfolders: bool,
    pub created_secs: u64,
    pub entries: Vec<IndexEntry>,
}

#[derive(Debug, Clone)]
pub struct IndexMeta {
    pub entry_count: usize,
    pub created_secs: u64,
}

pub enum IndexMessage {
    Progress { scanned: usize, elapsed_ms: u64 },
    Done {
        index: FolderIndex,
        elapsed_ms: u64,
        cancelled: bool,
    },
    Error(String),
}

pub struct IndexBuildHandle {
    pub rx: mpsc::Receiver<IndexMessage>,
    pub cancel: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
}

impl IndexBuildHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn join(&mut self) {
        self.cancel();
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for IndexBuildHandle {
    fn drop(&mut self) {
        self.join();
    }
}

pub fn indexes_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("indexes")
}

pub fn index_file_path(data_dir: &Path, root: &Path, include_subfolders: bool) -> PathBuf {
    let hash = folder_key_hash(root, include_subfolders);
    indexes_dir(data_dir).join(format!("{hash:016x}.json"))
}

fn normalize_path_key(path: &Path) -> String {
    let mut s = path.to_string_lossy().replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

/// Deterministic FNV-1a 64-bit hash for `(root_path, include_subfolders)`.
pub fn folder_key_hash(root: &Path, include_subfolders: bool) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let prime: u64 = 0x100000001b3;
    let key = normalize_path_key(root);
    for byte in key.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(prime);
    }
    hash ^= if include_subfolders { 1 } else { 0 };
    hash = hash.wrapping_mul(prime);
    hash
}

pub fn save_index(data_dir: &Path, index: &FolderIndex) -> Result<PathBuf, String> {
    let dir = indexes_dir(data_dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = index_file_path(data_dir, &index.root_path, index.include_subfolders);
    let file = fs::File::create(&path).map_err(|e| e.to_string())?;
    let writer = BufWriter::with_capacity(64 * 1024, file);
    serde_json::to_writer(writer, index).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn load_index(
    data_dir: &Path,
    root: &Path,
    include_subfolders: bool,
) -> Option<FolderIndex> {
    let path = index_file_path(data_dir, root, include_subfolders);
    let file = fs::File::open(path).ok()?;
    let reader = BufReader::with_capacity(64 * 1024, file);
    let idx: FolderIndex = serde_json::from_reader(reader).ok()?;
    if idx.version != INDEX_VERSION {
        return None;
    }
    Some(idx)
}

pub fn delete_index(data_dir: &Path, root: &Path, include_subfolders: bool) -> bool {
    let path = index_file_path(data_dir, root, include_subfolders);
    if path.exists() {
        fs::remove_file(path).is_ok()
    } else {
        false
    }
}

struct WorkQueue {
    dirs: VecDeque<PathBuf>,
    active_workers: usize,
}

pub fn start_build_index(
    root: PathBuf,
    include_subfolders: bool,
    data_dir: PathBuf,
    egui_ctx: Option<egui::Context>,
) -> IndexBuildHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_clone = Arc::clone(&cancel);

    let join_handle = thread::spawn(move || {
        let start = Instant::now();
        if !root.exists() {
            let _ = tx.send(IndexMessage::Error(format!(
                "Folder does not exist: {}",
                root.display()
            )));
            if let Some(ref ctx) = egui_ctx {
                ctx.request_repaint();
            }
            return;
        }

        let entries = collect_index_entries(
            &root,
            include_subfolders,
            &cancel_clone,
            &|scanned| {
                let _ = tx.send(IndexMessage::Progress {
                    scanned,
                    elapsed_ms: start.elapsed().as_millis() as u64,
                });
                if let Some(ref ctx) = egui_ctx {
                    ctx.request_repaint();
                }
            },
        );

        let was_cancelled = cancel_clone.load(Ordering::Relaxed);
        let index = FolderIndex {
            version: INDEX_VERSION,
            root_path: root,
            include_subfolders,
            created_secs: current_unix_secs(),
            entries,
        };

        if !was_cancelled {
            if let Err(e) = save_index(&data_dir, &index) {
                let _ = tx.send(IndexMessage::Error(format!("Failed to save index: {e}")));
                if let Some(ref ctx) = egui_ctx {
                    ctx.request_repaint();
                }
                return;
            }
        }

        let _ = tx.send(IndexMessage::Done {
            index,
            elapsed_ms: start.elapsed().as_millis() as u64,
            cancelled: was_cancelled,
        });
        if let Some(ref ctx) = egui_ctx {
            ctx.request_repaint();
        }
    });

    IndexBuildHandle {
        rx,
        cancel,
        join_handle: Some(join_handle),
    }
}

pub fn build_index_sync(root: &Path, include_subfolders: bool) -> FolderIndex {
    let cancel = AtomicBool::new(false);
    let entries = collect_index_entries(root, include_subfolders, &cancel, &|_| {});
    FolderIndex {
        version: INDEX_VERSION,
        root_path: root.to_path_buf(),
        include_subfolders,
        created_secs: current_unix_secs(),
        entries,
    }
}

fn collect_index_entries(
    root: &Path,
    include_subfolders: bool,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(usize) + Send + Sync),
) -> Vec<IndexEntry> {
    let worker_count = if include_subfolders {
        thread::available_parallelism()
            .map(|n| n.get().clamp(2, 8))
            .unwrap_or(4)
    } else {
        1
    };

    let mut initial = VecDeque::new();
    initial.push_back(root.to_path_buf());

    let queue = Arc::new((
        Mutex::new(WorkQueue {
            dirs: initial,
            active_workers: 0,
        }),
        Condvar::new(),
    ));
    let scanned = Arc::new(AtomicUsize::new(0));
    let results = Arc::new(Mutex::new(Vec::<IndexEntry>::new()));

    thread::scope(|s| {
        for _ in 0..worker_count {
            let q = Arc::clone(&queue);
            let scanned_w = Arc::clone(&scanned);
            let results_w = Arc::clone(&results);
            s.spawn(move || {
                let mut local = Vec::with_capacity(256);
                let mut since_report = 0usize;
                let mut last_report = Instant::now();

                loop {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let dir = {
                        let (lock, cvar) = &*q;
                        let mut guard = lock.lock().unwrap();
                        loop {
                            if cancel.load(Ordering::Relaxed) {
                                cvar.notify_all();
                                break None;
                            }
                            if let Some(d) = guard.dirs.pop_front() {
                                guard.active_workers += 1;
                                break Some(d);
                            }
                            if guard.active_workers == 0 {
                                cvar.notify_all();
                                break None;
                            }
                            let (new_guard, _) = cvar
                                .wait_timeout(guard, std::time::Duration::from_millis(40))
                                .unwrap();
                            guard = new_guard;
                        }
                    };
                    let Some(dir) = dir else {
                        break;
                    };

                    let mut subdirs = Vec::new();
                    if let Ok(entries) = fs::read_dir(&dir) {
                        for entry in entries.flatten() {
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            let Ok(ft) = entry.file_type() else {
                                continue;
                            };
                            if ft.is_symlink() {
                                continue;
                            }
                            let path = entry.path();
                            if ft.is_dir() {
                                if include_subfolders {
                                    subdirs.push(path);
                                }
                                continue;
                            }
                            if !ft.is_file() {
                                continue;
                            }
                            let Ok(meta) = entry.metadata() else {
                                continue;
                            };
                            if meta.file_type().is_symlink() {
                                continue;
                            }

                            let name = entry.file_name().to_string_lossy().into_owned();
                            let ext = extract_extension(&path);
                            let size = meta.len();
                            let modified_secs = meta
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| d.as_secs());

                            let dims = if FileKind::classify(&ext).is_media() {
                                media_probe::probe_dimensions_with_ext(&path, &ext)
                            } else {
                                None
                            };

                            local.push(IndexEntry {
                                path,
                                name,
                                ext,
                                size,
                                modified_secs,
                                dims,
                            });

                            let total = scanned_w.fetch_add(1, Ordering::Relaxed) + 1;
                            since_report += 1;
                            if since_report >= 256 && last_report.elapsed().as_millis() >= 80 {
                                on_progress(total);
                                since_report = 0;
                                last_report = Instant::now();
                            }
                        }
                    }

                    if local.len() >= 512 {
                        let mut guard = results_w.lock().unwrap();
                        guard.append(&mut local);
                    }

                    {
                        let (lock, cvar) = &*q;
                        let mut guard = lock.lock().unwrap();
                        for sub in subdirs {
                            guard.dirs.push_back(sub);
                        }
                        guard.active_workers = guard.active_workers.saturating_sub(1);
                        cvar.notify_all();
                    }
                }

                if !local.is_empty() {
                    let mut guard = results_w.lock().unwrap();
                    guard.append(&mut local);
                }
            });
        }
    });

    Arc::try_unwrap(results).unwrap().into_inner().unwrap()
}

pub fn query_index(index: &FolderIndex, mut query: SearchQuery) -> Vec<SearchResultItem> {
    query.prepare();
    let now_secs = current_unix_secs();
    let needs_probe = query.needs_media_probe();

    let mut out = Vec::new();
    for entry in &index.entries {
        let full_path = entry.path.to_string_lossy();
        if !query.matches_fast(
            &entry.name,
            &full_path,
            &entry.ext,
            entry.size,
            entry.modified_secs,
            now_secs,
        ) {
            continue;
        }

        let dims = if needs_probe {
            let d = entry
                .dims
                .or_else(|| media_probe::probe_dimensions_with_ext(&entry.path, &entry.ext));
            if !query.matches_media_dims(d) {
                continue;
            }
            d
        } else {
            entry.dims
        };

        let folder = entry
            .path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        out.push(SearchResultItem {
            path: entry.path.clone(),
            name: entry.name.clone(),
            folder,
            ext: entry.ext.clone(),
            kind: FileKind::classify(&entry.ext),
            size: entry.size,
            modified_secs: entry.modified_secs,
            dims,
            dims_probed: dims.is_some(),
        });
    }
    out
}
