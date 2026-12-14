use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// High-level file category filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FileKind {
    #[default]
    All,
    Images,
    Videos,
    Audio,
    AllDocuments,
    Docs,
    Pdfs,
    Spreadsheets,
    Archives,
    Code,
    Executables,
}

impl FileKind {
    pub const ALL: &'static [FileKind] = &[
        FileKind::All,
        FileKind::Images,
        FileKind::Videos,
        FileKind::Audio,
        FileKind::AllDocuments,
        FileKind::Docs,
        FileKind::Pdfs,
        FileKind::Spreadsheets,
        FileKind::Archives,
        FileKind::Code,
        FileKind::Executables,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All Files",
            Self::Images => "Images",
            Self::Videos => "Movies / Videos",
            Self::Audio => "Music / Audio",
            Self::AllDocuments => "All Documents",
            Self::Docs => "Docs (Word/Text/MD)",
            Self::Pdfs => "PDFs",
            Self::Spreadsheets => "Spreadsheets / Data",
            Self::Archives => "Archives",
            Self::Code => "Code / Dev",
            Self::Executables => "Executables",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => "File",
            Self::Images => "Image",
            Self::Videos => "Video",
            Self::Audio => "Audio",
            Self::AllDocuments => "Document",
            Self::Docs => "Doc/Text",
            Self::Pdfs => "PDF",
            Self::Spreadsheets => "Data",
            Self::Archives => "Archive",
            Self::Code => "Code",
            Self::Executables => "App/Exe",
        }
    }

    /// Classifies a lowercase (or mixed-case) file extension without leading dot
    /// into its most specific `FileKind`.
    pub fn classify(ext: &str) -> Self {
        let lower = ext.trim_start_matches('.').to_ascii_lowercase();
        match lower.as_str() {
            "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "ico" | "tif" | "tiff"
            | "svg" | "avif" | "heic" | "heif" | "tga" | "psd" => Self::Images,

            "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "3gp" | "wmv" | "flv"
            | "mpg" | "mpeg" | "mts" | "m2ts" | "vob" | "ogv" => Self::Videos,

            "mp3" | "wav" | "flac" | "ogg" | "opus" | "aac" | "m4a" | "wma" | "aiff"
            | "mid" | "midi" => Self::Audio,

            "pdf" => Self::Pdfs,

            "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "markdown" | "rst"
            | "tex" | "epub" | "pages" | "log" => Self::Docs,

            "xls" | "xlsx" | "ods" | "csv" | "tsv" | "parquet" | "sqlite" | "db"
            | "numbers" => Self::Spreadsheets,

            "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz"
            | "cab" | "iso" => Self::Archives,

            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cc" | "cpp" | "h"
            | "hpp" | "cs" | "java" | "go" | "rb" | "php" | "swift" | "kt" | "kts"
            | "html" | "htm" | "css" | "scss" | "sass" | "json" | "toml" | "yaml"
            | "yml" | "xml" | "sql" | "sh" | "bash" | "ps1" | "bat" | "cmd"
            | "ini" | "cfg" | "conf" | "lua" | "zig" | "r" | "dart" => Self::Code,

            "exe" | "msi" | "dll" | "sys" | "com" | "appimage" | "deb" | "rpm"
            | "apk" | "dmg" | "lnk" => Self::Executables,

            _ => Self::All,
        }
    }

    pub fn matches_ext(self, ext: &str) -> bool {
        if self == Self::All {
            return true;
        }
        let lower = ext.trim_start_matches('.').to_ascii_lowercase();
        let classified = Self::classify(&lower);
        match self {
            Self::All => true,
            Self::AllDocuments => {
                matches!(classified, Self::Docs | Self::Pdfs | Self::Spreadsheets)
                    || matches!(lower.as_str(), "ppt" | "pptx" | "odp" | "key")
            }
            other => classified == other,
        }
    }

    pub fn is_media(self) -> bool {
        matches!(self, Self::Images | Self::Videos)
    }
}

/// Returns whether a file can be opened in OctoKing Notepad.
pub fn is_notepad_editable(ext: &str) -> bool {
    let lower = ext.trim_start_matches('.').to_ascii_lowercase();
    matches!(
        FileKind::classify(&lower),
        FileKind::Code | FileKind::Docs
    ) || matches!(lower.as_str(), "csv" | "tsv" | "ini" | "cfg" | "json" | "toml" | "log" | "txt" | "md")
}

