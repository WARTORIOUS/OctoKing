use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub url: Option<String>,
}

impl RichRun {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bold: false,
            italic: false,
            code: false,
            url: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichBlock {
    Heading { level: u8, text: String, id: usize },
    Paragraph(Vec<RichRun>),
    Quote(Vec<RichRun>),
    CodeBlock(String),
    ListItem { marker: String, runs: Vec<RichRun> },
    Divider,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    pub level: u8,
    pub title: String,
    pub block_index: usize,
}

#[derive(Debug, Clone)]
pub struct BookDocument {
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub source_path: Option<PathBuf>,
    pub blocks: Vec<RichBlock>,
    pub toc: Vec<TocEntry>,
    pub word_count: usize,
}

impl BookDocument {
    pub fn reading_time_minutes(&self) -> usize {
        if self.word_count == 0 {
            0
        } else {
            (self.word_count / 220).max(1)
        }
    }

    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        if !self.title.is_empty() {
            out.push_str(&self.title);
            out.push('\n');
        }
        if !self.subtitle.is_empty() {
            out.push_str(&self.subtitle);
            out.push('\n');
        }
        if !self.author.is_empty() {
            out.push_str("By ");
            out.push_str(&self.author);
            out.push('\n');
        }
        if !out.is_empty() {
            out.push('\n');
        }

        for block in &self.blocks {
            match block {
                RichBlock::Heading { level, text, .. } => {
                    out.push_str(text);
                    out.push('\n');
                    if *level <= 2 {
                        let line_len = text.chars().count().clamp(8, 60);
                        let ch = if *level == 1 { '=' } else { '-' };
                        out.extend(std::iter::repeat_n(ch, line_len));
                        out.push('\n');
                    }
                    out.push('\n');
                }
                RichBlock::Paragraph(runs) => {
                    out.push_str(&runs_to_plain_text(runs));
                    out.push_str("\n\n");
                }
                RichBlock::Quote(runs) => {
                    for line in runs_to_plain_text(runs).lines() {
                        out.push_str("> ");
                        out.push_str(line);
                        out.push('\n');
                    }
                    out.push('\n');
                }
                RichBlock::CodeBlock(code) => {
                    out.push_str(code);
                    if !code.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push('\n');
                }
                RichBlock::ListItem { marker, runs } => {
                    out.push_str(marker);
                    out.push(' ');
                    out.push_str(&runs_to_plain_text(runs));
                    out.push('\n');
                }
                RichBlock::Divider => {
                    out.push_str("----------------------------------------\n\n");
                }
            }
        }
        out
    }

    pub fn find_matches(&self, query: &str) -> Vec<usize> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for (idx, block) in self.blocks.iter().enumerate() {
            if block_plain_text(block).to_ascii_lowercase().contains(&needle) {
                hits.push(idx);
            }
        }
        hits
    }

    fn finalize(&mut self) {
        self.toc.clear();
        let mut next_id = 0usize;
        let mut words = 0usize;
        for (idx, block) in self.blocks.iter_mut().enumerate() {
            match block {
                RichBlock::Heading { level, text, id } => {
                    *id = next_id;
                    next_id += 1;
                    words += count_words(text);
                    if *level <= 3 && !text.trim().is_empty() {
                        self.toc.push(TocEntry {
                            level: *level,
                            title: text.trim().to_string(),
                            block_index: idx,
                        });
                    }
                }
                RichBlock::Paragraph(runs) | RichBlock::Quote(runs) => {
                    words += runs.iter().map(|r| count_words(&r.text)).sum::<usize>();
                }
                RichBlock::CodeBlock(code) => {
                    words += count_words(code);
                }
                RichBlock::ListItem { runs, .. } => {
                    words += runs.iter().map(|r| count_words(&r.text)).sum::<usize>();
                }
                RichBlock::Divider => {}
            }
        }
        self.word_count = words;
    }
}

pub fn runs_to_plain_text(runs: &[RichRun]) -> String {
    let mut s = String::new();
    for r in runs {
        s.push_str(&r.text);
    }
    s
}

pub fn block_plain_text(block: &RichBlock) -> String {
    match block {
        RichBlock::Heading { text, .. } => text.clone(),
        RichBlock::Paragraph(runs) | RichBlock::Quote(runs) => runs_to_plain_text(runs),
        RichBlock::CodeBlock(code) => code.clone(),
        RichBlock::ListItem { marker, runs } => format!("{marker} {}", runs_to_plain_text(runs)),
        RichBlock::Divider => String::new(),
    }
}

fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

fn normalize_newlines(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}

fn title_from_path(path: Option<&Path>) -> String {
    path.and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .map(|s| s.replace('_', " "))
        .unwrap_or_else(|| "Untitled Document".to_string())
}

// ---------------------------------------------------------------------------
// Markdown parser
// ---------------------------------------------------------------------------

