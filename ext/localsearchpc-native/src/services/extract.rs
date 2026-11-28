use super::textproc;
use calamine::{open_workbook_auto, Reader};
use encoding_rs::{IBM866, KOI8_R, WINDOWS_1251};
use quick_xml::events::Event;
use quick_xml::{Reader as XmlReader, XmlVersion};
use std::fs;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PDF_BYTES: u64 = 12 * 1024 * 1024;
const MAX_OFFICE_BYTES: u64 = 12 * 1024 * 1024;
const MAX_CHARS: usize = 120_000;
const MAX_CHUNKS: usize = 64;
const CHUNK_SIZE: usize = 1000;
const CHUNK_OVERLAP: usize = 150;

pub fn extract_file(path: &Path, ext: &str, size: u64) -> String {
    let text = match ext {
        "pdf" => {
            if size > MAX_PDF_BYTES {
                String::new()
            } else {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    pdf_extract::extract_text(path).unwrap_or_default()
                }))
                .unwrap_or_default()
            }
        }
        "docx" | "pptx" | "odt" => {
            if size > MAX_OFFICE_BYTES {
                String::new()
            } else {
                extract_zip_xml(path, ext).unwrap_or_default()
            }
        }
        "xlsx" | "xls" | "xlsm" | "ods" => {
            if size > MAX_OFFICE_BYTES {
                String::new()
            } else {
                extract_spreadsheet(path).unwrap_or_default()
            }
        }
        _ if textproc::is_text_ext(ext) => {
            if size > MAX_TEXT_BYTES {
                String::new()
            } else {
                fs::read(path)
                    .map(|bytes| {
                        let mut text = decode_text(&bytes);
                        if ext == "html" || ext == "htm" {
                            text = strip_html(&text);
                        } else if ext == "rtf" {
                            text = strip_rtf(&text);
                        }
                        text
                    })
                    .unwrap_or_default()
            }
        }
        _ => String::new(),
    };
    normalize_text(&text).chars().take(MAX_CHARS).collect()
}

fn decode_text(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.trim_start_matches('\u{feff}').to_string();
    }
    let mut best = String::new();
    let mut best_score = f64::NEG_INFINITY;
    for encoding in [WINDOWS_1251, IBM866, KOI8_R] {
        let (decoded, _, _) = encoding.decode(bytes);
        let score = text_score(&decoded);
        if score > best_score {
            best_score = score;
            best = decoded.into_owned();
        }
    }
    best
}

fn text_score(text: &str) -> f64 {
    let common = "оеаинтсрвлкмдпуяыьгзбчйхжшюцщэфъё";
    let mut score = 0.0;
    for ch in text.chars().take(12000) {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        if lower.is_whitespace() {
            score += 1.0;
        } else if ('а'..='я').contains(&lower) || lower == 'ё' {
            score += if common.contains(lower) { 2.0 } else { 0.25 };
        } else if lower.is_ascii_alphanumeric() {
            score += 0.55;
        } else if ".,;:!?()-\"'«»/\\{}[]".contains(lower) {
            score += 0.15;
        } else {
            score -= 1.5;
        }
    }
    score
}

pub fn normalize_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    let mut newlines = 0;
    for ch in text.chars() {
        match ch {
            '\u{feff}' | '\u{0000}' | '\r' => {}
            '\n' => {
                if newlines < 2 {
                    out.push('\n');
                    newlines += 1;
                }
                pending_space = false;
            }
            '\t' | '\u{000b}' | '\u{000c}' | ' ' => {
                if !pending_space {
                    out.push(' ');
                    pending_space = true;
                }
            }
            _ => {
                out.push(ch);
                pending_space = false;
                newlines = 0;
            }
        }
    }
    out.trim().to_string()
}

pub fn chunk_text(text: &str) -> Vec<String> {
    let normalized = normalize_text(text);
    let chars: Vec<char> = normalized.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    if chars.len() <= CHUNK_SIZE {
        return vec![normalized];
    }
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < chars.len() && chunks.len() < MAX_CHUNKS {
        let mut end = (start + CHUNK_SIZE).min(chars.len());
        if end < chars.len() {
            let slice = &chars[start..end];
            if let Some(pos) = slice.iter().rposition(|ch| *ch == '\n') {
                if pos > CHUNK_SIZE / 2 {
                    end = start + pos;
                }
            } else if let Some(pos) = slice.iter().rposition(|ch| *ch == ' ') {
                if pos > (CHUNK_SIZE * 3) / 5 {
                    end = start + pos;
                }
            }
        }
        let chunk: String = chars[start..end].iter().collect();
        let trimmed = chunk.trim();
        if trimmed.chars().count() >= 20 {
            chunks.push(trimmed.to_string());
        }
        if end >= chars.len() {
            break;
        }
        start = end.saturating_sub(CHUNK_OVERLAP).max(start + 1);
    }
    chunks
}

