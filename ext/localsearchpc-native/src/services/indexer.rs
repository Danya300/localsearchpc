use super::{db, extract, textproc, Core};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, UNIX_EPOCH};
use walkdir::WalkDir;

fn is_under(path: &str, root: &str) -> bool {
    let p = normalize_key(path);
    let r = normalize_key(root);
    p == r || p.starts_with(&(r + "\\"))
}

const SKIP_DIRS: &[&str] = &[
    "node_modules", ".git", ".svn", ".hg", "__pycache__", ".venv", "venv", "env", ".idea",
    ".vscode", ".gradle", ".m2", ".nuget", ".cargo", ".rustup", ".conda", ".cache",
    "$recycle.bin", "system volume information", "windows", "winsxs", "program files",
    "program files (x86)", "programdata", "recovery", "perflogs", "$winreagent", "appdata",
];

const MAX_FILES: usize = 200_000;

#[derive(Clone)]
struct FileEntry {
    path: String,
    name: String,
    ext: String,
    category: String,
    size: u64,
    mtime: i64,
}

struct ScanResult {
    files: Vec<FileEntry>,
    valid_roots: Vec<PathBuf>,
    errors: u64,
    cancelled: bool,
    last_error: String,
}

pub fn request_start(core: &std::sync::Arc<Core>, force: bool) -> serde_json::Value {
    if core
        .indexer
        .running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        if let Ok(mut pending) = core.indexer.pending.lock() {
            let current = pending.unwrap_or(false);
            *pending = Some(current || force);
        }
        return json!({ "started": false, "reason": "already-running", "queued": true, "state": core.indexer.snapshot() });
    }
    let roots = core
        .settings
        .lock()
        .map(|settings| settings.folders.clone())
        .unwrap_or_default();
    if roots.is_empty() {
        core.indexer.running.store(false, Ordering::SeqCst);
        return json!({ "started": false, "reason": "no-folders", "queued": false, "state": core.indexer.snapshot() });
    }
    let state = core.indexer.snapshot();
    spawn_worker(core.clone(), roots, force);
    json!({ "started": true, "reason": null, "queued": false, "state": state })
}

fn spawn_worker(core: std::sync::Arc<Core>, roots: Vec<String>, force: bool) {
    std::thread::spawn(move || {
        let result = run(&core, roots, force);
        if let Err(err) = result {
            if let Ok(mut progress) = core.indexer.progress.lock() {
                progress.phase = "error".into();
                progress.message = err.to_string();
                progress.last_error = err.to_string();
                progress.running = false;
            }
        }
        core.indexer.running.store(false, Ordering::SeqCst);
        let next = core
            .indexer
            .pending
            .lock()
            .ok()
            .and_then(|mut pending| pending.take());
        if let Some(next_force) = next {
            let roots = core
                .settings
                .lock()
                .map(|settings| settings.folders.clone())
                .unwrap_or_default();
            if !roots.is_empty()
                && core
                    .indexer
                    .running
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                spawn_worker(core, roots, next_force);
            }
        }
    });
}

