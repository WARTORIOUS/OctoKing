use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    pub index: usize,
    pub name: String,
    pub is_dir: bool,
    pub uncompressed_size: u64,
    pub compressed_size: u64,
    pub modified_sort_key: u64,
    pub modified_display: String,
    pub compression_method: String,
    pub crc32: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ArchiveSummary {
    pub file_count: usize,
    pub folder_count: usize,
    pub total_uncompressed: u64,
    pub total_compressed: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractReport {
    pub files_extracted: usize,
    pub dirs_created: usize,
    pub bytes_extracted: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipCompressionLevel {
    Stored,
    Fast,
    Normal,
    Best,
}

impl ZipCompressionLevel {
    pub const ALL: &'static [ZipCompressionLevel] = &[
        ZipCompressionLevel::Stored,
        ZipCompressionLevel::Fast,
        ZipCompressionLevel::Normal,
        ZipCompressionLevel::Best,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Stored => "Stored (No Compression)",
            Self::Fast => "Fast (Level 1)",
            Self::Normal => "Normal (Level 6)",
            Self::Best => "Best (Level 9)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Stored => "Stored",
            Self::Fast => "Fast",
            Self::Normal => "Normal",
            Self::Best => "Best",
        }
    }

    pub fn to_zip_options(self) -> SimpleFileOptions {
        match self {
            Self::Stored => SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            Self::Fast => SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(1)),
            Self::Normal => SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(6)),
            Self::Best => SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(9)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StagingItem {
    pub source_path: PathBuf,
    pub archive_path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewTarget {
    ImageViewer,
    Notepad,
    External,
}

/// Strictly validates and sanitizes a relative archive path to prevent zip-slip (`..`),
/// rooted paths, Windows drive prefixes, UNC paths, NUL bytes, and alternate data streams.
pub fn sanitize_archive_rel_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() {
        return Err("Archive entry path is empty.".to_string());
    }
    if raw.contains('\0') {
        return Err("Archive entry contains NUL byte.".to_string());
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(format!("Unsafe rooted archive path rejected: '{raw}'"));
    }

    let normalized = raw.replace('\\', "/");
    let mut clean = PathBuf::new();
    for segment in normalized.split('/') {
        if segment.is_empty() {
            continue;
        }
        if segment == "." || segment == ".." {
            return Err(format!(
                "Unsafe path traversal segment '{segment}' rejected in '{raw}'"
            ));
        }
        if segment.contains(':') {
            return Err(format!(
                "Unsafe drive/stream colon rejected in '{raw}'"
            ));
        }
        clean.push(segment);
    }

    if clean.as_os_str().is_empty() {
        return Err(format!("Archive entry resolves to empty path: '{raw}'"));
    }
    Ok(clean)
}

/// Sanitizes a single filename for safe temporary Quick View extraction.
pub fn sanitize_preview_filename(entry_name: &str) -> Result<String, String> {
    let rel = sanitize_archive_rel_path(entry_name)?;
    let leaf = rel
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("Entry '{entry_name}' has no valid filename."))?;

    let sanitized: String = leaf
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();

    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        return Err(format!("Unsafe filename '{entry_name}'"));
    }
    Ok(sanitized)
}

pub fn compression_saved_percent(uncompressed: u64, compressed: u64) -> f64 {
    if uncompressed == 0 {
        return 0.0;
    }
    ((uncompressed as f64 - compressed as f64) / uncompressed as f64) * 100.0
}

