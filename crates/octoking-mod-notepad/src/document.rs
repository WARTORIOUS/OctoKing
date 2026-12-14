use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    LossyUtf8,
}

impl TextEncoding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::LossyUtf8 => "UTF-8 (Lossy)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
        }
    }
}

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
const MAX_UNDO_SNAPSHOTS: usize = 200;

pub fn decode_bytes(bytes: &[u8]) -> (String, TextEncoding, LineEnding) {
    let (has_bom, payload) = if bytes.starts_with(UTF8_BOM) {
        (true, &bytes[UTF8_BOM.len()..])
    } else {
        (false, bytes)
    };

    let (raw_text, encoding) = match std::str::from_utf8(payload) {
        Ok(valid) => (
            valid.to_string(),
            if has_bom {
                TextEncoding::Utf8Bom
            } else {
                TextEncoding::Utf8
            },
        ),
        Err(_) => (
            String::from_utf8_lossy(payload).into_owned(),
            TextEncoding::LossyUtf8,
        ),
    };

    let line_ending = detect_line_ending(&raw_text);
    let normalized = normalize_line_endings(&raw_text);
    (normalized, encoding, line_ending)
}

pub fn encode_for_save(text: &str, encoding: TextEncoding, line_ending: LineEnding) -> Vec<u8> {
    let normalized = normalize_line_endings(text);
    let body = match line_ending {
        LineEnding::Lf => normalized,
        LineEnding::Crlf => normalized.replace('\n', "\r\n"),
    };

    let mut out = Vec::with_capacity(body.len() + UTF8_BOM.len());
    if encoding == TextEncoding::Utf8Bom {
        out.extend_from_slice(UTF8_BOM);
    }
    out.extend_from_slice(body.as_bytes());
    out
}