pub fn run(core: &std::sync::Arc<Core>, roots: Vec<String>, force: bool) -> anyhow::Result<()> {
    let started = Instant::now();
    core.indexer.cancel.store(false, Ordering::SeqCst);
    let mut progress = super::types::IndexProgress {
        running: true,
        phase: "scanning".into(),
        message: "Поиск файлов…".into(),
        ..Default::default()
    };
    *core.indexer.progress.lock().unwrap() = progress.clone();

    let scan = scan_roots(core, &roots);
    progress.found = scan.files.len() as u64;
    progress.total = scan.files.len() as u64;
    progress.errors = scan.errors;
    progress.last_error = scan.last_error.clone();
    if scan.cancelled || core.indexer.cancel.load(Ordering::SeqCst) {
        progress.phase = "cancelled".into();
        progress.message = "Индексация остановлена".into();
        progress.elapsed_ms = started.elapsed().as_millis() as u64;
        progress.running = false;
        *core.indexer.progress.lock().unwrap() = progress;
        return Ok(());
    }

    progress.phase = "indexing".into();
    progress.message = "Индексация файлов…".into();
    *core.indexer.progress.lock().unwrap() = progress.clone();

    let existing = {
        let guard = core.conn.lock().unwrap();
        core.rt.block_on(async {
            let mut rows = guard.query("SELECT path, mtime, size FROM files", ()).await?;
            let mut map = std::collections::HashMap::new();
            while let Some(row) = rows.next().await? {
                let path = row.get::<String>(0).unwrap_or_default();
                if path.is_empty() {
                    continue;
                }
                map.insert(
                    normalize_key(&path),
                    (
                        row.get::<i64>(1).unwrap_or(0),
                        row.get::<i64>(2).unwrap_or(0) as u64,
                        path,
                    ),
                );
            }
            Ok::<_, anyhow::Error>(map)
        })?
    };

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut last_emit = Instant::now();
    let mut pending: Vec<BatchFile> = Vec::new();
    let mut embed_texts: Vec<String> = Vec::new();

    for (position, file) in scan.files.iter().enumerate() {
        if core.indexer.cancel.load(Ordering::SeqCst) {
            break;
        }
        seen.insert(normalize_key(&file.path));
        progress.current = file.name.clone();

        if !force {
            if let Some((mtime, size, _)) = existing.get(&normalize_key(&file.path)) {
                if *mtime == file.mtime && *size == file.size {
                    progress.skipped += 1;
                    if last_emit.elapsed() > Duration::from_millis(120) {
                        *core.indexer.progress.lock().unwrap() = progress.clone();
                        last_emit = Instant::now();
                    }
                    continue;
                }
            }
        }

        progress.message = format!("Читаю: {}", file.name);
        *core.indexer.progress.lock().unwrap() = progress.clone();
        let text = extract::extract_file(Path::new(&file.path), &file.ext, file.size);
        let chunks = extract::chunk_text(&text);
        let search_chunks: Vec<String> = chunks
            .iter()
            .map(|chunk| textproc::stem_text(chunk))
            .collect();
        let should_embed = !chunks.is_empty()
            && (core.model.is_ready()
                || matches!(core.model.status().state.as_str(), "starting" | "loading"));
        if should_embed {
            embed_texts.extend(chunks.iter().cloned());
        }
        let search_name = format!(
            "{} {}",
            textproc::stem_text(&file.name),
            textproc::stem_text(&file.path)
        );
        pending.push(BatchFile {
            path: file.path.clone(),
            name: file.name.clone(),
            ext: file.ext.clone(),
            category: file.category.clone(),
            size: file.size,
            mtime: file.mtime,
            search_name,
            chunks,
            search_chunks,
            embeddings: Vec::new(),
            embedded: should_embed,
        });
        if embed_texts.len() >= 128 || pending.len() >= 32 {
            flush_embedding_batch(core, &mut pending, &mut embed_texts, &mut progress);
        }

        if last_emit.elapsed() > Duration::from_millis(120) || position + 1 == scan.files.len() {
            *core.indexer.progress.lock().unwrap() = progress.clone();
            last_emit = Instant::now();
        }
    }
    flush_embedding_batch(core, &mut pending, &mut embed_texts, &mut progress);

    if core.indexer.cancel.load(Ordering::SeqCst) {
        progress.phase = "cancelled".into();
        progress.message = "Индексация остановлена".into();
        progress.elapsed_ms = started.elapsed().as_millis() as u64;
        progress.running = false;
        *core.indexer.progress.lock().unwrap() = progress;
        return Ok(());
    }

    progress.message = "Удаление устаревших записей…".into();
    *core.indexer.progress.lock().unwrap() = progress.clone();
    let mut removed = 0u64;
    {
        let guard = core.conn.lock().unwrap();
        for (key, (_, _, path)) in &existing {
            if !seen.contains(key)
                && scan
                    .valid_roots
                    .iter()
                    .any(|root| is_under(path, &root.to_string_lossy()))
            {
                if core
                    .rt
                    .block_on(async { db::delete_path(&guard, path).await })
                    .is_ok()
                {
                    removed += 1;
                }
            }
        }
    }

    if core.model.is_ready() {
        progress.message = "Досчитываю эмбеддинги…".into();
        *core.indexer.progress.lock().unwrap() = progress.clone();
        for _ in 0..8 {
            if core.indexer.cancel.load(Ordering::SeqCst) {
                break;
            }
            let missing = {
                let guard = core.conn.lock().unwrap();
                core.rt
                    .block_on(async { db::chunks_without_embedding(&guard, 200).await })
            };
            let missing = match missing {
                Ok(missing) if !missing.is_empty() => missing,
                _ => break,
            };
            let texts: Vec<String> = missing.iter().map(|(_, text)| text.clone()).collect();
            let vectors = match core.model.embed(&texts) {
                Ok(vectors) if vectors.len() == missing.len() => vectors,
                _ => break,
            };
            let guard = core.conn.lock().unwrap();
            for ((id, _), vector) in missing.iter().zip(vectors.iter()) {
                let _ = core.rt.block_on(async {
                    db::set_embedding(&guard, *id, &vector_to_bytes(vector)).await
                });
            }
        }
    }

    progress.phase = "done".into();
    progress.message = if removed > 0 {
        format!("Индекс обновлён · удалено {removed}")
    } else {
        "Индекс обновлён".into()
    };
    progress.current.clear();
    progress.elapsed_ms = started.elapsed().as_millis() as u64;
    progress.running = false;
    *core.indexer.progress.lock().unwrap() = progress;
    Ok(())
}

struct BatchFile {
    path: String,
    name: String,
    ext: String,
    category: String,
    size: u64,
    mtime: i64,
    search_name: String,
    chunks: Vec<String>,
    search_chunks: Vec<String>,
    embeddings: Vec<Option<Vec<u8>>>,
    embedded: bool,
}

