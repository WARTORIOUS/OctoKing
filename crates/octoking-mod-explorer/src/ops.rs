use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Local, TimeZone};
use octoking_mod_search::filter::{wildcard_match, FileKind};

use crate::fs_worker::ExplorerEntry;

pub const DEFAULT_COL_WIDTHS: [f32; 6] = [255.0, 68.0, 90.0, 90.0, 132.0, 175.0];
pub const COL_WIDTH_MIN: f32 = 48.0;
pub const COL_WIDTH_MAX: f32 = 1400.0;
pub const AUTO_FIT_CAP: f32 = 900.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardOp {
    Copy,
    Cut,
}

#[derive(Debug, Clone)]
pub struct FileClipboard {
    pub op: ClipboardOp,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    FileType,
    Kind,
    Size,
    Modified,
    MediaInfo,
}

impl SortColumn {
    pub const ALL: [(SortColumn, &'static str); 6] = [
        (SortColumn::Name, "Name"),
        (SortColumn::FileType, "Type"),
        (SortColumn::Kind, "Kind"),
        (SortColumn::Size, "Size"),
        (SortColumn::Modified, "Modified"),
        (SortColumn::MediaInfo, "Media / Info"),
    ];

    pub const TOOLBAR_OPTIONS: [(SortColumn, &'static str); 5] = [
        (SortColumn::Name, "Name"),
        (SortColumn::FileType, "File Type"),
        (SortColumn::Kind, "Kind"),
        (SortColumn::Size, "Size"),
        (SortColumn::Modified, "Modified"),
    ];

    pub fn toolbar_label(self) -> &'static str {
        match self {
            SortColumn::Name => "Name",
            SortColumn::FileType => "File Type",
            SortColumn::Kind => "Kind",
            SortColumn::Size => "Size",
            SortColumn::Modified => "Modified",
            SortColumn::MediaInfo => "Media / Info",
        }
    }
}

pub fn validate_entry_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Name cannot be empty.".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Invalid name.".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err("Name cannot contain path separators.".to_string());
    }
    #[cfg(windows)]
    {
        if trimmed.chars().any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')) {
            return Err("Name contains invalid filename characters.".to_string());
        }
    }
    Ok(trimmed.to_string())
}

fn split_stem_ext(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    if let Some(dot_idx) = name.rfind('.') {
        if dot_idx > 0 {
            return (&name[..dot_idx], &name[dot_idx..]);
        }
    }
    (name, "")
}

/// Generates a collision-safe destination path in `target_dir`.
/// If `target_dir.join(source_name)` is free, returns it; otherwise uses
/// `"name (Copy).ext"`, `"name (Copy 2).ext"`, `"name (Copy 3).ext"`, etc.
pub fn unique_copy_path(target_dir: &Path, source_name: &str, is_dir: bool) -> PathBuf {
    let direct = target_dir.join(source_name);
    if !direct.exists() {
        return direct;
    }

    let (stem, ext) = split_stem_ext(source_name, is_dir);
    let first_copy = target_dir.join(format!("{stem} (Copy){ext}"));
    if !first_copy.exists() {
        return first_copy;
    }

    let mut idx = 2usize;
    loop {
        let candidate = target_dir.join(format!("{stem} (Copy {idx}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
        idx += 1;
    }
}

fn check_not_inside_self(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Ok(());
    }
    let Ok(canon_src) = fs::canonicalize(src) else {
        return Ok(());
    };
    let dst_parent = dst.parent().unwrap_or(dst);
    if let Ok(canon_dst_parent) = fs::canonicalize(dst_parent) {
        if canon_dst_parent == canon_src || canon_dst_parent.starts_with(&canon_src) {
            return Err(format!(
                "Cannot copy or move '{}' into itself.",
                src.display()
            ));
        }
    }
    Ok(())
}

pub fn copy_entry_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.exists() {
        return Err(format!("Source does not exist: {}", src.display()));
    }
    check_not_inside_self(src, dst)?;

    if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("Failed creating {}: {e}", dst.display()))?;
        let entries =
            fs::read_dir(src).map_err(|e| format!("Failed reading {}: {e}", src.display()))?;
        for entry_res in entries {
            let entry = entry_res.map_err(|e| e.to_string())?;
            let child_src = entry.path();
            let child_dst = dst.join(entry.file_name());
            copy_entry_recursive(&child_src, &child_dst)?;
        }
        Ok(())
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
        }
        fs::copy(src, dst)
            .map(|_| ())
            .map_err(|e| format!("Failed copying {} -> {}: {e}", src.display(), dst.display()))
    }
}