pub fn parse_markdown(input: &str, source_path: Option<PathBuf>) -> BookDocument {
    let text = normalize_newlines(input);
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks: Vec<RichBlock> = Vec::new();
    let mut i = 0usize;

    let mut title = String::new();
    let mut subtitle = String::new();
    let mut author = String::new();

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block
        if trimmed.starts_with("```") {
            let mut code = String::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1; // skip closing fence
            }
            blocks.push(RichBlock::CodeBlock(code));
            continue;
        }

        // Divider
        if is_md_divider(trimmed) {
            blocks.push(RichBlock::Divider);
            i += 1;
            continue;
        }

        // Heading (# to ####)
        if let Some((level, mut heading_text)) = parse_md_heading(trimmed) {
            i += 1;
            // Gracefully join split heading lines where the first line leaves '(' unclosed
            // and the next heading of the same level (possibly after blank lines) closes ')'.
            if has_unclosed_paren(&heading_text) {
                let mut lookahead = i;
                while lookahead < lines.len() && lines[lookahead].trim().is_empty() {
                    lookahead += 1;
                }
                if lookahead < lines.len() {
                    if let Some((next_level, next_text)) = parse_md_heading(lines[lookahead].trim())
                    {
                        if next_level == level && next_text.contains(')') {
                            heading_text.push(' ');
                            heading_text.push_str(next_text.trim());
                            i = lookahead + 1;
                        }
                    }
                }
            }

            // Strip simple surrounding markdown emphasis inside heading text
            let clean_heading = strip_inline_markers(&heading_text);
            if level == 1 && title.is_empty() {
                title = clean_heading.clone();
            }
            blocks.push(RichBlock::Heading {
                level,
                text: clean_heading,
                id: 0,
            });
            continue;
        }

        // Blockquote
        if trimmed.starts_with('>') {
            let mut quote_lines: Vec<String> = Vec::new();
            while i < lines.len() {
                let qt = lines[i].trim();
                if let Some(rest) = qt.strip_prefix('>') {
                    let content = rest.strip_prefix(' ').unwrap_or(rest).trim_end();
                    // Check for Author metadata in archival header block
                    if author.is_empty() {
                        if let Some(a) = extract_md_meta_field(content, "Author") {
                            author = a;
                        }
                    }
                    quote_lines.push(content.to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            // Emit blockquote chunks cleanly: preserve blank lines and list lines as readable breaks
            let mut current_chunk = String::new();
            let mut emitted_any = false;
            for ql in quote_lines {
                let qlt = ql.trim();
                if qlt.is_empty() {
                    if !current_chunk.is_empty() {
                        blocks.push(RichBlock::Quote(parse_inline(&current_chunk)));
                        current_chunk.clear();
                        emitted_any = true;
                    }
                } else if qlt.starts_with("- ") || qlt.starts_with("* ") {
                    if !current_chunk.is_empty() {
                        blocks.push(RichBlock::Quote(parse_inline(&current_chunk)));
                        current_chunk.clear();
                    }
                    let bullet_text = format!("• {}", qlt[2..].trim());
                    blocks.push(RichBlock::Quote(parse_inline(&bullet_text)));
                    emitted_any = true;
                } else {
                    if !current_chunk.is_empty() {
                        current_chunk.push(' ');
                    }
                    current_chunk.push_str(qlt);
                }
            }
            if !current_chunk.is_empty() || !emitted_any {
                blocks.push(RichBlock::Quote(parse_inline(&current_chunk)));
            }
            continue;
        }

        // List item (- / * / + / 1.)
        if let Some((marker, item_text)) = parse_md_list_item(trimmed) {
            let mut combined = item_text.to_string();
            i += 1;
            while i < lines.len() {
                let next = lines[i].trim();
                if next.is_empty()
                    || next.starts_with('#')
                    || next.starts_with('>')
                    || next.starts_with("```")
                    || is_md_divider(next)
                    || parse_md_list_item(next).is_some()
                {
                    break;
                }
                if lines[i].starts_with("  ") || lines[i].starts_with('\t') {
                    combined.push(' ');
                    combined.push_str(next);
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(RichBlock::ListItem {
                marker,
                runs: parse_inline(&combined),
            });
            continue;
        }

        // Paragraph: join consecutive non-empty plain lines
        let mut para = trimmed.to_string();
        i += 1;
        while i < lines.len() {
            let next = lines[i].trim();
            if next.is_empty()
                || next.starts_with('#')
                || next.starts_with('>')
                || next.starts_with("```")
                || is_md_divider(next)
                || parse_md_list_item(next).is_some()
            {
                break;
            }
            para.push(' ');
            para.push_str(next);
            i += 1;
        }

        if subtitle.is_empty()
            && blocks.len() == 1
            && matches!(blocks.first(), Some(RichBlock::Heading { level: 1, .. }))
        {
            if let Some(inner) = para.strip_prefix('*').and_then(|s| s.strip_suffix('*')) {
                if !inner.contains('*') {
                    subtitle = inner.trim().to_string();
                }
            }
        }

        blocks.push(RichBlock::Paragraph(parse_inline(&para)));
    }

    if title.is_empty() {
        title = title_from_path(source_path.as_deref());
    }

    let mut doc = BookDocument {
        title,
        subtitle,
        author,
        source_path,
        blocks,
        toc: Vec::new(),
        word_count: 0,
    };
    doc.finalize();
    doc
}

fn is_md_divider(line: &str) -> bool {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() < 3 {
        return false;
    }
    let first = chars[0];
    (first == '-' || first == '*' || first == '_') && chars.iter().all(|&c| c == first)
}

fn parse_md_heading(trimmed: &str) -> Option<(u8, String)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim();
    Some((hashes.min(4) as u8, text.to_string()))
}

fn has_unclosed_paren(s: &str) -> bool {
    let opens = s.chars().filter(|&c| c == '(').count();
    let closes = s.chars().filter(|&c| c == ')').count();
    opens > closes
}

fn parse_md_list_item(trimmed: &str) -> Option<(String, &str)> {
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(("•".to_string(), rest.trim()));
        }
    }
    let digit_count = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_count > 0 && digit_count <= 4 {
        let after_digits = &trimmed[digit_count..];
        if let Some(rest) = after_digits.strip_prefix(". ") {
            return Some((format!("{}.", &trimmed[..digit_count]), rest.trim()));
        }
    }
    None
}