fn flush_embedding_batch(
    core: &std::sync::Arc<Core>,
    pending: &mut Vec<BatchFile>,
    embed_texts: &mut Vec<String>,
    progress: &mut super::types::IndexProgress,
) {
    if pending.is_empty() {
        return;
    }

    for file in pending.iter_mut() {
        file.embeddings = vec![None; file.chunks.len()];
    }

    let mut embed_errors = 0u64;
    if !embed_texts.is_empty() {
        progress.message = format!("Считаю эмбеддинги: {} фрагментов…", embed_texts.len());
        *core.indexer.progress.lock().unwrap() = progress.clone();
        match core.model.embed(embed_texts.as_slice()) {
            Ok(vectors) if vectors.len() == embed_texts.len() => {
                let mut cursor = 0usize;
                for file in pending.iter_mut() {
                    if file.embedded {
                        for slot in file.embeddings.iter_mut() {
                            if let Some(vector) = vectors.get(cursor) {
                                *slot = Some(vector_to_bytes(vector));
                            }
                            cursor += 1;
                        }
                    }
                }
            }
            Ok(_) => {
                embed_errors = pending.iter().filter(|file| file.embedded).count() as u64;
                progress.last_error = "Несовпадение числа векторов в батче".into();
            }
            Err(err) => {
                embed_errors = pending.iter().filter(|file| file.embedded).count() as u64;
                progress.last_error = err.to_string();
            }
        }
    }

    let files = pending.len() as u64;
    let chunks_total: u64 = pending.iter().map(|file| file.chunks.len() as u64).sum();
    let records: Vec<db::NewFile> = pending
        .drain(..)
        .map(|file| {
            let chunks: Vec<db::NewChunk> = file
                .chunks
                .into_iter()
                .zip(file.search_chunks)
                .zip(file.embeddings)
                .map(|((text, search_text), embedding)| db::NewChunk {
                    text,
                    search_text,
                    embedding,
                })
                .collect();
            db::NewFile {
                path: file.path,
                name: file.name,
                ext: file.ext,
                category: file.category,
                size: file.size,
                mtime: file.mtime,
                search_name: file.search_name,
                chunks,
            }
        })
        .collect();

    progress.message = "Записываю индекс…".into();
    *core.indexer.progress.lock().unwrap() = progress.clone();
    let result = {
        let guard = core.conn.lock().unwrap();
        core.rt
            .block_on(db::replace_files(&guard, records.as_slice()))
    };
    match result {
        Ok(()) => {
            progress.indexed += files;
            progress.chunks += chunks_total;
            progress.errors += embed_errors;
        }
        Err(err) => {
            progress.errors += files;
            progress.last_error = err.to_string();
        }
    }
    embed_texts.clear();
}

fn scan_roots(core: &std::sync::Arc<Core>, roots: &[String]) -> ScanResult {
    let mut result = ScanResult {
        files: Vec::new(),
        valid_roots: Vec::new(),
        errors: 0,
        cancelled: false,
        last_error: String::new(),
    };
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut last_emit = Instant::now();

    for root in roots {
        if core.indexer.cancel.load(Ordering::SeqCst) {
            result.cancelled = true;
            break;
        }
        let root_path = PathBuf::from(root);
        match std::fs::metadata(&root_path) {
            Ok(meta) if meta.is_dir() || meta.is_file() => {
                result.valid_roots.push(root_path.clone());
            }
            Ok(_) => {
                result.errors += 1;
                result.last_error = format!("{root}: это не файл и не папка");
                continue;
            }
            Err(err) => {
                result.errors += 1;
                result.last_error = format!("{root}: {err}");
                continue;
            }
        }

        let walker = WalkDir::new(&root_path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                if entry.file_type().is_dir() {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    !SKIP_DIRS.contains(&name.as_str())
                } else {
                    true
                }
            });

        for entry in walker {
            if core.indexer.cancel.load(Ordering::SeqCst) {
                result.cancelled = true;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    result.errors += 1;
                    if result.last_error.is_empty() {
                        result.last_error = err.to_string();
                    }
                    continue;
                }
            };
            if entry.file_type().is_symlink() || !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("~$") {
                continue;
            }
            let path = entry.path();
            if !seen.insert(normalize_key(&path.to_string_lossy())) {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(err) => {
                    result.errors += 1;
                    if result.last_error.is_empty() {
                        result.last_error = err.to_string();
                    }
                    continue;
                }
            };
            let ext = textproc::ext_for_path(path);
            let category = textproc::category_for_ext(&ext).to_string();
            if category == "other" {
                continue;
            }
            result.files.push(FileEntry {
                path: path.to_string_lossy().to_string(),
                name,
                ext,
                category,
                size: meta.len(),
                mtime: mtime_ms(&meta),
            });
            if result.files.len() >= MAX_FILES {
                result.last_error = format!("Достигнут лимит {MAX_FILES} файлов");
                break;
            }
            if last_emit.elapsed() > Duration::from_millis(150) {
                let progress = super::types::IndexProgress {
                    running: true,
                    phase: "scanning".into(),
                    message: "Поиск файлов…".into(),
                    found: result.files.len() as u64,
                    ..Default::default()
                };
                *core.indexer.progress.lock().unwrap() = progress;
                last_emit = Instant::now();
            }
        }
    }

    result.files.sort_by_key(|file| file.size);
    result
}

fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn normalize_key(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn vector_to_bytes(vector: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}