pub fn move_entry(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.exists() {
        return Err(format!("Source does not exist: {}", src.display()));
    }
    if src == dst {
        return Ok(());
    }
    check_not_inside_self(src, dst)?;

    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }

    copy_entry_recursive(src, dst)?;
    delete_entry(src)
}

pub fn paste_entries(
    sources: &[PathBuf],
    op: ClipboardOp,
    dest_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    if !dest_dir.is_dir() {
        return Err(format!("Destination is not a folder: {}", dest_dir.display()));
    }

    let mut created = Vec::new();
    for src in sources {
        if !src.exists() {
            return Err(format!("Missing source: {}", src.display()));
        }
        let Some(file_name) = src.file_name().and_then(|n| n.to_str()) else {
            return Err(format!("Invalid source path: {}", src.display()));
        };

        if op == ClipboardOp::Cut && src.parent() == Some(dest_dir) {
            created.push(src.clone());
            continue;
        }

        let dst = match op {
            ClipboardOp::Copy => unique_copy_path(dest_dir, file_name, src.is_dir()),
            ClipboardOp::Cut => {
                let direct = dest_dir.join(file_name);
                if direct.exists() {
                    return Err(format!(
                        "'{}' already exists in '{}'.",
                        file_name,
                        dest_dir.display()
                    ));
                }
                direct
            }
        };
        match op {
            ClipboardOp::Copy => copy_entry_recursive(src, &dst)?,
            ClipboardOp::Cut => move_entry(src, &dst)?,
        }
        created.push(dst);
    }

    Ok(created)
}

pub fn create_new_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if !parent.is_dir() {
        return Err(format!("Parent folder does not exist: {}", parent.display()));
    }
    let clean = validate_entry_name(name)?;
    let target = parent.join(&clean);
    if target.exists() {
        return Err(format!("'{clean}' already exists."));
    }
    fs::create_dir(&target).map_err(|e| format!("Failed to create folder '{clean}': {e}"))?;
    Ok(target)
}

pub fn rename_entry(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("Item does not exist: {}", path.display()));
    }
    let clean = validate_entry_name(new_name)?;
    let old_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if clean == old_name {
        return Ok(path.to_path_buf());
    }

    let parent = path
        .parent()
        .ok_or_else(|| "Cannot rename root path.".to_string())?;
    let target = parent.join(&clean);

    let is_case_only_change = cfg!(windows) && clean.eq_ignore_ascii_case(old_name);
    if !is_case_only_change && target.exists() {
        return Err(format!("'{clean}' already exists."));
    }

    fs::rename(path, &target).map_err(|e| format!("Failed to rename to '{clean}': {e}"))?;
    Ok(target)
}

pub fn delete_entry(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Item does not exist: {}", path.display()));
    }
    if path.is_dir() {
        fs::remove_dir_all(path)
            .map_err(|e| format!("Failed to delete folder {}: {e}", path.display()))
    } else {
        fs::remove_file(path)
            .map_err(|e| format!("Failed to delete file {}: {e}", path.display()))
    }
}

pub fn matches_live_filter(entry: &ExplorerEntry, filter: &str, show_hidden: bool) -> bool {
    if !show_hidden && entry.is_hidden {
        return false;
    }
    let q = filter.trim();
    if q.is_empty() {
        return true;
    }
    if q.contains('*') || q.contains('?') {
        wildcard_match(q, &entry.name, false)
    } else {
        entry.name_lower.contains(&q.to_ascii_lowercase())
    }
}