/// Returns whether a file can be opened in OctoKing Paint.
pub fn is_paint_editable(ext: &str) -> bool {
    let lower = ext.trim_start_matches('.').to_ascii_lowercase();
    matches!(lower.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "gif")
}

/// Orientation / aspect ratio filter for images and videos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MediaOrientation {
    #[default]
    Any,
    Landscape,
    Vertical,
    Square,
}

impl MediaOrientation {
    pub const ALL: &'static [MediaOrientation] = &[
        MediaOrientation::Any,
        MediaOrientation::Landscape,
        MediaOrientation::Vertical,
        MediaOrientation::Square,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Landscape => "Normal / Landscape (W > H)",
            Self::Vertical => "Shorts / Vertical (H > W)",
            Self::Square => "Square (W == H)",
        }
    }

    pub fn matches(self, width: u32, height: u32) -> bool {
        match self {
            Self::Any => true,
            Self::Landscape => width > height,
            Self::Vertical => height > width,
            Self::Square => width > 0 && width == height,
        }
    }

    pub fn describe_dims(width: u32, height: u32) -> &'static str {
        if width > height {
            "Landscape"
        } else if height > width {
            "Shorts"
        } else {
            "Square"
        }
    }
}

/// Video/image resolution tier based on the short side so both 1920x1080 and 1080x1920
/// map cleanly to Full HD (1080p+).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ResolutionTier {
    #[default]
    Any,
    Sd,
    Hd,
    FullHd,
    FourK,
}

impl ResolutionTier {
    pub const ALL: &'static [ResolutionTier] = &[
        ResolutionTier::Any,
        ResolutionTier::Sd,
        ResolutionTier::Hd,
        ResolutionTier::FullHd,
        ResolutionTier::FourK,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Sd => "SD (<720p)",
            Self::Hd => "HD (720p+)",
            Self::FullHd => "Full HD (1080p+)",
            Self::FourK => "4K (2160p+)",
        }
    }

    pub fn matches(self, width: u32, height: u32) -> bool {
        if self == Self::Any {
            return true;
        }
        let short_side = width.min(height);
        if short_side == 0 {
            return false;
        }
        match self {
            Self::Any => true,
            Self::Sd => short_side < 720,
            Self::Hd => short_side >= 720,
            Self::FullHd => short_side >= 1080,
            Self::FourK => short_side >= 2160,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SizeUnit {
    #[default]
    Kb,
    Mb,
}

impl SizeUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Kb => "KB",
            Self::Mb => "MB",
        }
    }

    pub fn multiplier(self) -> u64 {
        match self {
            Self::Kb => 1024,
            Self::Mb => 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ModifiedRange {
    #[default]
    Any,
    Today,
    Past7Days,
    Past30Days,
    PastYear,
}

impl ModifiedRange {
    pub const ALL: &'static [ModifiedRange] = &[
        ModifiedRange::Any,
        ModifiedRange::Today,
        ModifiedRange::Past7Days,
        ModifiedRange::Past30Days,
        ModifiedRange::PastYear,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Today => "Today",
            Self::Past7Days => "Past 7 Days",
            Self::Past30Days => "Past 30 Days",
            Self::PastYear => "Past Year",
        }
    }

    pub fn matches(self, modified_secs: Option<u64>, now_secs: u64) -> bool {
        if self == Self::Any {
            return true;
        }
        let Some(mtime) = modified_secs else {
            return false;
        };
        let max_age_secs = match self {
            Self::Any => return true,
            Self::Today => 24 * 3600,
            Self::Past7Days => 7 * 24 * 3600,
            Self::Past30Days => 30 * 24 * 3600,
            Self::PastYear => 365 * 24 * 3600,
        };
        now_secs.saturating_sub(mtime) <= max_age_secs
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PatternMode {
    #[default]
    WildcardOrSubstring,
    Exact,
    RegexLite,
}

impl PatternMode {
    pub const ALL: &'static [PatternMode] = &[
        PatternMode::WildcardOrSubstring,
        PatternMode::Exact,
        PatternMode::RegexLite,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::WildcardOrSubstring => "Substring / *?",
            Self::Exact => "Exact",
            Self::RegexLite => "Regex-lite",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub pattern: String,
    pub pattern_mode: PatternMode,
    pub case_sensitive: bool,
    pub match_full_path: bool,
    pub include_subfolders: bool,
    pub extensions: Vec<String>,
    pub kind: FileKind,
    pub orientation: MediaOrientation,
    pub resolution_tier: ResolutionTier,
    pub min_size_bytes: Option<u64>,
    pub max_size_bytes: Option<u64>,
    pub modified_range: ModifiedRange,
    pub compiled_regex: Option<RegexLite>,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            pattern_mode: PatternMode::WildcardOrSubstring,
            case_sensitive: false,
            match_full_path: false,
            include_subfolders: true,
            extensions: Vec::new(),
            kind: FileKind::All,
            orientation: MediaOrientation::Any,
            resolution_tier: ResolutionTier::Any,
            min_size_bytes: None,
            max_size_bytes: None,
            modified_range: ModifiedRange::Any,
            compiled_regex: None,
        }
    }
}

