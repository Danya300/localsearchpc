use rust_stemmers::{Algorithm, Stemmer};
use std::path::Path;

const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "svg", "ico",
    "avif",
];
const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "m4v", "wmv", "flv", "mpg", "mpeg", "3gp", "ts", "m2ts",
];
const AUDIO_EXTS: &[&str] = &[
    "mp3", "wav", "flac", "ogg", "m4a", "aac", "wma", "opus", "aiff", "mid", "midi",
];
const DOC_EXTS: &[&str] = &["pdf", "doc", "docx", "odt", "rtf", "txt", "md", "markdown", "tex"];
const SHEET_EXTS: &[&str] = &["xls", "xlsx", "xlsm", "csv", "tsv", "ods"];
const PRESENTATION_EXTS: &[&str] = &["ppt", "pptx", "odp"];
const ARCHIVE_EXTS: &[&str] = &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst", "iso"];
const EBOOK_EXTS: &[&str] = &["epub", "fb2", "mobi", "azw", "azw3", "djvu"];
const CODE_EXTS: &[&str] = &[
    "js", "mjs", "cjs", "jsx", "ts", "tsx", "vue", "svelte", "py", "java", "kt", "kts", "c",
    "h", "cc", "cpp", "cxx", "hpp", "hh", "cs", "go", "rs", "php", "rb", "swift", "scala",
    "lua", "pl", "r", "sql", "sh", "bash", "zsh", "fish", "bat", "cmd", "ps1", "psm1", "html",
    "htm", "css", "scss", "sass", "less", "json", "jsonl", "ndjson", "xml", "yaml", "yml",
    "toml", "ini", "cfg", "conf", "env", "properties", "cmake", "gradle", "dockerfile",
    "makefile",
];

const TEXT_EXTS: &[&str] = &[
    "txt", "md", "markdown", "mdx", "rst", "log", "csv", "tsv", "json", "jsonl", "ndjson",
    "xml", "yaml", "yml", "toml", "ini", "cfg", "conf", "env", "properties", "html", "htm",
    "css", "scss", "sass", "less", "js", "mjs", "cjs", "jsx", "ts", "tsx", "vue", "svelte",
    "py", "java", "kt", "kts", "c", "h", "cc", "cpp", "cxx", "hpp", "hh", "cs", "go", "rs",
    "php", "rb", "swift", "scala", "lua", "pl", "r", "sql", "sh", "bash", "zsh", "fish", "bat",
    "cmd", "ps1", "psm1", "dockerfile", "makefile", "cmake", "gradle", "tex", "bib", "srt",
    "vtt", "rtf",
];

pub fn ext_for_path(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name == "dockerfile" || name == "makefile" || name == "cmakelists.txt" {
        return name;
    }
    path.extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn category_for_ext(ext: &str) -> &'static str {
    if IMAGE_EXTS.contains(&ext) {
        "image"
    } else if VIDEO_EXTS.contains(&ext) {
        "video"
    } else if AUDIO_EXTS.contains(&ext) {
        "audio"
    } else if SHEET_EXTS.contains(&ext) {
        "spreadsheet"
    } else if PRESENTATION_EXTS.contains(&ext) {
        "presentation"
    } else if ARCHIVE_EXTS.contains(&ext) {
        "archive"
    } else if EBOOK_EXTS.contains(&ext) {
        "ebook"
    } else if DOC_EXTS.contains(&ext) {
        "document"
    } else if CODE_EXTS.contains(&ext) {
        "code"
    } else {
        "other"
    }
}

pub fn is_text_ext(ext: &str) -> bool {
    TEXT_EXTS.contains(&ext)
}

fn is_cyrillic(ch: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&ch) || ch == 'ё' || ch == 'Ё'
}

thread_local! {
    static RU_STEMMER: Stemmer = Stemmer::create(Algorithm::Russian);
    static EN_STEMMER: Stemmer = Stemmer::create(Algorithm::English);
}

pub fn stem_token(token: &str) -> String {
    if token.chars().any(is_cyrillic) {
        RU_STEMMER.with(|stemmer| stemmer.stem(token).to_string())
    } else if token.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        EN_STEMMER.with(|stemmer| stemmer.stem(token).to_string())
    } else {
        token.to_string()
    }
}

pub fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_string())
        .collect()
}