pub fn sort_entries(
    entries: &mut [ExplorerEntry],
    col: SortColumn,
    asc: bool,
    folders_first: bool,
) {
    entries.sort_by(|a, b| {
        if folders_first && a.is_dir != b.is_dir {
            return if a.is_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }

        let ord = match col {
            SortColumn::Name => a.name_lower.cmp(&b.name_lower),
            SortColumn::FileType => a
                .ext
                .to_ascii_lowercase()
                .cmp(&b.ext.to_ascii_lowercase())
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            SortColumn::Kind => a
                .kind_label()
                .cmp(b.kind_label())
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            SortColumn::Size => a
                .size
                .cmp(&b.size)
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            SortColumn::Modified => a
                .modified_secs
                .cmp(&b.modified_secs)
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            SortColumn::MediaInfo => {
                let area = |e: &ExplorerEntry| -> u64 {
                    e.dims.map(|(w, h)| w as u64 * h as u64).unwrap_or(0)
                };
                area(a)
                    .cmp(&area(b))
                    .then_with(|| a.name_lower.cmp(&b.name_lower))
            }
        };

        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

pub fn clamp_col_width(width: f32) -> f32 {
    if !width.is_finite() {
        return COL_WIDTH_MIN;
    }
    width.clamp(COL_WIDTH_MIN, COL_WIDTH_MAX)
}

/// Normalizes saved column widths (supports legacy 5-column and current 6-column layouts).
pub fn normalize_col_widths(saved: &[f32]) -> [f32; 6] {
    match saved.len() {
        6 => [
            clamp_col_width(saved[0]),
            clamp_col_width(saved[1]),
            clamp_col_width(saved[2]),
            clamp_col_width(saved[3]),
            clamp_col_width(saved[4]),
            clamp_col_width(saved[5]),
        ],
        5 => [
            clamp_col_width(saved[0]),
            DEFAULT_COL_WIDTHS[1],
            clamp_col_width(saved[1]),
            clamp_col_width(saved[2]),
            clamp_col_width(saved[3]),
            clamp_col_width(saved[4]),
        ],
        _ => DEFAULT_COL_WIDTHS,
    }
}

fn lexical_normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(prefix) => {
                let raw = prefix.as_os_str().to_string_lossy();
                let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
                #[cfg(windows)]
                {
                    out.push(stripped.to_ascii_lowercase());
                }
                #[cfg(not(windows))]
                {
                    out.push(stripped);
                }
            }
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => {
                #[cfg(windows)]
                {
                    out.push(part.to_string_lossy().to_ascii_lowercase());
                }
                #[cfg(not(windows))]
                {
                    out.push(part);
                }
            }
        }
    }
    out
}

fn path_for_drop_cmp(path: &Path, prefer_canonical: bool) -> PathBuf {
    if prefer_canonical {
        if let Ok(canon) = fs::canonicalize(path) {
            return lexical_normalize_path(&canon);
        }
    }
    lexical_normalize_path(path)
}

/// Returns `true` if all `sources` can be moved/copied into `target_dir`.
/// Rejects empty sources, non-directory existing targets, dropping into self,
/// dropping into a descendant of any source, or dropping into the source's own parent.
pub fn can_drop_into(sources: &[PathBuf], target_dir: &Path) -> bool {
    if sources.is_empty() {
        return false;
    }
    if target_dir.exists() && !target_dir.is_dir() {
        return false;
    }

    let use_canonical = target_dir.exists() && sources.iter().all(|s| s.exists());
    let norm_target = path_for_drop_cmp(target_dir, use_canonical);

    for src in sources {
        let norm_src = path_for_drop_cmp(src, use_canonical);
        // Reject self or descendant
        if norm_target == norm_src || norm_target.starts_with(&norm_src) {
            return false;
        }
        // Reject same parent
        if norm_src.parent() == Some(norm_target.as_path()) {
            return false;
        }
    }

    true
}

pub fn format_type_cell(entry: &ExplorerEntry) -> String {
    if entry.is_dir {
        "Folder".to_string()
    } else if entry.ext.is_empty() {
        "File".to_string()
    } else {
        format!(".{}", entry.ext.to_ascii_lowercase())
    }
}

pub fn resize_col_width(current: f32, delta_x: f32) -> f32 {
    if !delta_x.is_finite() {
        return clamp_col_width(current);
    }
    clamp_col_width(current + delta_x)
}