impl SearchQuery {
    pub fn prepare(&mut self) {
        self.compiled_regex = if self.pattern_mode == PatternMode::RegexLite && !self.pattern.is_empty() {
            RegexLite::compile(&self.pattern, self.case_sensitive).ok()
        } else {
            None
        };
    }

    pub fn parse_extensions(raw: &str) -> Vec<String> {
        raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    }

    pub fn needs_media_probe(&self) -> bool {
        self.orientation != MediaOrientation::Any || self.resolution_tier != ResolutionTier::Any
    }

    pub fn matches_fast(
        &self,
        name: &str,
        full_path: &str,
        ext: &str,
        size: u64,
        modified_secs: Option<u64>,
        now_secs: u64,
    ) -> bool {
        if !self.extensions.is_empty() && !self.extensions.iter().any(|e| e == ext) {
            return false;
        }

        if !self.kind.matches_ext(ext) {
            return false;
        }

        if self.needs_media_probe() && !FileKind::classify(ext).is_media() {
            return false;
        }

        if let Some(min_b) = self.min_size_bytes {
            if size < min_b {
                return false;
            }
        }
        if let Some(max_b) = self.max_size_bytes {
            if size > max_b {
                return false;
            }
        }

        if !self.modified_range.matches(modified_secs, now_secs) {
            return false;
        }

        if !self.pattern.is_empty() {
            let target = if self.match_full_path { full_path } else { name };
            if !self.matches_text(target) {
                return false;
            }
        }

        true
    }

    pub fn matches_text(&self, target: &str) -> bool {
        if self.pattern.is_empty() {
            return true;
        }
        match self.pattern_mode {
            PatternMode::WildcardOrSubstring => {
                if self.pattern.contains('*') || self.pattern.contains('?') {
                    wildcard_match(&self.pattern, target, self.case_sensitive)
                } else if self.case_sensitive {
                    target.contains(&self.pattern)
                } else {
                    target
                        .to_ascii_lowercase()
                        .contains(&self.pattern.to_ascii_lowercase())
                }
            }
            PatternMode::Exact => {
                if self.case_sensitive {
                    target == self.pattern
                } else {
                    target.eq_ignore_ascii_case(&self.pattern)
                }
            }
            PatternMode::RegexLite => {
                if let Some(ref re) = self.compiled_regex {
                    re.is_match(target)
                } else if let Ok(re) = RegexLite::compile(&self.pattern, self.case_sensitive) {
                    re.is_match(target)
                } else {
                    false
                }
            }
        }
    }

    pub fn matches_media_dims(&self, dims: Option<(u32, u32)>) -> bool {
        if !self.needs_media_probe() {
            return true;
        }
        let Some((w, h)) = dims else {
            return false;
        };
        self.orientation.matches(w, h) && self.resolution_tier.matches(w, h)
    }
}

/// Glob wildcard matcher supporting `*` (any sequence of chars) and `?` (single char).
pub fn wildcard_match(pattern: &str, text: &str, case_sensitive: bool) -> bool {
    let p: Vec<char> = if case_sensitive {
        pattern.chars().collect()
    } else {
        pattern.to_ascii_lowercase().chars().collect()
    };
    let t: Vec<char> = if case_sensitive {
        text.chars().collect()
    } else {
        text.to_ascii_lowercase().chars().collect()
    };

    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }

    pi == p.len()
}

