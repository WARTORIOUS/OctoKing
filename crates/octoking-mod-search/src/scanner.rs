use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Instant, UNIX_EPOCH};

use crate::filter::{current_unix_secs, extract_extension, FileKind, SearchQuery};
use crate::media_probe;

#[derive(Debug, Clone)]
pub struct SearchResultItem {
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    pub ext: String,
    pub kind: FileKind,
    pub size: u64,
    pub modified_secs: Option<u64>,
    pub dims: Option<(u32, u32)>,
    pub dims_probed: bool,
}

#[derive(Debug, Clone)]
pub enum ScanMessage {
    Batch(Vec<SearchResultItem>),
    Progress {
        scanned_files: usize,
        matched_files: usize,
        elapsed_ms: u64,
    },
    Done {
        scanned_files: usize,
        matched_files: usize,
        elapsed_ms: u64,
        cancelled: bool,
    },
}

pub struct ScanHandle {
    pub rx: mpsc::Receiver<ScanMessage>,
    pub cancel: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
}

impl ScanHandle {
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

impl Drop for ScanHandle {
    fn drop(&mut self) {
        self.join();
    }
}

struct WorkQueue {
    dirs: VecDeque<PathBuf>,
    active_workers: usize,
}

/// Starts a multi-threaded directory scan streaming `ScanMessage` updates over an `mpsc` channel.
pub fn start_scan(
    root: PathBuf,
    mut query: SearchQuery,
    egui_ctx: Option<egui::Context>,
) -> ScanHandle {
    query.prepare();
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_clone = Arc::clone(&cancel);

    let join_handle = thread::spawn(move || {
        let start = Instant::now();
        let now_secs = current_unix_secs();
        let scanned = Arc::new(AtomicUsize::new(0));
        let matched = Arc::new(AtomicUsize::new(0));

        if !root.exists() {
            let _ = tx.send(ScanMessage::Done {
                scanned_files: 0,
                matched_files: 0,
                elapsed_ms: 0,
                cancelled: false,
            });
            if let Some(ref ctx) = egui_ctx {
                ctx.request_repaint();
            }
            return;
        }

        let worker_count = if query.include_subfolders {
            thread::available_parallelism()
                .map(|n| n.get().clamp(2, 8))
                .unwrap_or(4)
        } else {
            1
        };

        let mut initial_dirs = VecDeque::new();
        initial_dirs.push_back(root);

        let queue = Arc::new((
            Mutex::new(WorkQueue {
                dirs: initial_dirs,
                active_workers: 0,
            }),
            Condvar::new(),
        ));

        let query = Arc::new(query);
        let mut workers = Vec::with_capacity(worker_count);

        for _ in 0..worker_count {
            let q = Arc::clone(&queue);
            let tx_w = tx.clone();
            let cancel_w = Arc::clone(&cancel_clone);
            let query_w = Arc::clone(&query);
            let scanned_w = Arc::clone(&scanned);
            let matched_w = Arc::clone(&matched);
            let ctx_w = egui_ctx.clone();

            workers.push(thread::spawn(move || {
                let mut local_batch: Vec<SearchResultItem> = Vec::with_capacity(64);
                let mut last_flush = Instant::now();
                let mut local_scanned_since_report = 0usize;

                loop {
                    if cancel_w.load(Ordering::Relaxed) {
                        break;
                    }

                    let dir = {
                        let (lock, cvar) = &*q;
                        let mut guard = lock.lock().unwrap();
                        loop {
                            if cancel_w.load(Ordering::Relaxed) {
                                cvar.notify_all();
                                return;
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

                    let mut discovered_subdirs = Vec::new();
                    if let Ok(entries) = fs::read_dir(&dir) {
                        let folder_str = dir.to_string_lossy().into_owned();
                        for entry in entries.flatten() {
                            if cancel_w.load(Ordering::Relaxed) {
                                break;
                            }

                            let Ok(ft) = entry.file_type() else {
                                continue;
                            };
                            // Skip symlinks and NTFS junctions to avoid cycles
                            if ft.is_symlink() {
                                continue;
                            }

                            let entry_path = entry.path();
                            if ft.is_dir() {
                                if query_w.include_subfolders {
                                    discovered_subdirs.push(entry_path);
                                }
                                continue;
                            }

                            if !ft.is_file() {
                                continue;
                            }

                            let total_scanned = scanned_w.fetch_add(1, Ordering::Relaxed) + 1;
                            local_scanned_since_report += 1;

                            let name = entry.file_name().to_string_lossy().into_owned();
                            let ext = extract_extension(&entry_path);
                            let full_path_str = entry_path.to_string_lossy().into_owned();

                            let Ok(meta) = entry.metadata() else {
                                continue;
                            };
                            if meta.file_type().is_symlink() {
                                continue;
                            }

                            let size = meta.len();
                            let modified_secs = meta
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| d.as_secs());

                            if query_w.matches_fast(
                                &name,
                                &full_path_str,
                                &ext,
                                size,
                                modified_secs,
                                now_secs,
                            ) {
                                let kind = FileKind::classify(&ext);
                                let (dims, dims_probed) = if query_w.needs_media_probe() {
                                    let probed = media_probe::probe_dimensions_with_ext(
                                        &entry_path,
                                        &ext,
                                    );
                                    if !query_w.matches_media_dims(probed) {
                                        continue;
                                    }
                                    (probed, true)
                                } else {
                                    (None, false)
                                };

                                matched_w.fetch_add(1, Ordering::Relaxed);
                                local_batch.push(SearchResultItem {
                                    path: entry_path,
                                    name,
                                    folder: folder_str.clone(),
                                    ext,
                                    kind,
                                    size,
                                    modified_secs,
                                    dims,
                                    dims_probed,
                                });

                                if local_batch.len() >= 64
                                    || last_flush.elapsed().as_millis() >= 60
                                {
                                    let batch = std::mem::replace(
                                        &mut local_batch,
                                        Vec::with_capacity(64),
                                    );
                                    let _ = tx_w.send(ScanMessage::Batch(batch));
                                    let _ = tx_w.send(ScanMessage::Progress {
                                        scanned_files: total_scanned,
                                        matched_files: matched_w.load(Ordering::Relaxed),
                                        elapsed_ms: start.elapsed().as_millis() as u64,
                                    });
                                    if let Some(ref ctx) = ctx_w {
                                        ctx.request_repaint();
                                    }
                                    last_flush = Instant::now();
                                    local_scanned_since_report = 0;
                                }
                            } else if local_scanned_since_report >= 512
                                && last_flush.elapsed().as_millis() >= 80
                            {
                                let _ = tx_w.send(ScanMessage::Progress {
                                    scanned_files: total_scanned,
                                    matched_files: matched_w.load(Ordering::Relaxed),
                                    elapsed_ms: start.elapsed().as_millis() as u64,
                                });
                                if let Some(ref ctx) = ctx_w {
                                    ctx.request_repaint();
                                }
                                last_flush = Instant::now();
                                local_scanned_since_report = 0;
                            }
                        }
                    }

                    {
                        let (lock, cvar) = &*q;
                        let mut guard = lock.lock().unwrap();
                        for sub in discovered_subdirs {
                            guard.dirs.push_back(sub);
                        }
                        guard.active_workers = guard.active_workers.saturating_sub(1);
                        cvar.notify_all();
                    }
                }

                if !local_batch.is_empty() {
                    let _ = tx_w.send(ScanMessage::Batch(local_batch));
                    if let Some(ref ctx) = ctx_w {
                        ctx.request_repaint();
                    }
                }
            }));
        }

        for w in workers {
            let _ = w.join();
        }

        let _ = tx.send(ScanMessage::Done {
            scanned_files: scanned.load(Ordering::Relaxed),
            matched_files: matched.load(Ordering::Relaxed),
            elapsed_ms: start.elapsed().as_millis() as u64,
            cancelled: cancel_clone.load(Ordering::Relaxed),
        });
        if let Some(ref ctx) = egui_ctx {
            ctx.request_repaint();
        }
    });

    ScanHandle {
        rx,
        cancel,
        join_handle: Some(join_handle),
    }
}

/// Runs a scan synchronously and returns all matched items. Useful for tests and scripting.
pub fn scan_sync(root: &Path, query: SearchQuery) -> Vec<SearchResultItem> {
    let mut handle = start_scan(root.to_path_buf(), query, None);
    let mut results = Vec::new();
    while let Ok(msg) = handle.rx.recv() {
        match msg {
            ScanMessage::Batch(mut batch) => results.append(&mut batch),
            ScanMessage::Done { .. } => break,
            ScanMessage::Progress { .. } => {}
        }
    }
    handle.join();
    results
}