pub fn format_ratio_cell(uncompressed: u64, compressed: u64, is_dir: bool) -> String {
    if is_dir || uncompressed == 0 {
        return "-".to_string();
    }
    let saved = compression_saved_percent(uncompressed, compressed);
    format!("{saved:.1}%")
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

pub fn inspect_zip(path: &Path) -> Result<(Vec<ArchiveEntry>, ArchiveSummary), String> {
    let file = File::open(path)
        .map_err(|e| format!("Failed to open archive '{}': {e}", path.display()))?;
    let mut archive = ZipArchive::new(BufReader::new(file))
        .map_err(|e| format!("Invalid ZIP archive '{}': {e}", path.display()))?;

    let mut entries = Vec::with_capacity(archive.len());
    let mut summary = ArchiveSummary::default();

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading entry #{i}: {e}"))?;
        let raw_name = entry.name().to_string();
        let is_dir = entry.is_dir() || raw_name.ends_with('/');
        let uncompressed = entry.size();
        let compressed = entry.compressed_size();

        if is_dir {
            summary.folder_count += 1;
        } else {
            summary.file_count += 1;
            summary.total_uncompressed = summary.total_uncompressed.saturating_add(uncompressed);
            summary.total_compressed = summary.total_compressed.saturating_add(compressed);
        }

        let (modified_sort_key, modified_display) = match entry.last_modified() {
            Some(dt) => {
                let y = dt.year() as u64;
                let m = dt.month() as u64;
                let d = dt.day() as u64;
                let hh = dt.hour() as u64;
                let mm = dt.minute() as u64;
                let ss = dt.second() as u64;
                let key = y * 10_000_000_000
                    + m * 100_000_000
                    + d * 1_000_000
                    + hh * 10_000
                    + mm * 100
                    + ss;
                let disp = format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}");
                (key, disp)
            }
            None => (0, "-".to_string()),
        };

        let compression_method = format!("{:?}", entry.compression());
        entries.push(ArchiveEntry {
            index: i,
            name: raw_name,
            is_dir,
            uncompressed_size: uncompressed,
            compressed_size: compressed,
            modified_sort_key,
            modified_display,
            compression_method,
            crc32: entry.crc32(),
        });
    }

    Ok((entries, summary))
}

pub fn extract_entries(
    zip_path: &Path,
    dest_dir: &Path,
    selected_indices: Option<&[usize]>,
) -> Result<ExtractReport, String> {
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Could not create destination '{}': {e}", dest_dir.display()))?;
    let dest_canon = fs::canonicalize(dest_dir)
        .map_err(|e| format!("Could not resolve destination '{}': {e}", dest_dir.display()))?;

    let file = File::open(zip_path)
        .map_err(|e| format!("Could not open '{}': {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(BufReader::new(file))
        .map_err(|e| format!("Invalid ZIP archive '{}': {e}", zip_path.display()))?;

    let indices: Vec<usize> = match selected_indices {
        Some(list) => {
            let mut seen = HashSet::new();
            list.iter()
                .copied()
                .filter(|idx| *idx < archive.len() && seen.insert(*idx))
                .collect()
        }
        None => (0..archive.len()).collect(),
    };

    let mut report = ExtractReport::default();

    for idx in indices {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Failed reading archive entry #{idx}: {e}"))?;
        let raw_name = entry.name().to_string();
        let is_dir = entry.is_dir() || raw_name.ends_with('/');
        let rel_path = sanitize_archive_rel_path(&raw_name)?;
        let out_path = dest_canon.join(&rel_path);

        if is_dir {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed creating directory '{}': {e}", out_path.display()))?;
            let out_canon = fs::canonicalize(&out_path)
                .map_err(|e| format!("Failed verifying directory '{}': {e}", out_path.display()))?;
            if !out_canon.starts_with(&dest_canon) {
                return Err(format!("Blocked path traversal for '{raw_name}'"));
            }
            report.dirs_created += 1;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!("Failed creating parent directory '{}': {e}", parent.display())
                })?;
                let parent_canon = fs::canonicalize(parent).map_err(|e| {
                    format!("Failed verifying parent directory '{}': {e}", parent.display())
                })?;
                if !parent_canon.starts_with(&dest_canon) {
                    return Err(format!("Blocked path traversal for '{raw_name}'"));
                }
            }

            let mut out_file = File::create(&out_path)
                .map_err(|e| format!("Failed creating file '{}': {e}", out_path.display()))?;
            let copied = io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Failed extracting '{raw_name}': {e}"))?;
            report.files_extracted += 1;
            report.bytes_extracted = report.bytes_extracted.saturating_add(copied);
        }
    }

    Ok(report)
}