fn xml_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        if let Some(end) = rest.find(';') {
            let entity = &rest[1..end];
            let replacement = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = replacement {
                out.push(ch);
                rest = &rest[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

fn xml_text(xml: &str) -> String {
    let mut reader = XmlReader::from_str(xml);
    let mut out = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Text(text)) => {
                out.push_str(&text.xml_content(XmlVersion::Explicit1_0));
                out.push(' ');
            }
            Ok(Event::End(_)) => out.push(' '),
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        if out.len() > MAX_CHARS * 4 {
            break;
        }
    }
    xml_unescape(&out)
}

fn extract_zip_xml(path: &Path, ext: &str) -> anyhow::Result<String> {
    let file = fs::File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|name| name.ok().map(|name| name.to_string()))
        .collect();
    let mut selected: Vec<String> = Vec::new();
    for name in names {
        let lower = name.to_lowercase();
        let take = match ext {
            "docx" => {
                lower == "word/document.xml"
                    || (lower.starts_with("word/header") && lower.ends_with(".xml"))
                    || (lower.starts_with("word/footer") && lower.ends_with(".xml"))
            }
            "pptx" => {
                (lower.starts_with("ppt/slides/slide") && lower.ends_with(".xml"))
                    || (lower.starts_with("ppt/notesslides/") && lower.ends_with(".xml"))
            }
            "odt" => lower == "content.xml",
            _ => false,
        };
        if take {
            selected.push(name);
        }
    }
    selected.sort();
    let mut out = String::new();
    for name in selected {
        if out.chars().count() >= MAX_CHARS {
            break;
        }
        if let Ok(mut entry) = archive.by_name(&name) {
            let mut xml = String::new();
            if entry.read_to_string(&mut xml).is_ok() {
                out.push_str(&xml_text(&xml));
                out.push('\n');
            }
        }
    }
    Ok(out)
}

fn extract_spreadsheet(path: &Path) -> anyhow::Result<String> {
    let mut workbook = open_workbook_auto(path)?;
    let sheets = workbook.sheet_names().to_owned();
    let mut out = String::new();
    for sheet in sheets {
        if out.chars().count() >= MAX_CHARS {
            break;
        }
        if let Ok(range) = workbook.worksheet_range(&sheet) {
            out.push_str(&sheet);
            out.push('\n');
            for row in range.rows() {
                let mut line = Vec::new();
                for cell in row {
                    let value = cell.to_string();
                    if !value.trim().is_empty() {
                        line.push(value);
                    }
                }
                if !line.is_empty() {
                    out.push_str(&line.join("\t"));
                    out.push('\n');
                }
                if out.chars().count() >= MAX_CHARS {
                    break;
                }
            }
        }
    }
    Ok(out)
}

fn find_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let target = needle.as_bytes();
    if target.is_empty() || bytes.len() < target.len() {
        return None;
    }
    (from..=bytes.len() - target.len())
        .find(|&index| bytes[index..index + target.len()].eq_ignore_ascii_case(target))
}

fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut index = 0usize;
    while index < html.len() {
        if find_ci(html, "<script", index) == Some(index) {
            if let Some(end) = find_ci(html, "</script>", index) {
                index = end + "</script>".len();
                continue;
            }
        }
        if find_ci(html, "<style", index) == Some(index) {
            if let Some(end) = find_ci(html, "</style>", index) {
                index = end + "</style>".len();
                continue;
            }
        }
        if html.as_bytes()[index] == b'<' {
            if let Some(end) = html[index..].find('>') {
                out.push(' ');
                index += end + 1;
                continue;
            }
        }
        let ch = html[index..].chars().next().unwrap_or(' ');
        out.push(ch);
        index += ch.len_utf8();
    }
    xml_unescape(&out)
}

fn strip_rtf(rtf: &str) -> String {
    let mut out = String::with_capacity(rtf.len());
    let mut chars = rtf.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                let mut word = String::new();
                while let Some(next) = chars.peek().copied() {
                    if next.is_ascii_alphabetic() {
                        word.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if word == "par" || word == "line" {
                    out.push('\n');
                }
                if chars.peek() == Some(&' ') {
                    chars.next();
                }
            }
            '{' | '}' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}