pub fn compute_auto_fit_width(
    header_width: f32,
    cell_widths: impl IntoIterator<Item = f32>,
    padding: f32,
    cap: f32,
) -> f32 {
    let mut widest = if header_width.is_finite() {
        header_width.max(0.0)
    } else {
        0.0
    };
    for w in cell_widths {
        if w.is_finite() && w > widest {
            widest = w;
        }
    }
    let pad = if padding.is_finite() {
        padding.max(0.0)
    } else {
        0.0
    };
    let effective_cap = if cap.is_finite() {
        cap.clamp(COL_WIDTH_MIN, COL_WIDTH_MAX)
    } else {
        COL_WIDTH_MAX
    };
    clamp_col_width((widest + pad).min(effective_cap))
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_u64_with_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_size_detailed(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let exact = format_u64_with_commas(bytes);
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB ({exact} bytes)", b / GB)
    } else if b >= MB {
        format!("{:.2} MB ({exact} bytes)", b / MB)
    } else if b >= KB {
        format!("{:.2} KB ({exact} bytes)", b / KB)
    } else if bytes == 1 {
        "1 byte".to_string()
    } else {
        format!("{exact} bytes")
    }
}

pub fn format_timestamp(secs: Option<u64>) -> String {
    let Some(s) = secs else {
        return String::new();
    };
    let Some(dt) = Local.timestamp_opt(s as i64, 0).single() else {
        return String::new();
    };
    dt.format("%Y-%m-%d %H:%M").to_string()
}

pub fn format_timestamp_detailed(secs: Option<u64>) -> String {
    let Some(s) = secs else {
        return "Unknown".to_string();
    };
    let Some(dt) = Local.timestamp_opt(s as i64, 0).single() else {
        return "Unknown".to_string();
    };
    dt.format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn format_media_cell(entry: &ExplorerEntry) -> String {
    if entry.is_dir {
        return String::new();
    }
    if let Some((w, h)) = entry.dims {
        let orient = if w > h {
            "Landscape"
        } else if h > w {
            "Vertical/Shorts"
        } else {
            "Square"
        };
        format!("{w}x{h} {orient}")
    } else if entry.kind.is_media() && !entry.dims_probed {
        "...".to_string()
    } else {
        String::new()
    }
}

pub fn format_media_detail_summary(entry: &ExplorerEntry) -> Option<String> {
    if entry.is_dir || !entry.kind.is_media() {
        return None;
    }
    let Some((w, h)) = entry.dims else {
        return Some(if entry.dims_probed {
            "Media dimensions unavailable".to_string()
        } else {
            "Probing dimensions...".to_string()
        });
    };
    let orient = if w > h {
        "Landscape"
    } else if h > w {
        "Vertical / Shorts"
    } else {
        "Square"
    };
    let short_side = w.min(h);
    let tier = if short_side >= 2160 {
        "4K UHD"
    } else if short_side >= 1080 {
        "Full HD"
    } else if short_side >= 720 {
        "HD"
    } else {
        "SD"
    };
    Some(format!("{w} x {h} px | {orient} | {tier}"))
}

pub fn is_sound_studio_supported(ext: &str) -> bool {
    matches!(
        ext.trim_start_matches('.').to_ascii_lowercase().as_str(),
        "wav" | "mp3" | "flac" | "ogg" | "m4a" | "aac"
    )
}

pub fn is_image_viewer_supported(ext: &str) -> bool {
    matches!(
        ext.trim_start_matches('.').to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp"
    )
}

pub fn is_archive_supported(ext: &str) -> bool {
    ext.trim_start_matches('.').eq_ignore_ascii_case("zip")
}

pub fn is_text_previewable(ext: &str) -> bool {
    octoking_mod_search::filter::is_notepad_editable(ext)
        || matches!(
            FileKind::classify(ext),
            FileKind::Docs | FileKind::Code | FileKind::Spreadsheets
        ) && !matches!(
            ext.trim_start_matches('.').to_ascii_lowercase().as_str(),
            "xls" | "xlsx" | "ods" | "parquet" | "sqlite" | "db" | "numbers" | "doc" | "docx" | "odt" | "epub"
        )
}