pub fn detect_line_ending(text: &str) -> LineEnding {
    if text.contains("\r\n") {
        LineEnding::Crlf
    } else if text.contains('\n') {
        LineEnding::Lf
    } else if cfg!(windows) {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

pub fn normalize_line_endings(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn char_to_byte_idx(text: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

pub fn byte_to_char_idx(text: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(text.len());
    text[..clamped].chars().count()
}

/// Computes 1-based `(line, column)` from a 0-based char offset in normalized text.
pub fn compute_line_col(text: &str, char_pos: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in text.chars().enumerate() {
        if idx >= char_pos {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Returns the 0-based char offset of the start of a 1-based line number.
pub fn line_start_char_idx(text: &str, target_line_1based: usize) -> usize {
    if target_line_1based <= 1 {
        return 0;
    }
    let mut current_line = 1usize;
    for (idx, ch) in text.chars().enumerate() {
        if ch == '\n' {
            current_line += 1;
            if current_line == target_line_1based {
                return idx + 1;
            }
        }
    }
    text.chars().count()
}

pub fn line_count(text: &str) -> usize {
    text.chars().filter(|&c| c == '\n').count() + 1
}

pub fn count_chars(text: &str) -> usize {
    text.chars().count()
}

pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Finds all non-overlapping occurrences of `query` in `text`, returning 0-based char ranges `(start, end)`.
pub fn find_all_matches(text: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }

    if case_sensitive {
        let mut matches = Vec::new();
        let mut byte_offset = 0usize;
        let mut char_offset = 0usize;
        while let Some(rel_byte) = text[byte_offset..].find(query) {
            let match_byte_start = byte_offset + rel_byte;
            let skipped_chars = text[byte_offset..match_byte_start].chars().count();
            let match_char_start = char_offset + skipped_chars;
            let query_chars = query.chars().count();
            let match_char_end = match_char_start + query_chars;
            matches.push((match_char_start, match_char_end));

            byte_offset = match_byte_start + query.len();
            char_offset = match_char_end;
        }
        return matches;
    }

    // Case-insensitive search mapping lowered chars back to original char indices.
    let query_lower: Vec<char> = query.chars().flat_map(|c| c.to_lowercase()).collect();
    if query_lower.is_empty() {
        return Vec::new();
    }

    let mut lowered_chars: Vec<(char, usize)> = Vec::new();
    for (orig_char_idx, ch) in text.chars().enumerate() {
        for lc in ch.to_lowercase() {
            lowered_chars.push((lc, orig_char_idx));
        }
    }

    let mut matches = Vec::new();
    let q_len = query_lower.len();
    let mut i = 0usize;
    while i + q_len <= lowered_chars.len() {
        let matched = (0..q_len).all(|k| lowered_chars[i + k].0 == query_lower[k]);
        if matched {
            let start_char = lowered_chars[i].1;
            let last_char = lowered_chars[i + q_len - 1].1;
            matches.push((start_char, last_char + 1));
            i += q_len;
        } else {
            i += 1;
        }
    }
    matches
}

pub fn find_next_match(
    text: &str,
    query: &str,
    from_char: usize,
    case_sensitive: bool,
    forward: bool,
) -> Option<(usize, usize)> {
    let matches = find_all_matches(text, query, case_sensitive);
    if matches.is_empty() {
        return None;
    }
    if forward {
        matches
            .iter()
            .copied()
            .find(|&(start, _)| start >= from_char)
            .or_else(|| matches.first().copied())
    } else {
        matches
            .iter()
            .rev()
            .copied()
            .find(|&(_, end)| end <= from_char)
            .or_else(|| matches.last().copied())
    }
}

pub fn replace_char_range(
    text: &mut String,
    range: (usize, usize),
    replacement: &str,
) -> (usize, usize) {
    let total_chars = text.chars().count();
    let start = range.0.min(range.1).min(total_chars);
    let end = range.0.max(range.1).min(total_chars);
    let start_b = char_to_byte_idx(text, start);
    let end_b = char_to_byte_idx(text, end);
    text.replace_range(start_b..end_b, replacement);
    let new_end = start + replacement.chars().count();
    (start, new_end)
}

pub fn replace_all_occurrences(
    text: &str,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
) -> (String, usize) {
    let matches = find_all_matches(text, query, case_sensitive);
    if matches.is_empty() {
        return (text.to_string(), 0);
    }

    let count = matches.len();
    let mut out = String::with_capacity(text.len());
    let mut last_byte = 0usize;
    let mut cur_char = 0usize;
    let mut cur_byte = 0usize;
    let mut char_iter = text.char_indices().peekable();

    let advance_to_char =
        |target: usize,
         cur_char: &mut usize,
         cur_byte: &mut usize,
         iter: &mut std::iter::Peekable<std::str::CharIndices<'_>>| {
            while *cur_char < target {
                if let Some((b, c)) = iter.next() {
                    *cur_byte = b + c.len_utf8();
                    *cur_char += 1;
                } else {
                    *cur_byte = text.len();
                    break;
                }
            }
            *cur_byte
        };

    for (start_c, end_c) in matches {
        let start_b = advance_to_char(start_c, &mut cur_char, &mut cur_byte, &mut char_iter);
        out.push_str(&text[last_byte..start_b]);
        out.push_str(replacement);
        let end_b = advance_to_char(end_c, &mut cur_char, &mut cur_byte, &mut char_iter);
        last_byte = end_b;
    }
    out.push_str(&text[last_byte..]);
    (out, count)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoSnapshot {
    pub text: String,
    pub cursor: (usize, usize),
}

#[derive(Debug, Clone, Default)]
pub struct UndoHistory {
    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
}

impl UndoHistory {
    pub fn push(&mut self, text: &str, cursor: (usize, usize)) {
        if let Some(last) = self.undo_stack.last() {
            if last.text == text {
                return;
            }
        }
        self.undo_stack.push(UndoSnapshot {
            text: text.to_string(),
            cursor,
        });
        if self.undo_stack.len() > MAX_UNDO_SNAPSHOTS {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self, current_text: &str, current_cursor: (usize, usize)) -> Option<UndoSnapshot> {
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(UndoSnapshot {
            text: current_text.to_string(),
            cursor: current_cursor,
        });
        Some(prev)
    }

    pub fn redo(&mut self, current_text: &str, current_cursor: (usize, usize)) -> Option<UndoSnapshot> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(UndoSnapshot {
            text: current_text.to_string(),
            cursor: current_cursor,
        });
        Some(next)
    }
}

pub struct DocumentTab {
    pub id: u64,
    pub untitled_num: usize,
    pub path: Option<PathBuf>,
    pub text: String,
    pub saved_text: String,
    pub dirty: bool,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub undo: UndoHistory,
    pub last_cursor: (usize, usize),
    pub pending_cursor: Option<(usize, usize)>,
}

impl DocumentTab {
    pub fn new_untitled(id: u64, untitled_num: usize) -> Self {
        Self {
            id,
            untitled_num,
            path: None,
            text: String::new(),
            saved_text: String::new(),
            dirty: false,
            encoding: TextEncoding::Utf8,
            line_ending: if cfg!(windows) {
                LineEnding::Crlf
            } else {
                LineEnding::Lf
            },
            undo: UndoHistory::default(),
            last_cursor: (0, 0),
            pending_cursor: None,
        }
    }

    pub fn load_from_path(id: u64, path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
        let (text, encoding, line_ending) = decode_bytes(&bytes);
        Ok(Self {
            id,
            untitled_num: 0,
            path: Some(path.to_path_buf()),
            saved_text: text.clone(),
            text,
            dirty: false,
            encoding,
            line_ending,
            undo: UndoHistory::default(),
            last_cursor: (0, 0),
            pending_cursor: Some((0, 0)),
        })
    }

    pub fn save_to_path(&mut self, path: &Path) -> Result<(), String> {
        let bytes = encode_for_save(&self.text, self.encoding, self.line_ending);
        fs::write(path, bytes).map_err(|e| format!("Failed to save '{}': {e}", path.display()))?;
        self.path = Some(path.to_path_buf());
        self.saved_text = self.text.clone();
        self.dirty = false;
        Ok(())
    }

    pub fn display_name(&self) -> String {
        if let Some(path) = self.path.as_ref() {
            path.file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| path.display().to_string())
        } else if self.untitled_num <= 1 {
            "Untitled".to_string()
        } else {
            format!("Untitled {}", self.untitled_num)
        }
    }

    pub fn is_empty_initial(&self) -> bool {
        self.path.is_none() && !self.dirty && self.text.is_empty()
    }

    pub fn apply_text_change(&mut self, prev_text: String, prev_cursor: (usize, usize)) {
        self.undo.push(&prev_text, prev_cursor);
        self.dirty = self.text != self.saved_text;
    }

    pub fn undo(&mut self) -> bool {
        if let Some(snap) = self.undo.undo(&self.text, self.last_cursor) {
            self.text = snap.text;
            self.dirty = self.text != self.saved_text;
            self.pending_cursor = Some(snap.cursor);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(snap) = self.undo.redo(&self.text, self.last_cursor) {
            self.text = snap.text;
            self.dirty = self.text != self.saved_text;
            self.pending_cursor = Some(snap.cursor);
            true
        } else {
            false
        }
    }
}