fn extract_md_meta_field(line: &str, key: &str) -> Option<String> {
    let t = line.trim().trim_start_matches('-').trim_start_matches('*').trim();
    let needle_a = format!("**{key}:**");
    let needle_b = format!("{key}:");
    let rest = t
        .strip_prefix(&needle_a)
        .or_else(|| t.strip_prefix(&needle_b))?;
    let val = rest.trim();
    if val.is_empty() {
        None
    } else {
        Some(strip_inline_markers(val))
    }
}

fn strip_inline_markers(input: &str) -> String {
    runs_to_plain_text(&parse_inline(input))
}

pub fn parse_inline(input: &str) -> Vec<RichRun> {
    let mut runs = Vec::new();
    parse_inline_into(input, false, false, None, &mut runs);
    coalesce_runs(runs)
}

fn coalesce_runs(runs: Vec<RichRun>) -> Vec<RichRun> {
    let mut out: Vec<RichRun> = Vec::new();
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if last.bold == run.bold
                && last.italic == run.italic
                && last.code == run.code
                && last.url == run.url
            {
                last.text.push_str(&run.text);
                continue;
            }
        }
        out.push(run);
    }
    out
}

fn push_text(out: &mut Vec<RichRun>, text: &str, bold: bool, italic: bool, url: &Option<String>) {
    if !text.is_empty() {
        out.push(RichRun {
            text: text.to_string(),
            bold,
            italic,
            code: false,
            url: url.clone(),
        });
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

fn parse_inline_into(
    input: &str,
    bold: bool,
    italic: bool,
    url: Option<&str>,
    out: &mut Vec<RichRun>,
) {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut plain_start = 0usize;
    let url_owned = url.map(str::to_string);

    while i < len {
        // Escaped char
        if bytes[i] == b'\\' && i + 1 < len {
            push_text(out, &input[plain_start..i], bold, italic, &url_owned);
            let ch_end = i + 1 + input[i + 1..].chars().next().map_or(1, char::len_utf8);
            push_text(out, &input[i + 1..ch_end], bold, italic, &url_owned);
            i = ch_end;
            plain_start = i;
            continue;
        }

        // Inline code: `...`
        if bytes[i] == b'`' {
            if let Some(rel_end) = input[i + 1..].find('`') {
                push_text(out, &input[plain_start..i], bold, italic, &url_owned);
                let code_text = &input[i + 1..i + 1 + rel_end];
                if !code_text.is_empty() {
                    out.push(RichRun {
                        text: code_text.to_string(),
                        bold,
                        italic,
                        code: true,
                        url: url_owned.clone(),
                    });
                }
                i = i + 1 + rel_end + 1;
                plain_start = i;
                continue;
            }
        }

        // Markdown link: [text](url)
        if bytes[i] == b'[' {
            if let Some(close_bracket) = find_matching_bracket(&input[i..]) {
                let after_bracket = i + close_bracket + 1;
                if after_bracket < len && bytes[after_bracket] == b'(' {
                    if let Some(close_paren) = input[after_bracket + 1..].find(')') {
                        let link_text = &input[i + 1..i + close_bracket];
                        let link_url =
                            input[after_bracket + 1..after_bracket + 1 + close_paren].trim();
                        if !link_url.is_empty() && !link_url.contains(' ') {
                            push_text(out, &input[plain_start..i], bold, italic, &url_owned);
                            parse_inline_into(link_text, bold, italic, Some(link_url), out);
                            i = after_bracket + 1 + close_paren + 1;
                            plain_start = i;
                            continue;
                        }
                    }
                }
            }
        }

        // Autolink: <https://...> or <http://...>
        if bytes[i] == b'<' {
            let rest = &input[i + 1..];
            if rest.starts_with("https://") || rest.starts_with("http://") {
                if let Some(close) = rest.find('>') {
                    let link_url = &rest[..close];
                    if !link_url.contains(char::is_whitespace) {
                        push_text(out, &input[plain_start..i], bold, italic, &url_owned);
                        out.push(RichRun {
                            text: link_url.to_string(),
                            bold,
                            italic,
                            code: false,
                            url: Some(link_url.to_string()),
                        });
                        i = i + 1 + close + 1;
                        plain_start = i;
                        continue;
                    }
                }
            }
        }

        // Bold + italic: ***...***
        if input[i..].starts_with("***") {
            if let Some(rel_end) = input[i + 3..].find("***") {
                let inner = &input[i + 3..i + 3 + rel_end];
                if !inner.is_empty() && !inner.starts_with(' ') && !inner.ends_with(' ') {
                    push_text(out, &input[plain_start..i], bold, italic, &url_owned);
                    parse_inline_into(inner, true, true, url, out);
                    i = i + 3 + rel_end + 3;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Bold: **...**
        if input[i..].starts_with("**") {
            if let Some(rel_end) = input[i + 2..].find("**") {
                let inner = &input[i + 2..i + 2 + rel_end];
                if !inner.is_empty() && !inner.starts_with(' ') && !inner.ends_with(' ') {
                    push_text(out, &input[plain_start..i], bold, italic, &url_owned);
                    parse_inline_into(inner, true, italic, url, out);
                    i = i + 2 + rel_end + 2;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Italic: *...*
        if bytes[i] == b'*' && (i + 1 < len && bytes[i + 1] != b'*' && bytes[i + 1] != b' ') {
            if let Some(end_offset) = find_closing_delim(&input[i + 1..], b'*', false) {
                let inner = &input[i + 1..i + 1 + end_offset];
                if !inner.is_empty() {
                    push_text(out, &input[plain_start..i], bold, italic, &url_owned);
                    parse_inline_into(inner, bold, true, url, out);
                    i = i + 1 + end_offset + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Italic: _..._ (only at word boundaries so snake_case is preserved)
        if bytes[i] == b'_' && (i + 1 < len && bytes[i + 1] != b'_' && bytes[i + 1] != b' ') {
            let prev_is_word = input[..i].chars().next_back().is_some_and(is_word_char);
            if !prev_is_word {
                if let Some(end_offset) = find_closing_delim(&input[i + 1..], b'_', true) {
                    let inner = &input[i + 1..i + 1 + end_offset];
                    if !inner.is_empty() {
                        push_text(out, &input[plain_start..i], bold, italic, &url_owned);
                        parse_inline_into(inner, bold, true, url, out);
                        i = i + 1 + end_offset + 1;
                        plain_start = i;
                        continue;
                    }
                }
            }
        }

        let step = input[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
    }

    push_text(out, &input[plain_start..], bold, italic, &url_owned);
}

fn find_matching_bracket(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_closing_delim(s: &str, delim: u8, require_word_boundary: bool) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(rel) = s[i + 1..].find('`') {
                i = i + 1 + rel + 1;
                continue;
            }
        }
        if bytes[i] == delim && i > 0 && bytes[i - 1] != b' ' {
            if require_word_boundary {
                let next_is_word = s[i + 1..].chars().next().is_some_and(is_word_char);
                if next_is_word {
                    i += 1;
                    continue;
                }
            }
            // Don't match doubled delimiter like '**'
            if i + 1 < bytes.len() && bytes[i + 1] == delim {
                i += 2;
                continue;
            }
            return Some(i);
        }
        let step = s[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
    }
    None
}

// ---------------------------------------------------------------------------
// Plain text parser
// ---------------------------------------------------------------------------

pub fn parse_plain_text(
    input: &str,
    default_title: &str,
    source_path: Option<PathBuf>,
) -> BookDocument {
    let text = normalize_newlines(input);
    let mut blocks = Vec::new();
    let mut current_para = String::new();

    let flush_para = |para: &mut String, out: &mut Vec<RichBlock>| {
        let trimmed = para.trim();
        if !trimmed.is_empty() {
            out.push(RichBlock::Paragraph(vec![RichRun::plain(trimmed)]));
        }
        para.clear();
    };

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            flush_para(&mut current_para, &mut blocks);
            continue;
        }
        if is_md_divider(trimmed) || trimmed.chars().all(|c| c == '=') && trimmed.len() >= 3 {
            flush_para(&mut current_para, &mut blocks);
            blocks.push(RichBlock::Divider);
            continue;
        }
        if let Some(level) = detect_plain_heading_level(trimmed) {
            flush_para(&mut current_para, &mut blocks);
            blocks.push(RichBlock::Heading {
                level,
                text: trimmed.to_string(),
                id: 0,
            });
            continue;
        }
        if !current_para.is_empty() {
            current_para.push(' ');
        }
        current_para.push_str(trimmed);
    }
    flush_para(&mut current_para, &mut blocks);

    let mut doc = BookDocument {
        title: if default_title.is_empty() {
            title_from_path(source_path.as_deref())
        } else {
            default_title.to_string()
        },
        subtitle: String::new(),
        author: String::new(),
        source_path,
        blocks,
        toc: Vec::new(),
        word_count: 0,
    };
    doc.finalize();
    doc
}

fn detect_plain_heading_level(line: &str) -> Option<u8> {
    if line.len() > 100 {
        return None;
    }
    let upper = line.to_ascii_uppercase();
    if upper.starts_with("PART ") || upper.starts_with("BOOK ") {
        return Some(1);
    }
    if upper.starts_with("CHAPTER ")
        || upper == "PROLOGUE"
        || upper == "EPILOGUE"
        || upper == "PREFACE"
        || upper.starts_with("APPENDIX ")
    {
        return Some(2);
    }
    None
}

// ---------------------------------------------------------------------------
// RTF parser
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct RtfState {
    bold: bool,
    italic: bool,
    skip: bool,
}

pub fn parse_rtf(input: &str, default_title: &str, source_path: Option<PathBuf>) -> BookDocument {
    let mut stack: Vec<RtfState> = Vec::new();
    let mut state = RtfState {
        bold: false,
        italic: false,
        skip: false,
    };
    let mut blocks: Vec<RichBlock> = Vec::new();
    let mut current_runs: Vec<RichRun> = Vec::new();
    let mut current_buf = String::new();
    let mut uc_skip_count: usize = 1;
    let mut pending_skip_chars: usize = 0;

    let flush_buf = |buf: &mut String, runs: &mut Vec<RichRun>, st: RtfState| {
        if !buf.is_empty() {
            runs.push(RichRun {
                text: std::mem::take(buf),
                bold: st.bold,
                italic: st.italic,
                code: false,
                url: None,
            });
        }
    };

    let flush_para = |buf: &mut String,
                      runs: &mut Vec<RichRun>,
                      st: RtfState,
                      out: &mut Vec<RichBlock>| {
        flush_buf(buf, runs, st);
        let merged = coalesce_runs(std::mem::take(runs));
        if merged.iter().any(|r| !r.text.trim().is_empty()) {
            out.push(RichBlock::Paragraph(merged));
        }
    };

    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if pending_skip_chars > 0 && b != b'\\' && b != b'{' && b != b'}' {
            pending_skip_chars -= 1;
            let step = input[i..].chars().next().map_or(1, char::len_utf8);
            i += step;
            continue;
        }
        match b {
            b'{' => {
                flush_buf(&mut current_buf, &mut current_runs, state);
                stack.push(state);
                i += 1;
            }
            b'}' => {
                flush_buf(&mut current_buf, &mut current_runs, state);
                if let Some(prev) = stack.pop() {
                    state = prev;
                }
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i];
                match next {
                    b'\\' | b'{' | b'}' => {
                        if !state.skip {
                            current_buf.push(next as char);
                        }
                        i += 1;
                    }
                    b'*' => {
                        state.skip = true;
                        i += 1;
                    }
                    b'\'' => {
                        if i + 2 < bytes.len() {
                            if let Ok(code) =
                                u8::from_str_radix(&input[i + 1..i + 3], 16)
                            {
                                if !state.skip {
                                    current_buf.push(win1252_byte_to_char(code));
                                }
                            }
                            i += 3;
                        } else {
                            i += 1;
                        }
                    }
                    b'~' => {
                        if !state.skip {
                            current_buf.push(' ');
                        }
                        i += 1;
                    }
                    b'-' | b'_' => {
                        i += 1;
                    }
                    b'\r' | b'\n' => {
                        i += 1;
                    }
                    c if c.is_ascii_alphabetic() => {
                        let word_start = i;
                        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word = &input[word_start..i];
                        let num_start = i;
                        if i < bytes.len() && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                            i += 1;
                            while i < bytes.len() && bytes[i].is_ascii_digit() {
                                i += 1;
                            }
                        }
                        let param: Option<i32> = if i > num_start {
                            input[num_start..i].parse::<i32>().ok()
                        } else {
                            None
                        };
                        // Optional single trailing space delimiter
                        if i < bytes.len() && bytes[i] == b' ' {
                            i += 1;
                        }

                        if matches!(
                            word,
                            "fonttbl"
                                | "colortbl"
                                | "stylesheet"
                                | "info"
                                | "pict"
                                | "header"
                                | "footer"
                                | "headerl"
                                | "headerr"
                                | "footerl"
                                | "footerr"
                                | "listtable"
                                | "listoverridetable"
                                | "generator"
                                | "xmlnstbl"
                                | "rsidtbl"
                        ) {
                            state.skip = true;
                            continue;
                        }

                        if state.skip {
                            continue;
                        }

                        match word {
                            "b" => {
                                flush_buf(&mut current_buf, &mut current_runs, state);
                                state.bold = param.unwrap_or(1) != 0;
                            }
                            "i" => {
                                flush_buf(&mut current_buf, &mut current_runs, state);
                                state.italic = param.unwrap_or(1) != 0;
                            }
                            "plain" => {
                                flush_buf(&mut current_buf, &mut current_runs, state);
                                state.bold = false;
                                state.italic = false;
                            }
                            "par" | "pard" if word == "par" => {
                                flush_para(&mut current_buf, &mut current_runs, state, &mut blocks);
                            }
                            "line" => {
                                current_buf.push('\n');
                            }
                            "tab" => {
                                current_buf.push('\t');
                            }
                            "emdash" => current_buf.push('—'),
                            "endash" => current_buf.push('–'),
                            "lquote" => current_buf.push('‘'),
                            "rquote" => current_buf.push('’'),
                            "ldblquote" => current_buf.push('“'),
                            "rdblquote" => current_buf.push('”'),
                            "bullet" => current_buf.push('•'),
                            "uc" => {
                                uc_skip_count = param.unwrap_or(1).max(0) as usize;
                            }
                            "u" => {
                                if let Some(n) = param {
                                    let cp = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                    if let Some(ch) = char::from_u32(cp) {
                                        current_buf.push(ch);
                                    }
                                    pending_skip_chars = uc_skip_count;
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            _ => {
                let ch = input[i..].chars().next().unwrap_or(' ');
                if !state.skip {
                    current_buf.push(ch);
                }
                i += ch.len_utf8();
            }
        }
    }

    flush_para(&mut current_buf, &mut current_runs, state, &mut blocks);

    let mut doc = BookDocument {
        title: if default_title.is_empty() {
            title_from_path(source_path.as_deref())
        } else {
            default_title.to_string()
        },
        subtitle: String::new(),
        author: String::new(),
        source_path,
        blocks,
        toc: Vec::new(),
        word_count: 0,
    };
    doc.finalize();
    doc
}

fn win1252_byte_to_char(b: u8) -> char {
    match b {
        0x80 => '€',
        0x85 => '…',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0xA0 => ' ',
        other => other as char,
    }
}

// ---------------------------------------------------------------------------
// HTML parser
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum HtmlBlockKind {
    None,
    Heading(u8),
    Paragraph,
    Quote,
    Pre,
    ListItem,
}

pub fn parse_html(input: &str, default_title: &str, source_path: Option<PathBuf>) -> BookDocument {
    let mut blocks: Vec<RichBlock> = Vec::new();
    let mut title = String::new();
    let mut in_title = false;
    let mut skip_tag: Option<&'static str> = None;

    let mut block_kind = HtmlBlockKind::None;
    let mut current_runs: Vec<RichRun> = Vec::new();
    let mut current_text = String::new();
    let mut bold_depth = 0usize;
    let mut italic_depth = 0usize;
    let mut code_depth = 0usize;
    let mut link_stack: Vec<String> = Vec::new();

    let flush_text = |text: &mut String,
                      runs: &mut Vec<RichRun>,
                      kind: HtmlBlockKind,
                      b: usize,
                      it: usize,
                      cd: usize,
                      links: &[String]| {
        if text.is_empty() {
            return;
        }
        let decoded = decode_html_entities(text);
        text.clear();
        if kind == HtmlBlockKind::Pre {
            runs.push(RichRun {
                text: decoded,
                bold: false,
                italic: false,
                code: true,
                url: None,
            });
            return;
        }
        // Collapse ASCII whitespace inside normal HTML content
        let mut collapsed = String::with_capacity(decoded.len());
        let mut prev_ws = false;
        for ch in decoded.chars() {
            if ch.is_whitespace() {
                if !prev_ws {
                    collapsed.push(' ');
                    prev_ws = true;
                }
            } else {
                collapsed.push(ch);
                prev_ws = false;
            }
        }
        if !collapsed.is_empty() {
            runs.push(RichRun {
                text: collapsed,
                bold: b > 0,
                italic: it > 0,
                code: cd > 0,
                url: links.last().cloned(),
            });
        }
    };

    let flush_block = |kind: &mut HtmlBlockKind,
                       runs: &mut Vec<RichRun>,
                       out: &mut Vec<RichBlock>| {
        let taken = coalesce_runs(trim_runs(std::mem::take(runs)));
        if taken.is_empty() {
            *kind = HtmlBlockKind::None;
            return;
        }
        match *kind {
            HtmlBlockKind::Heading(level) => {
                let h = runs_to_plain_text(&taken).trim().to_string();
                if !h.is_empty() {
                    out.push(RichBlock::Heading {
                        level,
                        text: h,
                        id: 0,
                    });
                }
            }
            HtmlBlockKind::Quote => {
                out.push(RichBlock::Quote(taken));
            }
            HtmlBlockKind::Pre => {
                let raw = runs_to_plain_text(&taken);
                out.push(RichBlock::CodeBlock(raw.trim_matches('\n').to_string()));
            }
            HtmlBlockKind::ListItem => {
                out.push(RichBlock::ListItem {
                    marker: "•".to_string(),
                    runs: taken,
                });
            }
            HtmlBlockKind::Paragraph | HtmlBlockKind::None => {
                out.push(RichBlock::Paragraph(taken));
            }
        }
        *kind = HtmlBlockKind::None;
    };

    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // HTML comment
            if input[i..].starts_with("<!--") {
                if let Some(end) = input[i + 4..].find("-->") {
                    i = i + 4 + end + 3;
                    continue;
                }
                break;
            }
            if let Some(rel_end) = input[i + 1..].find('>') {
                let raw_tag = &input[i + 1..i + 1 + rel_end];
                i = i + 1 + rel_end + 1;

                let trimmed_tag = raw_tag.trim();
                if trimmed_tag.is_empty()
                    || trimmed_tag.starts_with('!')
                    || trimmed_tag.starts_with('?')
                {
                    continue;
                }
                let is_closing = trimmed_tag.starts_with('/');
                let body = if is_closing {
                    trimmed_tag[1..].trim()
                } else {
                    trimmed_tag
                };
                let name_end = body
                    .find(|c: char| c.is_whitespace() || c == '/')
                    .unwrap_or(body.len());
                let tag_name = body[..name_end].to_ascii_lowercase();
                let attrs = &body[name_end..];

                if let Some(skipping) = skip_tag {
                    if is_closing && tag_name == skipping {
                        skip_tag = None;
                        if skipping == "title" {
                            in_title = false;
                        }
                    } else if tag_name == "title" && !is_closing {
                        in_title = true;
                    } else if tag_name == "title" && is_closing {
                        in_title = false;
                    }
                    continue;
                }

                if !is_closing {
                    match tag_name.as_str() {
                        "script" => {
                            skip_tag = Some("script");
                            continue;
                        }
                        "style" => {
                            skip_tag = Some("style");
                            continue;
                        }
                        "head" => {
                            skip_tag = Some("head");
                            continue;
                        }
                        "title" => {
                            in_title = true;
                            continue;
                        }
                        _ => {}
                    }
                }

                match tag_name.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let level = tag_name[1..].parse::<u8>().unwrap_or(3).min(4);
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        flush_block(&mut block_kind, &mut current_runs, &mut blocks);
                        if !is_closing {
                            block_kind = HtmlBlockKind::Heading(level);
                        }
                    }
                    "p" | "div" | "section" | "article" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        if is_closing {
                            flush_block(&mut block_kind, &mut current_runs, &mut blocks);
                        } else if block_kind == HtmlBlockKind::None {
                            block_kind = HtmlBlockKind::Paragraph;
                        } else {
                            flush_block(&mut block_kind, &mut current_runs, &mut blocks);
                            block_kind = HtmlBlockKind::Paragraph;
                        }
                    }
                    "blockquote" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        flush_block(&mut block_kind, &mut current_runs, &mut blocks);
                        if !is_closing {
                            block_kind = HtmlBlockKind::Quote;
                        }
                    }
                    "pre" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        flush_block(&mut block_kind, &mut current_runs, &mut blocks);
                        if !is_closing {
                            block_kind = HtmlBlockKind::Pre;
                        }
                    }
                    "li" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        flush_block(&mut block_kind, &mut current_runs, &mut blocks);
                        if !is_closing {
                            block_kind = HtmlBlockKind::ListItem;
                        }
                    }
                    "hr" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        flush_block(&mut block_kind, &mut current_runs, &mut blocks);
                        blocks.push(RichBlock::Divider);
                    }
                    "br" => {
                        current_text.push('\n');
                    }
                    "b" | "strong" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        if is_closing {
                            bold_depth = bold_depth.saturating_sub(1);
                        } else {
                            bold_depth += 1;
                        }
                    }
                    "i" | "em" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        if is_closing {
                            italic_depth = italic_depth.saturating_sub(1);
                        } else {
                            italic_depth += 1;
                        }
                    }
                    "code" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        if is_closing {
                            code_depth = code_depth.saturating_sub(1);
                        } else {
                            code_depth += 1;
                        }
                    }
                    "a" => {
                        flush_text(
                            &mut current_text,
                            &mut current_runs,
                            block_kind,
                            bold_depth,
                            italic_depth,
                            code_depth,
                            &link_stack,
                        );
                        if is_closing {
                            link_stack.pop();
                        } else if let Some(href) = extract_xml_attr(attrs, "href") {
                            let decoded_href = decode_html_entities(&href);
                            if !decoded_href.trim().is_empty() {
                                link_stack.push(decoded_href);
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }
        }

        let next_lt = input[i..].find('<').map_or(input.len(), |p| i + p);
        let chunk = &input[i..next_lt];
        if in_title {
            title.push_str(&decode_html_entities(chunk));
        } else if skip_tag.is_none() {
            if block_kind == HtmlBlockKind::None && !chunk.trim().is_empty() {
                block_kind = HtmlBlockKind::Paragraph;
            }
            current_text.push_str(chunk);
        }
        i = next_lt;
    }

    flush_text(
        &mut current_text,
        &mut current_runs,
        block_kind,
        bold_depth,
        italic_depth,
        code_depth,
        &link_stack,
    );
    flush_block(&mut block_kind, &mut current_runs, &mut blocks);

    let clean_title = title.trim().to_string();
    let final_title = if !clean_title.is_empty() {
        clean_title
    } else if !default_title.is_empty() {
        default_title.to_string()
    } else {
        title_from_path(source_path.as_deref())
    };

    let mut doc = BookDocument {
        title: final_title,
        subtitle: String::new(),
        author: String::new(),
        source_path,
        blocks,
        toc: Vec::new(),
        word_count: 0,
    };
    doc.finalize();
    doc
}

fn trim_runs(mut runs: Vec<RichRun>) -> Vec<RichRun> {
    if let Some(first) = runs.first_mut() {
        let trimmed = first.text.trim_start().to_string();
        first.text = trimmed;
    }
    if let Some(last) = runs.last_mut() {
        let trimmed = last.text.trim_end().to_string();
        last.text = trimmed;
    }
    runs.retain(|r| !r.text.is_empty());
    runs
}

pub fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rel_semi) = input[i + 1..].find(';') {
                if rel_semi <= 12 {
                    let ent = &input[i + 1..i + 1 + rel_semi];
                    let decoded = match ent {
                        "amp" => Some("&".to_string()),
                        "lt" => Some("<".to_string()),
                        "gt" => Some(">".to_string()),
                        "quot" => Some("\"".to_string()),
                        "apos" | "#39" => Some("'".to_string()),
                        "nbsp" => Some(" ".to_string()),
                        "mdash" => Some("—".to_string()),
                        "ndash" => Some("–".to_string()),
                        "hellip" => Some("…".to_string()),
                        "rsquo" => Some("’".to_string()),
                        "lsquo" => Some("‘".to_string()),
                        "rdquo" => Some("”".to_string()),
                        "ldquo" => Some("“".to_string()),
                        "copy" => Some("©".to_string()),
                        "trade" => Some("™".to_string()),
                        _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                            u32::from_str_radix(&ent[2..], 16)
                                .ok()
                                .and_then(char::from_u32)
                                .map(|c| c.to_string())
                        }
                        _ if ent.starts_with('#') => ent[1..]
                            .parse::<u32>()
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string()),
                        _ => None,
                    };
                    if let Some(s) = decoded {
                        out.push_str(&s);
                        i = i + 1 + rel_semi + 1;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn extract_xml_attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let mut search_from = 0usize;
    while let Some(pos) = lower[search_from..].find(&needle) {
        let abs = search_from + pos;
        let before_ok = abs == 0
            || lower.as_bytes()[abs - 1].is_ascii_whitespace()
            || lower.as_bytes()[abs - 1] == b'<';
        let after = abs + needle.len();
        if before_ok {
            let rest = attrs[after..].trim_start();
            if let Some(after_eq) = rest.strip_prefix('=') {
                let val_start = after_eq.trim_start();
                if let Some(stripped) = val_start.strip_prefix('"') {
                    let end = stripped.find('"')?;
                    return Some(stripped[..end].to_string());
                } else if let Some(stripped) = val_start.strip_prefix('\'') {
                    let end = stripped.find('\'')?;
                    return Some(stripped[..end].to_string());
                }
            }
        }
        search_from = after;
    }
    None
}

// ---------------------------------------------------------------------------
// EPUB parser (pure Rust via workspace `zip` crate)
// ---------------------------------------------------------------------------

pub fn load_epub_file(path: &Path) -> Result<BookDocument, String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("Failed to read EPUB '{}': {e}", path.display()))?;
    load_epub_from_bytes(&bytes, Some(path.to_path_buf()))
}

pub fn load_epub_from_bytes(
    bytes: &[u8],
    source_path: Option<PathBuf>,
) -> Result<BookDocument, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("Invalid EPUB archive: {e}"))?;

    let container_xml = read_zip_text(&mut archive, "META-INF/container.xml")
        .ok_or_else(|| "EPUB is missing META-INF/container.xml.".to_string())?;
    let opf_path = extract_xml_attr(&container_xml, "full-path")
        .ok_or_else(|| "EPUB container.xml does not specify an OPF rootfile path.".to_string())?;

    let opf_xml = read_zip_text(&mut archive, &opf_path)
        .ok_or_else(|| format!("EPUB OPF package '{opf_path}' was not found inside archive."))?;

    let opf_dir = opf_path
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");

    let title = extract_xml_tag_text(&opf_xml, "dc:title")
        .or_else(|| extract_xml_tag_text(&opf_xml, "title"))
        .map(|s| decode_html_entities(s.trim()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| title_from_path(source_path.as_deref()));

    let author = extract_xml_tag_text(&opf_xml, "dc:creator")
        .or_else(|| extract_xml_tag_text(&opf_xml, "creator"))
        .map(|s| decode_html_entities(s.trim()))
        .unwrap_or_default();

    let mut manifest: HashMap<String, String> = HashMap::new();
    for attrs in find_xml_tag_attrs(&opf_xml, "item") {
        if let (Some(id), Some(href)) = (
            extract_xml_attr(attrs, "id"),
            extract_xml_attr(attrs, "href"),
        ) {
            manifest.insert(id, decode_html_entities(&href));
        }
    }

    let mut spine_paths: Vec<String> = Vec::new();
    for attrs in find_xml_tag_attrs(&opf_xml, "itemref") {
        if let Some(idref) = extract_xml_attr(attrs, "idref") {
            if let Some(href) = manifest.get(&idref) {
                let resolved = resolve_epub_path(opf_dir, href);
                spine_paths.push(resolved);
            }
        }
    }

    if spine_paths.is_empty() {
        return Err("EPUB spine contains no readable chapter entries.".to_string());
    }

    let mut all_blocks: Vec<RichBlock> = Vec::new();
    for (idx, chapter_path) in spine_paths.iter().enumerate() {
        let Some(xhtml) = read_zip_text(&mut archive, chapter_path) else {
            continue;
        };
        let chapter_doc = parse_html(&xhtml, "", None);
        if chapter_doc.blocks.is_empty() {
            continue;
        }
        if idx > 0 && !all_blocks.is_empty() {
            all_blocks.push(RichBlock::Divider);
        }
        all_blocks.extend(chapter_doc.blocks);
    }

    if all_blocks.is_empty() {
        return Err("EPUB archive contained no readable text content.".to_string());
    }

    let mut doc = BookDocument {
        title,
        subtitle: String::new(),
        author,
        source_path,
        blocks: all_blocks,
        toc: Vec::new(),
        word_count: 0,
    };
    doc.finalize();
    Ok(doc)
}

