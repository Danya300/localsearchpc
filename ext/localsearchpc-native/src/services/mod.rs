pub mod db;
pub mod extract;
pub mod indexer;
pub mod model;
pub mod search;
pub mod selftest;
pub mod settings;
pub mod textproc;
pub mod types;

use anyhow::Context;
use model::ModelService;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use types::{AppStateView, IndexStats, Settings};

impl Core {
    pub fn open(data_dir: PathBuf) -> anyhow::Result<Core> {
        open_core(data_dir)
    }
}

pub struct IndexerState {
    pub running: AtomicBool,
    pub cancel: AtomicBool,
    pub progress: Mutex<types::IndexProgress>,
    pub pending: Mutex<Option<bool>>,
}

impl IndexerState {
    pub fn new() -> Self {
        Self {
            running: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            progress: Mutex::new(types::IndexProgress::default()),
            pending: Mutex::new(None),
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn snapshot(&self) -> types::IndexProgress {
        let mut progress = self.progress.lock().map(|p| p.clone()).unwrap_or_default();
        progress.running = self.is_running();
        progress
    }
}

pub struct Core {
    pub data_dir: PathBuf,
    pub rt: tokio::runtime::Runtime,
    pub conn: Arc<Mutex<libsql::Connection>>,
    pub model: Arc<ModelService>,
    pub settings: Mutex<Settings>,
    pub indexer: IndexerState,
    pub started: AtomicBool,
    pub folder_picking: AtomicBool,
    pub version: &'static str,
}

pub fn data_dir() -> PathBuf {
    if let Ok(app_data) = std::env::var("APPDATA") {
        if !app_data.trim().is_empty() {
            let base = Path::new(&app_data);
            let dir = base.join("LocalSearchPC");
            let legacy = base.join("Linza");
            if !dir.join("settings.json").exists() && legacy.join("settings.json").exists() {
                let _ = std::fs::create_dir_all(&dir);
                for name in ["settings.json", "index.db", "index.db-wal", "index.db-shm"] {
                    let source = legacy.join(name);
                    if source.exists() {
                        let _ = std::fs::copy(source, dir.join(name));
                    }
                }
            }
            return dir;
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".localsearchpc-data")
}

pub fn resources_dir() -> PathBuf {
    if let Ok(value) =
        std::env::var("LOCALSEARCHPC_RESOURCES").or_else(|_| std::env::var("LINZA_RESOURCES"))
    {
        let path = PathBuf::from(value);
        if path.join("llama").exists() {
            return path;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("resources");
            if candidate.join("llama").exists() {
                return candidate;
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut dir = Some(cwd.as_path());
        for _ in 0..6 {
            if let Some(current) = dir {
                let candidate = current.join("resources");
                if candidate.join("llama").exists() {
                    return candidate;
                }
                dir = current.parent();
            }
        }
    }
    PathBuf::from("resources")
}

fn open_core(data_dir: PathBuf) -> anyhow::Result<Core> {
    std::fs::create_dir_all(&data_dir)?;
    std::fs::create_dir_all(data_dir.join("logs"))?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .context("Не удалось создать runtime индекса")?;
    let database = rt.block_on(db::open(&data_dir))?;
    let connection = rt.block_on(db::connect(&database))?;
    let resources = resources_dir();
    let model = Arc::new(ModelService::new(
        resources.join("llama").join("llama-server.exe"),
        resources.join("models").join("embeddinggemma-2-Q8_0.gguf"),
        data_dir.join("logs").join("llama.log"),
    ));
    Ok(Core {
        data_dir,
        rt,
        conn: Arc::new(Mutex::new(connection)),
        model,
        settings: Mutex::new(Settings::default()),
        indexer: IndexerState::new(),
        started: AtomicBool::new(false),
        folder_picking: AtomicBool::new(false),
        version: env!("CARGO_PKG_VERSION"),
    })
}

pub fn core() -> &'static Arc<Core> {
    SERVICES.get_or_init(|| {
        let core = open_core(data_dir()).expect("Не удалось открыть данные LocalSearchPC");
        let settings = settings::load(&core.data_dir);
        *core.settings.lock().unwrap() = settings;
        Arc::new(core)
    })
}

fn ensure_started(core: &Arc<Core>) {
    if core
        .started
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let core = core.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            let _ = core.model.start();
            let folders = core
                .settings
                .lock()
                .map(|settings| settings.folders.clone())
                .unwrap_or_default();
            if !folders.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(600));
                indexer::request_start(&core, false);
            }
        });
    }
}