pub fn extract_entry_for_preview(zip_path: &Path, entry_index: usize) -> Result<PathBuf, String> {
    let preview_dir = std::env::temp_dir().join("octoking_archive_preview");
    fs::create_dir_all(&preview_dir)
        .map_err(|e| format!("Could not create preview directory: {e}"))?;

    let file = File::open(zip_path)
        .map_err(|e| format!("Could not open '{}': {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(BufReader::new(file))
        .map_err(|e| format!("Invalid ZIP archive '{}': {e}", zip_path.display()))?;

    let mut entry = archive
        .by_index(entry_index)
        .map_err(|e| format!("Could not read entry #{entry_index}: {e}"))?;
    if entry.is_dir() || entry.name().ends_with('/') {
        return Err("Cannot Quick View a folder entry.".to_string());
    }

    let safe_name = sanitize_preview_filename(entry.name())?;
    let out_path = preview_dir.join(&safe_name);
    let mut out_file = File::create(&out_path)
        .map_err(|e| format!("Could not create preview file '{}': {e}", out_path.display()))?;
    io::copy(&mut entry, &mut out_file)
        .map_err(|e| format!("Could not extract preview file: {e}"))?;
    Ok(out_path)
}

pub fn classify_preview_target(path: &Path) -> PreviewTarget {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp"
    ) {
        return PreviewTarget::ImageViewer;
    }

    if matches!(
        ext.as_str(),
        "txt"
            | "md"
            | "markdown"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "rs"
            | "py"
            | "js"
            | "ts"
            | "tsx"
            | "jsx"
            | "html"
            | "htm"
            | "css"
            | "xml"
            | "csv"
            | "log"
            | "ini"
            | "cfg"
            | "conf"
            | "sh"
            | "bat"
            | "ps1"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "java"
            | "go"
            | "sql"
            | "svg"
            | "lock"
    ) {
        return PreviewTarget::Notepad;
    }

    PreviewTarget::External
}

pub fn collect_folder_for_staging(folder: &Path) -> Result<Vec<StagingItem>, String> {
    if !folder.is_dir() {
        return Err(format!("'{}' is not a folder.", folder.display()));
    }
    let root_name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "folder".to_string());

    let mut out = Vec::new();
    collect_folder_recursive(folder, &root_name, &mut out)?;
    out.sort_by(|a, b| a.archive_path.cmp(&b.archive_path));
    Ok(out)
}

fn collect_folder_recursive(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<StagingItem>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed reading folder '{}': {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if path.is_dir() {
            collect_folder_recursive(&path, &rel, out)?;
        } else if path.is_file() {
            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            out.push(StagingItem {
                source_path: path,
                archive_path: rel,
                size,
            });
        }
    }
    Ok(())
}

pub fn build_zip_from_staging(
    items: &[StagingItem],
    output_path: &Path,
    level: ZipCompressionLevel,
) -> Result<usize, String> {
    if items.is_empty() {
        return Err("Staging list is empty. Add files or folders first.".to_string());
    }
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("Failed creating output directory '{}': {e}", parent.display())
            })?;
        }
    }

    let file = File::create(output_path)
        .map_err(|e| format!("Failed creating ZIP '{}': {e}", output_path.display()))?;
    let mut writer = ZipWriter::new(BufWriter::new(file));
    let options = level.to_zip_options();

    let mut written = 0usize;
    let mut seen_names = HashSet::new();
    for item in items {
        let clean_rel = sanitize_archive_rel_path(&item.archive_path)?;
        let zip_name = clean_rel.to_string_lossy().replace('\\', "/");
        if !seen_names.insert(zip_name.clone()) {
            continue;
        }
        writer
            .start_file(&zip_name, options)
            .map_err(|e| format!("Failed adding '{zip_name}': {e}"))?;
        let mut src = File::open(&item.source_path)
            .map_err(|e| format!("Failed opening source '{}': {e}", item.source_path.display()))?;
        io::copy(&mut src, &mut writer)
            .map_err(|e| format!("Failed compressing '{zip_name}': {e}"))?;
        written += 1;
    }

    writer
        .finish()
        .map_err(|e| format!("Failed finalizing ZIP '{}': {e}", output_path.display()))?;
    Ok(written)
}