fn read_zip_text(archive: &mut ZipArchive<Cursor<&[u8]>>, target: &str) -> Option<String> {
    let target_norm = target.replace('\\', "/");
    if let Ok(mut entry) = archive.by_name(&target_norm) {
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok()?;
        return Some(String::from_utf8_lossy(&buf).into_owned());
    }
    let idx = (0..archive.len()).find(|&i| {
        archive
            .by_index(i)
            .ok()
            .is_some_and(|f| f.name().eq_ignore_ascii_case(&target_norm))
    })?;
    let mut entry = archive.by_index(idx).ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn extract_xml_tag_text<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let lower = xml.to_ascii_lowercase();
    let needle = format!("<{}", tag.to_ascii_lowercase());
    let start_pos = lower.find(&needle)?;
    let open_end = lower[start_pos..].find('>')? + start_pos + 1;
    let close_needle = format!("</{}", tag.to_ascii_lowercase());
    let close_pos = lower[open_end..].find(&close_needle)? + open_end;
    Some(&xml[open_end..close_pos])
}

fn find_xml_tag_attrs<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let lower = xml.to_ascii_lowercase();
    let needle = format!("<{}", tag.to_ascii_lowercase());
    let mut results = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find(&needle) {
        let start = pos + rel;
        let after = start + needle.len();
        if after < lower.len() {
            let next_b = lower.as_bytes()[after];
            if next_b.is_ascii_whitespace() || next_b == b'/' || next_b == b'>' {
                if let Some(gt_rel) = lower[after..].find('>') {
                    results.push(&xml[after..after + gt_rel]);
                    pos = after + gt_rel + 1;
                    continue;
                }
            }
        }
        pos = after;
    }
    results
}