pub fn log_line(message: &str) {
    let path = data_dir().join("logs").join("app.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(file, "[{}] {}", db::now_ms(), message);
    }
}

pub fn dispatch(route: &str, body: &str) -> Result<String, String> {
    log_line(&format!("dispatch start {route}"));
    let core = core().clone();
    let payload: Value = if body.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(body).unwrap_or(Value::Null)
    };
    let result: Result<Value, String> = match route {
        "/state" => {
            ensure_started(&core);
            Ok(state_view(&core))
        }
        "/choose-folders" => choose_folders(&core),
        "/add-folder" => add_folder(&core, &payload),
        "/remove-folder" => remove_folder(&core, &payload),
        "/start-index" => {
            ensure_started(&core);
            let force = payload.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(indexer::request_start(&core, force))
        }
        "/cancel-index" => {
            core.indexer.cancel();
            Ok(json!({ "state": core.indexer.snapshot() }))
        }
        "/search" => {
            ensure_started(&core);
            let query = payload
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            search::run(&core, &query)
                .map(|response| serde_json::to_value(response).unwrap_or(Value::Null))
                .map_err(err_string)
        }
        "/open-file" => open_file(&core, &payload),
        "/show-in-folder" => show_in_folder(&core, &payload),
        "/clear-index" => clear_index(&core),
        "/open-data-dir" => {
            let _ = open::that(&core.data_dir);
            Ok(json!({ "ok": true }))
        }
        "/open-logs" => {
            let logs = core.data_dir.join("logs");
            let _ = std::fs::create_dir_all(&logs);
            let _ = open::that(&logs);
            Ok(json!({ "ok": true }))
        }
        "/self-test" => {
            let payload = selftest::run_checks();
            core.model.stop();
            Ok(payload)
        }
        _ => Err(format!("Неизвестный маршрут: {route}")),
    };
    match result {
        Ok(value) => {
            log_line(&format!("dispatch ok {route}"));
            serde_json::to_string(&value).map_err(|err| err.to_string())
        }
        Err(err) => {
            log_line(&format!("dispatch err {route}: {err}"));
            serde_json::to_string(&json!({ "ok": false, "error": err }))
                .map_err(|err| err.to_string())
        }
    }
}

fn state_view(core: &Arc<Core>) -> Value {
    log_line("state: begin");
    let index: IndexStats = core
        .rt
        .block_on(async {
            let guard = core.conn.lock().unwrap();
            db::stats(&guard).await
        })
        .unwrap_or_default();
    log_line("state: stats done");
    let folders = core
        .settings
        .lock()
        .map(|settings| settings.folders.clone())
        .unwrap_or_default();
    serde_json::to_value(AppStateView {
        folders,
        index,
        model: core.model.status(),
        indexing: core.indexer.snapshot(),
        version: core.version,
        data_dir: core.data_dir.to_string_lossy().to_string(),
        folder_picking: core.folder_picking.load(Ordering::SeqCst),
    })
    .unwrap_or(Value::Null)
}

fn choose_folders(core: &Arc<Core>) -> Result<Value, String> {
    if core.folder_picking.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Ok(json!({ "ok": false, "error": "Диалог уже открыт" }));
    }
    let core = core.clone();
    std::thread::spawn(move || {
        let picked = rfd::FileDialog::new()
            .set_title("Выберите папки для поиска")
            .pick_folders()
            .unwrap_or_default();
        if !picked.is_empty() {
            let new_folders: Vec<String> = picked
                .iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect();
            let added = {
                let mut guard = core.settings.lock().unwrap();
                let added = settings::add(&mut guard.folders, new_folders);
                let _ = settings::save(&core.data_dir, &guard);
                added
            };
            if added > 0 {
                indexer::request_start(&core, false);
            }
        }
        core.folder_picking.store(false, Ordering::SeqCst);
    });
    Ok(json!({ "ok": true }))
}