pub fn extract_extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
enum RegexNode {
    Seq(Vec<RegexNode>),
    Alt(Vec<RegexNode>),
    Repeat {
        node: Box<RegexNode>,
        min: usize,
        max: Option<usize>,
    },
    Dot,
    Literal(char),
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
        chars: Vec<char>,
    },
    Shorthand(char),
    AnchorStart,
    AnchorEnd,
}

#[derive(Debug, Clone)]
pub struct RegexLite {
    root: RegexNode,
    case_sensitive: bool,
}

impl RegexLite {
    pub fn compile(pattern: &str, case_sensitive: bool) -> Result<Self, String> {
        let chars: Vec<char> = pattern.chars().collect();
        let mut pos = 0;
        let root = Self::parse_alt(&chars, &mut pos, case_sensitive)?;
        if pos != chars.len() {
            return Err("Unexpected trailing characters in pattern".to_string());
        }
        Ok(Self {
            root,
            case_sensitive,
        })
    }

    fn norm(c: char, case_sensitive: bool) -> char {
        if case_sensitive {
            c
        } else {
            c.to_ascii_lowercase()
        }
    }

    fn parse_alt(chars: &[char], pos: &mut usize, cs: bool) -> Result<RegexNode, String> {
        let mut branches = vec![Self::parse_seq(chars, pos, cs)?];
        while *pos < chars.len() && chars[*pos] == '|' {
            *pos += 1;
            branches.push(Self::parse_seq(chars, pos, cs)?);
        }
        if branches.len() == 1 {
            Ok(branches.remove(0))
        } else {
            Ok(RegexNode::Alt(branches))
        }
    }

    fn parse_seq(chars: &[char], pos: &mut usize, cs: bool) -> Result<RegexNode, String> {
        let mut items = Vec::new();
        while *pos < chars.len() && chars[*pos] != '|' && chars[*pos] != ')' {
            let atom = Self::parse_atom(chars, pos, cs)?;
            let node = if *pos < chars.len() {
                match chars[*pos] {
                    '*' => {
                        *pos += 1;
                        RegexNode::Repeat {
                            node: Box::new(atom),
                            min: 0,
                            max: None,
                        }
                    }
                    '+' => {
                        *pos += 1;
                        RegexNode::Repeat {
                            node: Box::new(atom),
                            min: 1,
                            max: None,
                        }
                    }
                    '?' => {
                        *pos += 1;
                        RegexNode::Repeat {
                            node: Box::new(atom),
                            min: 0,
                            max: Some(1),
                        }
                    }
                    _ => atom,
                }
            } else {
                atom
            };
            items.push(node);
        }
        Ok(RegexNode::Seq(items))
    }

    fn parse_atom(chars: &[char], pos: &mut usize, cs: bool) -> Result<RegexNode, String> {
        let ch = chars[*pos];
        match ch {
            '^' => {
                *pos += 1;
                Ok(RegexNode::AnchorStart)
            }
            '$' => {
                *pos += 1;
                Ok(RegexNode::AnchorEnd)
            }
            '.' => {
                *pos += 1;
                Ok(RegexNode::Dot)
            }
            '(' => {
                *pos += 1;
                let inner = Self::parse_alt(chars, pos, cs)?;
                if *pos >= chars.len() || chars[*pos] != ')' {
                    return Err("Unclosed group '('".to_string());
                }
                *pos += 1;
                Ok(inner)
            }
            '[' => Self::parse_class(chars, pos, cs),
            '\\' => {
                *pos += 1;
                if *pos >= chars.len() {
                    return Err("Trailing backslash".to_string());
                }
                let esc = chars[*pos];
                *pos += 1;
                match esc {
                    'd' | 'D' | 'w' | 'W' | 's' | 'S' => Ok(RegexNode::Shorthand(esc)),
                    other => Ok(RegexNode::Literal(Self::norm(other, cs))),
                }
            }
            other => {
                *pos += 1;
                Ok(RegexNode::Literal(Self::norm(other, cs)))
            }
        }
    }

