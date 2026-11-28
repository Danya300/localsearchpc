use super::types::Settings;
use anyhow::Result;
use std::fs;
use std::path::Path;

pub fn load(data_dir: &Path) -> Settings {
    let file = data_dir.join("settings.json");
    let mut settings = fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default();
    settings.folders = normalize(settings.folders);
    settings
}

pub fn save(data_dir: &Path, settings: &Settings) -> Result<()> {
    fs::create_dir_all(data_dir)?;
    let tmp = data_dir.join("settings.json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    fs::rename(&tmp, data_dir.join("settings.json"))?;
    Ok(())
}

pub fn normalize(folders: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for folder in folders {
        let trimmed = folder
            .trim()
            .trim_end_matches(|c| c == '\\' || c == '/')
            .to_string();
        if trimmed.is_empty() {
            continue;
        }
        if !out
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&trimmed))
        {
            out.push(trimmed);
        }
    }
    out
}

pub fn add(folders: &mut Vec<String>, new_folders: Vec<String>) -> usize {
    let before = folders.len();
    let mut merged = folders.clone();
    merged.extend(new_folders);
    *folders = normalize(merged);
    folders.len().saturating_sub(before)
}

pub fn remove(folders: &mut Vec<String>, folder: &str) -> bool {
    let target = folder.trim().trim_end_matches(|c| c == '\\' || c == '/');
    let before = folders.len();
    folders.retain(|existing| !existing.eq_ignore_ascii_case(target));
    folders.len() != before
}
