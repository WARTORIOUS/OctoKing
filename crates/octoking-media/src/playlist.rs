use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a", "aac", "wma", "opus"];
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "wmv", "flv", "m4v", "ts", "mpg", "mpeg",
];
pub const PLAYLIST_EXTENSIONS: &[&str] = &["m3u", "m3u8"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub target: String,
    pub title: String,
    pub is_url: bool,
    pub duration_secs: Option<f64>,
}

impl PlaylistEntry {
    pub fn from_path(path: &Path) -> Self {
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        Self {
            target: path.to_string_lossy().into_owned(),
            title,
            is_url: false,
            duration_secs: None,
        }
    }

    pub fn from_url(url: &str) -> Self {
        let title = url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(url)
            .to_string();
        Self {
            target: url.trim().to_string(),
            title,
            is_url: true,
            duration_secs: None,
        }
    }
}

pub fn is_audio_extension(ext: &str) -> bool {
    let clean = ext.trim_start_matches('.').to_ascii_lowercase();
    AUDIO_EXTENSIONS.iter().any(|e| *e == clean)
}

pub fn is_video_extension(ext: &str) -> bool {
    let clean = ext.trim_start_matches('.').to_ascii_lowercase();
    VIDEO_EXTENSIONS.iter().any(|e| *e == clean)
}

pub fn is_playlist_extension(ext: &str) -> bool {
    let clean = ext.trim_start_matches('.').to_ascii_lowercase();
    PLAYLIST_EXTENSIONS.iter().any(|e| *e == clean)
}

pub fn is_media_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| is_audio_extension(ext) || is_video_extension(ext))
}

/// Parses an `.m3u` or `.m3u8` playlist resolving relative paths against the playlist folder.
pub fn parse_m3u(content: &str, base_dir: Option<&Path>) -> Vec<PlaylistEntry> {
    let mut entries = Vec::new();
    let mut pending_title: Option<String> = None;
    let mut pending_dur: Option<f64> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let mut parts = rest.splitn(2, ',');
            let dur_part = parts.next().unwrap_or("").trim();
            if let Ok(sec) = dur_part.parse::<f64>() {
                if sec >= 0.0 {
                    pending_dur = Some(sec);
                }
            }
            if let Some(title) = parts.next() {
                let clean = title.trim();
                if !clean.is_empty() {
                    pending_title = Some(clean.to_string());
                }
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        let is_url = line.contains("://");
        let target = if is_url {
            line.to_string()
        } else {
            let p = Path::new(line);
            if p.is_relative() {
                if let Some(dir) = base_dir {
                    dir.join(p).to_string_lossy().into_owned()
                } else {
                    line.to_string()
                }
            } else {
                line.to_string()
            }
        };

        let title = pending_title.take().unwrap_or_else(|| {
            if is_url {
                PlaylistEntry::from_url(&target).title
            } else {
                Path::new(&target)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&target)
                    .to_string()
            }
        });

        entries.push(PlaylistEntry {
            target,
            title,
            is_url,
            duration_secs: pending_dur.take(),
        });
    }

    entries
}

pub fn serialize_m3u(entries: &[PlaylistEntry]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for entry in entries {
        let dur = entry.duration_secs.map(|d| d.round() as i64).unwrap_or(-1);
        out.push_str(&format!("#EXTINF:{},{}\n", dur, entry.title));
        out.push_str(&entry.target);
        out.push('\n');
    }
    out
}

pub fn load_m3u_file(path: &Path) -> Result<Vec<PlaylistEntry>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Failed to read playlist: {e}"))?;
    Ok(parse_m3u(&text, path.parent()))
}

pub fn save_m3u_file(path: &Path, entries: &[PlaylistEntry]) -> Result<(), String> {
    let text = serialize_m3u(entries);
    fs::write(path, text).map_err(|e| format!("Failed to save playlist: {e}"))
}

/// Recursively collects media files in `folder`, skipping symlinks to avoid cycles.
pub fn scan_media_folder(folder: &Path) -> Vec<PlaylistEntry> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    let mut visited = HashSet::new();

    while let Some(dir) = stack.pop() {
        let canonical = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !visited.insert(canonical) {
            continue;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            let Ok(ft) = item.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let p = item.path();
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() && is_media_path(&p) {
                paths.push(p);
            }
        }
    }

    paths.sort_by(|a, b| {
        a.to_string_lossy()
            .to_ascii_lowercase()
            .cmp(&b.to_string_lossy().to_ascii_lowercase())
    });
    paths.into_iter().map(|p| PlaylistEntry::from_path(&p)).collect()
}

/// Picks a deterministic-next pseudo-random index distinct from `current` when `len > 1`.
pub fn pick_shuffle_index(len: usize, current: Option<usize>, seed: u64) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if len == 1 {
        return Some(0);
    }
    let mixed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let mut idx = (mixed as usize) % len;
    if Some(idx) == current {
        idx = (idx + 1) % len;
    }
    Some(idx)
}