pub fn stem_text(text: &str) -> String {
    tokens(text)
        .iter()
        .map(|token| stem_token(token))
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_stopword(token: &str) -> bool {
    matches!(
        token,
        "и" | "в" | "во" | "на" | "с" | "со" | "по" | "для" | "про" | "о" | "об" | "из" | "у"
            | "к" | "ко" | "от" | "до" | "за" | "под" | "над" | "при" | "без" | "или" | "а"
            | "но" | "не" | "что" | "как" | "где" | "когда" | "это" | "все" | "файл" | "файлы"
            | "файлов" | "найди" | "покажи" | "мне" | "the" | "a" | "an" | "of" | "in" | "on"
            | "with" | "for" | "to" | "about" | "find" | "show" | "all" | "files" | "file"
    )
}

fn synonyms(stem: &str) -> &'static [&'static str] {
    match stem {
        "кошк" => &["кот", "котенок"],
        "кот" => &["кошк", "котенок"],
        "котенок" => &["кот", "кошк"],
        "собак" => &["пес", "щенок", "щенк"],
        "пес" => &["собак", "щенок", "щенк"],
        "щенок" | "щенк" => &["собак", "пес"],
        "автомобил" => &["машин", "авто"],
        "машин" => &["автомобил", "авто"],
        "документ" => &["файл"],
        "файл" => &["документ"],
        "фото" => &["картинк", "изображени", "снимок"],
        "картинк" => &["фото", "изображени", "снимок"],
        "изображени" => &["фото", "картинк", "снимок"],
        "видео" => &["фильм", "ролик", "клип"],
        "фильм" => &["видео", "ролик", "клип"],
        "музык" => &["аудио", "песн", "трек"],
        "аудио" => &["музык", "звук", "песн"],
        "песн" => &["музык", "аудио", "трек"],
        "dog" => &["puppi", "canin"],
        "puppi" => &["dog", "canin"],
        "cat" => &["kitten", "felin"],
        "kitten" => &["cat", "felin"],
        _ => &[],
    }
}

#[derive(Debug, Clone, Default)]
pub struct QueryIntent {
    pub categories: Vec<String>,
    pub exts: Vec<String>,
    pub semantic: String,
    pub category_only: bool,
}

struct CategoryRule {
    root: &'static str,
    categories: &'static [&'static str],
    exts: &'static [&'static str],
}

const CATEGORY_RULES: &[CategoryRule] = &[
    CategoryRule { root: "видео", categories: &["video"], exts: &[] },
    CategoryRule { root: "фильм", categories: &["video"], exts: &[] },
    CategoryRule { root: "ролик", categories: &["video"], exts: &[] },
    CategoryRule { root: "клип", categories: &["video"], exts: &[] },
    CategoryRule { root: "video", categories: &["video"], exts: &[] },
    CategoryRule { root: "фото", categories: &["image"], exts: &[] },
    CategoryRule { root: "фотограф", categories: &["image"], exts: &[] },
    CategoryRule { root: "картин", categories: &["image"], exts: &[] },
    CategoryRule { root: "изображен", categories: &["image"], exts: &[] },
    CategoryRule { root: "снимок", categories: &["image"], exts: &[] },
    CategoryRule { root: "image", categories: &["image"], exts: &[] },
    CategoryRule { root: "photo", categories: &["image"], exts: &[] },
    CategoryRule { root: "документ", categories: &["document"], exts: &[] },
    CategoryRule { root: "офисн", categories: &["document", "spreadsheet", "presentation"], exts: &[] },
    CategoryRule { root: "pdf", categories: &["document"], exts: &["pdf"] },
    CategoryRule { root: "ворд", categories: &["document"], exts: &["doc", "docx", "rtf", "odt"] },
    CategoryRule { root: "word", categories: &["document"], exts: &["doc", "docx", "rtf", "odt"] },
    CategoryRule { root: "docx", categories: &["document"], exts: &["docx"] },
    CategoryRule { root: "эксел", categories: &["spreadsheet"], exts: &["xls", "xlsx", "xlsm", "csv", "ods"] },
    CategoryRule { root: "excel", categories: &["spreadsheet"], exts: &["xls", "xlsx", "xlsm", "csv", "ods"] },
    CategoryRule { root: "таблиц", categories: &["spreadsheet"], exts: &[] },
    CategoryRule { root: "spreadsheet", categories: &["spreadsheet"], exts: &[] },
    CategoryRule { root: "презентац", categories: &["presentation"], exts: &[] },
    CategoryRule { root: "powerpoint", categories: &["presentation"], exts: &["ppt", "pptx", "odp"] },
    CategoryRule { root: "ppt", categories: &["presentation"], exts: &["ppt", "pptx", "odp"] },
    CategoryRule { root: "музык", categories: &["audio"], exts: &[] },
    CategoryRule { root: "аудио", categories: &["audio"], exts: &[] },
    CategoryRule { root: "песн", categories: &["audio"], exts: &[] },
    CategoryRule { root: "audio", categories: &["audio"], exts: &[] },
    CategoryRule { root: "music", categories: &["audio"], exts: &[] },
    CategoryRule { root: "архив", categories: &["archive"], exts: &[] },
    CategoryRule { root: "archive", categories: &["archive"], exts: &[] },
    CategoryRule { root: "zip", categories: &["archive"], exts: &["zip", "rar", "7z", "tar", "gz"] },
    CategoryRule { root: "код", categories: &["code"], exts: &[] },
    CategoryRule { root: "code", categories: &["code"], exts: &[] },
    CategoryRule { root: "программ", categories: &["code"], exts: &[] },
    CategoryRule { root: "книг", categories: &["ebook"], exts: &[] },
    CategoryRule { root: "ebook", categories: &["ebook"], exts: &[] },
    CategoryRule { root: "epub", categories: &["ebook"], exts: &["epub", "fb2", "mobi", "azw", "azw3"] },
];

