use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub folders: Vec<String>,
    pub auto_index: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            auto_index: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub state: String,
    pub message: String,
    pub detail: Option<String>,
}

impl Default for ModelStatus {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            message: "Модель не запущена".into(),
            detail: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexProgress {
    pub running: bool,
    pub phase: String,
    pub message: String,
    pub found: u64,
    pub total: u64,
    pub indexed: u64,
    pub skipped: u64,
    pub errors: u64,
    pub chunks: u64,
    pub current: String,
    pub last_error: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexStats {
    pub files: u64,
    pub chunks: u64,
    pub vector_bytes: u64,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateView {
    pub folders: Vec<String>,
    pub index: IndexStats,
    pub model: ModelStatus,
    pub indexing: IndexProgress,
    pub version: &'static str,
    pub data_dir: String,
    pub folder_picking: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub dir: String,
    pub category: String,
    pub score: f64,
    pub semantic: f64,
    pub lexical: f64,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub results: Vec<SearchResult>,
    pub mode: String,
    pub took_ms: u64,
}