fn add_folder(core: &Arc<Core>, payload: &Value) -> Result<Value, String> {
    let folder_path = payload
        .get("folderPath")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let path = PathBuf::from(folder_path);
    let metadata = std::fs::metadata(&path).map_err(|_| "Путь недоступен".to_string())?;
    if !metadata.is_dir() && !metadata.is_file() {
        return Ok(json!({ "ok": false, "error": "Это не папка и не файл" }));
    }
    let (folders, added) = {
        let mut guard = core.settings.lock().unwrap();
        let added = settings::add(&mut guard.folders, vec![folder_path.to_string()]);
        settings::save(&core.data_dir, &guard).map_err(err_string)?;
        (guard.folders.clone(), added)
    };
    if added > 0 {
        indexer::request_start(core, false);
    }
    Ok(json!({ "ok": true, "folders": folders }))
}

fn remove_folder(core: &Arc<Core>, payload: &Value) -> Result<Value, String> {
    let folder_path = payload
        .get("folderPath")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let folders = {
        let mut guard = core.settings.lock().unwrap();
        settings::remove(&mut guard.folders, folder_path);
        settings::save(&core.data_dir, &guard).map_err(err_string)?;
        guard.folders.clone()
    };
    let index: IndexStats = {
        let guard = core.conn.lock().unwrap();
        core.rt
            .block_on(async { db::delete_under(&guard, folder_path).await })
            .map_err(err_string)?;
        core.rt
            .block_on(async { db::stats(&guard).await })
            .map_err(err_string)?
    };
    if core.indexer.is_running() {
        core.indexer.cancel();
        indexer::request_start(core, false);
    }
    Ok(json!({ "ok": true, "folders": folders, "index": index }))
}

fn open_file(core: &Arc<Core>, payload: &Value) -> Result<Value, String> {
    let file_path = payload
        .get("filePath")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let known = {
        let guard = core.conn.lock().unwrap();
        core.rt
            .block_on(async { db::get_file_id(&guard, file_path).await })
            .map_err(err_string)?
            .is_some()
    };
    if !known {
        return Ok(json!({ "ok": false, "error": "Файл отсутствует в индексе" }));
    }
    match open::that(file_path) {
        Ok(()) => Ok(json!({ "ok": true })),
        Err(err) => Ok(json!({ "ok": false, "error": err.to_string() })),
    }
}

fn show_in_folder(core: &Arc<Core>, payload: &Value) -> Result<Value, String> {
    let file_path = payload
        .get("filePath")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let known = {
        let guard = core.conn.lock().unwrap();
        core.rt
            .block_on(async { db::get_file_id(&guard, file_path).await })
            .map_err(err_string)?
            .is_some()
    };
    if !known {
        return Ok(json!({ "ok": false, "error": "Файл отсутствует в индексе" }));
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{file_path}"))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let parent = Path::new(file_path).parent().map(Path::to_path_buf);
        if let Some(parent) = parent {
            let _ = open::that(parent);
        }
    }
    Ok(json!({ "ok": true }))
}

fn clear_index(core: &Arc<Core>) -> Result<Value, String> {
    if core.indexer.is_running() {
        core.indexer.cancel();
        for _ in 0..100 {
            if !core.indexer.is_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    }
    let index: IndexStats = {
        let guard = core.conn.lock().unwrap();
        core.rt.block_on(async {
            db::clear(&guard).await?;
            db::stats(&guard).await
        })
    }
    .map_err(err_string)?;
    Ok(serde_json::to_value(index).unwrap_or(Value::Null))
}

pub fn err_string<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

static SERVICES: OnceLock<Arc<Core>> = OnceLock::new();