pub fn detect_intent(query: &str) -> QueryIntent {
    let all_tokens = tokens(query);
    let mut categories: Vec<String> = Vec::new();
    let mut exts: Vec<String> = Vec::new();
    let mut remaining: Vec<String> = Vec::new();

    for token in &all_tokens {
        let mut matched = false;
        for rule in CATEGORY_RULES {
            if token.starts_with(rule.root)
                || (rule.root.starts_with(token.as_str()) && token.len() >= 3)
            {
                matched = true;
                for category in rule.categories {
                    if !categories.iter().any(|existing| existing == category) {
                        categories.push((*category).to_string());
                    }
                }
                for ext in rule.exts {
                    if !exts.iter().any(|existing| existing == ext) {
                        exts.push((*ext).to_string());
                    }
                }
            }
        }
        if !matched && !is_stopword(token) {
            remaining.push(token.clone());
        }
    }

    let category_only = remaining.is_empty() && (!categories.is_empty() || !exts.is_empty());
    QueryIntent {
        categories,
        exts,
        semantic: remaining.join(" "),
        category_only,
    }
}

pub fn build_fts_match(query: &str) -> Option<String> {
    let mut stems: Vec<String> = Vec::new();
    for token in tokens(query) {
        if token.chars().count() < 2 || is_stopword(&token) {
            continue;
        }
        let stem = stem_token(&token);
        if !stem.is_empty() {
            stems.push(stem);
        }
    }
    let mut expanded: Vec<String> = Vec::new();
    for stem in stems {
        if !expanded.iter().any(|existing| existing == &stem) {
            expanded.push(stem.clone());
        }
        for extra in synonyms(&stem) {
            if !expanded.iter().any(|existing| existing == extra) {
                expanded.push((*extra).to_string());
            }
        }
    }
    if expanded.is_empty() {
        return None;
    }
    Some(
        expanded
            .iter()
            .map(|stem| format!("\"{}\"", stem.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" OR "),
    )
}

pub fn raw_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for token in tokens(query) {
        if token.chars().count() >= 2 && !is_stopword(&token) && !terms.contains(&token) {
            terms.push(token);
        }
    }
    terms
}

pub fn make_snippet(text: &str, terms: &[String], max_len: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return String::new();
    }
    if clean.chars().count() <= max_len {
        return clean;
    }
    let lower = clean.to_lowercase();
    let mut index: Option<usize> = None;
    for term in terms {
        if let Some(found) = lower.find(term) {
            if index.map_or(true, |current| found < current) {
                index = Some(found);
            }
        }
    }
    let chars: Vec<char> = clean.chars().collect();
    let total = chars.len();
    let char_index = index
        .map(|byte_index| lower[..byte_index.min(lower.len())].chars().count())
        .unwrap_or(0);
    let start = char_index
        .saturating_sub(90)
        .min(total.saturating_sub(max_len));
    let end = (start + max_len).min(total);
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(chars[start..end].iter());
    if end < total {
        out.push('…');
    }
    out
}