fn resolve_epub_path(base_dir: &str, href: &str) -> String {
    let clean_href = href.split('#').next().unwrap_or(href);
    let decoded = percent_decode(clean_href);
    let combined = if base_dir.is_empty() || decoded.starts_with('/') {
        decoded.trim_start_matches('/').to_string()
    } else {
        format!("{base_dir}/{decoded}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in combined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(hex);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// Unified file loader
// ---------------------------------------------------------------------------

pub fn load_book_from_path(path: &Path) -> Result<BookDocument, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "epub" => load_epub_file(path),
        "md" | "markdown" => {
            let text = read_text_file(path)?;
            Ok(parse_markdown(&text, Some(path.to_path_buf())))
        }
        "rtf" => {
            let text = read_text_file(path)?;
            let fallback = title_from_path(Some(path));
            Ok(parse_rtf(&text, &fallback, Some(path.to_path_buf())))
        }
        "html" | "htm" => {
            let text = read_text_file(path)?;
            let fallback = title_from_path(Some(path));
            Ok(parse_html(&text, &fallback, Some(path.to_path_buf())))
        }
        "txt" | "log" | "" => {
            let text = read_text_file(path)?;
            let fallback = title_from_path(Some(path));
            Ok(parse_plain_text(&text, &fallback, Some(path.to_path_buf())))
        }
        other => Err(format!(
            "Unsupported book format '.{other}'. OctoKing Reader supports .md, .markdown, .txt, .log, .rtf, .html, .htm, and .epub."
        )),
    }
}

fn read_text_file(path: &Path) -> Result<String, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