    fn parse_class(chars: &[char], pos: &mut usize, cs: bool) -> Result<RegexNode, String> {
        *pos += 1; // skip '['
        let mut negated = false;
        if *pos < chars.len() && chars[*pos] == '^' {
            negated = true;
            *pos += 1;
        }
        let mut ranges = Vec::new();
        let mut singles = Vec::new();
        while *pos < chars.len() && chars[*pos] != ']' {
            let start = if chars[*pos] == '\\' && *pos + 1 < chars.len() {
                *pos += 1;
                let c = chars[*pos];
                *pos += 1;
                Self::norm(c, cs)
            } else {
                let c = chars[*pos];
                *pos += 1;
                Self::norm(c, cs)
            };

            if *pos + 1 < chars.len() && chars[*pos] == '-' && chars[*pos + 1] != ']' {
                *pos += 1; // skip '-'
                let end = Self::norm(chars[*pos], cs);
                *pos += 1;
                if start <= end {
                    ranges.push((start, end));
                } else {
                    ranges.push((end, start));
                }
            } else {
                singles.push(start);
            }
        }
        if *pos >= chars.len() || chars[*pos] != ']' {
            return Err("Unclosed character class '['".to_string());
        }
        *pos += 1;
        Ok(RegexNode::Class {
            negated,
            ranges,
            chars: singles,
        })
    }

    pub fn is_match(&self, text: &str) -> bool {
        let input: Vec<char> = if self.case_sensitive {
            text.chars().collect()
        } else {
            text.to_ascii_lowercase().chars().collect()
        };
        for start in 0..=input.len() {
            if !self.eval(&self.root, &input, start).is_empty() {
                return true;
            }
        }
        false
    }

    fn eval(&self, node: &RegexNode, input: &[char], pos: usize) -> Vec<usize> {
        match node {
            RegexNode::AnchorStart => {
                if pos == 0 {
                    vec![0]
                } else {
                    Vec::new()
                }
            }
            RegexNode::AnchorEnd => {
                if pos == input.len() {
                    vec![pos]
                } else {
                    Vec::new()
                }
            }
            RegexNode::Dot => {
                if pos < input.len() {
                    vec![pos + 1]
                } else {
                    Vec::new()
                }
            }
            RegexNode::Literal(c) => {
                if pos < input.len() && input[pos] == *c {
                    vec![pos + 1]
                } else {
                    Vec::new()
                }
            }
            RegexNode::Shorthand(kind) => {
                if pos < input.len() && match_shorthand(*kind, input[pos]) {
                    vec![pos + 1]
                } else {
                    Vec::new()
                }
            }
            RegexNode::Class {
                negated,
                ranges,
                chars,
            } => {
                if pos >= input.len() {
                    return Vec::new();
                }
                let ch = input[pos];
                let in_set = chars.contains(&ch) || ranges.iter().any(|&(a, b)| ch >= a && ch <= b);
                if in_set != *negated {
                    vec![pos + 1]
                } else {
                    Vec::new()
                }
            }
            RegexNode::Seq(items) => {
                let mut states = vec![pos];
                for item in items {
                    let mut next = Vec::new();
                    for st in states {
                        for end in self.eval(item, input, st) {
                            if !next.contains(&end) {
                                next.push(end);
                            }
                        }
                    }
                    if next.is_empty() {
                        return Vec::new();
                    }
                    states = next;
                }
                states
            }
            RegexNode::Alt(branches) => {
                let mut out = Vec::new();
                for b in branches {
                    for end in self.eval(b, input, pos) {
                        if !out.contains(&end) {
                            out.push(end);
                        }
                    }
                }
                out
            }
            RegexNode::Repeat { node, min, max } => {
                let mut results = Vec::new();
                let mut current = vec![pos];
                let mut count = 0usize;
                loop {
                    if count >= *min {
                        for &p in &current {
                            if !results.contains(&p) {
                                results.push(p);
                            }
                        }
                    }
                    if let Some(m) = max {
                        if count >= *m {
                            break;
                        }
                    }
                    let mut next = Vec::new();
                    for &st in &current {
                        for end in self.eval(node, input, st) {
                            if end > st && !next.contains(&end) {
                                next.push(end);
                            }
                        }
                    }
                    if next.is_empty() {
                        break;
                    }
                    current = next;
                    count += 1;
                }
                results
            }
        }
    }
}

fn match_shorthand(kind: char, ch: char) -> bool {
    match kind {
        'd' => ch.is_ascii_digit(),
        'D' => !ch.is_ascii_digit(),
        'w' => ch.is_ascii_alphanumeric() || ch == '_',
        'W' => !(ch.is_ascii_alphanumeric() || ch == '_'),
        's' => ch.is_whitespace(),
        'S' => !ch.is_whitespace(),
        _ => false,
    }
}
