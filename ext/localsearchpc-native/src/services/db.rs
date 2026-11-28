use super::types::IndexStats;
use anyhow::{Context, Result};
use libsql::params;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    ext TEXT NOT NULL,
    category TEXT NOT NULL,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    indexed_at INTEGER NOT NULL,
    search_name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS chunks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    chunk_index INTEGER NOT NULL,
    text TEXT NOT NULL,
    search_text TEXT NOT NULL,
    embedding BLOB
);
CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts USING fts5(search_text);
CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(search_name);
CREATE INDEX IF NOT EXISTS idx_files_path ON files(path);
CREATE INDEX IF NOT EXISTS idx_files_category ON files(category);
CREATE INDEX IF NOT EXISTS idx_files_mtime ON files(mtime);
CREATE INDEX IF NOT EXISTS idx_chunks_file ON chunks(file_id);
"#;

pub async fn open(data_dir: &Path) -> Result<libsql::Database> {
    std::fs::create_dir_all(data_dir).context("Не удалось создать папку индекса")?;
    let db_path = data_dir.join("index.db");
    let db = libsql::Builder::new_local(db_path.to_string_lossy().to_string())
        .build()
        .await
        .context("Не удалось открыть базу индекса")?;
    let conn = db.connect().context("Не удалось подключиться к базе индекса")?;
    conn.execute_batch(SCHEMA)
        .await
        .context("Не удалось создать схему индекса")?;
    if let Ok(mut rows) = conn.query("PRAGMA journal_mode=WAL", ()).await {
        let _ = rows.next().await;
    }
    if let Ok(mut rows) = conn.query("PRAGMA synchronous=NORMAL", ()).await {
        let _ = rows.next().await;
    }
    if let Ok(mut rows) = conn.query("PRAGMA busy_timeout=10000", ()).await {
        let _ = rows.next().await;
    }
    Ok(db)
}

pub async fn connect(db: &libsql::Database) -> Result<libsql::Connection> {
    let conn = db.connect().context("Не удалось подключиться к базе индекса")?;
    let _ = conn.execute("PRAGMA foreign_keys=ON", ()).await;
    if let Ok(mut rows) = conn.query("PRAGMA synchronous=NORMAL", ()).await {
        let _ = rows.next().await;
    }
    if let Ok(mut rows) = conn.query("PRAGMA busy_timeout=10000", ()).await {
        let _ = rows.next().await;
    }
    Ok(conn)
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub async fn stats(conn: &libsql::Connection) -> Result<IndexStats> {
    let files = {
        let mut rows = conn.query("SELECT COUNT(*) FROM files", ()).await?;
        rows.next()
            .await?
            .map(|row| row.get::<i64>(0).unwrap_or(0))
            .unwrap_or(0)
    } as u64;
    let (chunks, vector_bytes) = {
        let mut rows = conn
            .query(
                "SELECT COUNT(*), COALESCE(SUM(LENGTH(embedding)), 0) FROM chunks WHERE embedding IS NOT NULL",
                (),
            )
            .await?;
        if let Some(row) = rows.next().await? {
            (
                row.get::<i64>(0).unwrap_or(0) as u64,
                row.get::<i64>(1).unwrap_or(0) as u64,
            )
        } else {
            (0, 0)
        }
    };
    let updated_at = {
        let mut rows = conn.query("SELECT MAX(indexed_at) FROM files", ()).await?;
        rows.next().await?.and_then(|row| row.get::<i64>(0).ok())
    };
    Ok(IndexStats {
        files,
        chunks,
        vector_bytes,
        updated_at,
    })
}

pub async fn get_file_id(conn: &libsql::Connection, path: &str) -> Result<Option<i64>> {
    let mut rows = conn
        .query("SELECT id FROM files WHERE path = ?1", params![path])
        .await?;
    Ok(rows.next().await?.and_then(|row| row.get::<i64>(0).ok()))
}

async fn delete_id(conn: &libsql::Connection, id: i64) -> Result<()> {
    let mut ids = Vec::new();
    {
        let mut rows = conn
            .query("SELECT id FROM chunks WHERE file_id = ?1", params![id])
            .await?;
        while let Some(row) = rows.next().await? {
            if let Ok(chunk_id) = row.get::<i64>(0) {
                ids.push(chunk_id);
            }
        }
    }
    for chunk_id in ids {
        let _ = conn
            .execute("DELETE FROM chunks_fts WHERE rowid = ?1", params![chunk_id])
            .await;
    }
    let _ = conn
        .execute("DELETE FROM files_fts WHERE rowid = ?1", params![id])
        .await;
    conn.execute("DELETE FROM chunks WHERE file_id = ?1", params![id])
        .await?;
    conn.execute("DELETE FROM files WHERE id = ?1", params![id])
        .await?;
    Ok(())
}

pub async fn delete_path(conn: &libsql::Connection, path: &str) -> Result<()> {
    if let Some(id) = get_file_id(conn, path).await? {
        delete_id(conn, id).await?;
    }
    Ok(())
}

fn normalize_key(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn is_under(path: &str, root: &str) -> bool {
    let p = normalize_key(path);
    let r = normalize_key(root);
    p == r || p.starts_with(&(r + "\\"))
}

pub async fn delete_under(conn: &libsql::Connection, folder: &str) -> Result<usize> {
    let mut files = Vec::new();
    {
        let mut rows = conn.query("SELECT id, path FROM files", ()).await?;
        while let Some(row) = rows.next().await? {
            let id = row.get::<i64>(0).unwrap_or(0);
            let path = row.get::<String>(1).unwrap_or_default();
            if is_under(&path, folder) {
                files.push(id);
            }
        }
    }
    let count = files.len();
    for id in files {
        delete_id(conn, id).await?;
    }
    Ok(count)
}

pub async fn clear(conn: &libsql::Connection) -> Result<()> {
    conn.execute_batch(
        "DELETE FROM chunks_fts; DELETE FROM files_fts; DELETE FROM chunks; DELETE FROM files;",
    )
    .await?;
    Ok(())
}

#[derive(Clone)]
pub struct NewChunk {
    pub text: String,
    pub search_text: String,
    pub embedding: Option<Vec<u8>>,
}

pub struct NewFile {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub category: String,
    pub size: u64,
    pub mtime: i64,
    pub search_name: String,
    pub chunks: Vec<NewChunk>,
}

pub async fn replace_files(conn: &libsql::Connection, files: &[NewFile]) -> Result<()> {
    let tx = conn.transaction().await?;
    for file in files {
        let mut rows = tx
            .query("SELECT id FROM files WHERE path = ?1", params![file.path.as_str()])
            .await?;
        let existing = rows.next().await?.and_then(|row| row.get::<i64>(0).ok());
        drop(rows);
        if let Some(id) = existing {
            delete_id(&tx, id).await?;
        }
        tx.execute(
            "INSERT INTO files (path, name, ext, category, size, mtime, indexed_at, search_name) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                file.path.as_str(),
                file.name.as_str(),
                file.ext.as_str(),
                file.category.as_str(),
                file.size as i64,
                file.mtime,
                now_ms(),
                file.search_name.as_str()
            ],
        )
        .await?;
        let file_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO files_fts (rowid, search_name) VALUES (?1, ?2)",
            params![file_id, file.search_name.as_str()],
        )
        .await?;
        for (index, chunk) in file.chunks.iter().enumerate() {
            tx.execute(
                "INSERT INTO chunks (file_id, chunk_index, text, search_text, embedding) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    file_id,
                    index as i64,
                    chunk.text.as_str(),
                    chunk.search_text.as_str(),
                    chunk.embedding.clone()
                ],
            )
            .await?;
            let chunk_id = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO chunks_fts (rowid, search_text) VALUES (?1, ?2)",
                params![chunk_id, chunk.search_text.as_str()],
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn replace_file(
    conn: &libsql::Connection,
    path: &str,
    name: &str,
    ext: &str,
    category: &str,
    size: u64,
    mtime: i64,
    search_name: &str,
    chunks: &[NewChunk],
) -> Result<()> {
    replace_files(
        conn,
        &[NewFile {
            path: path.to_string(),
            name: name.to_string(),
            ext: ext.to_string(),
            category: category.to_string(),
            size,
            mtime,
            search_name: search_name.to_string(),
            chunks: chunks.to_vec(),
        }],
    )
    .await
}

pub async fn chunks_without_embedding(
    conn: &libsql::Connection,
    limit: usize,
) -> Result<Vec<(i64, String)>> {
    let mut rows = conn
        .query(
            "SELECT id, text FROM chunks WHERE embedding IS NULL LIMIT ?1",
            params![limit as i64],
        )
        .await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let id = row.get::<i64>(0).unwrap_or(0);
        let text = row.get::<String>(1).unwrap_or_default();
        if id > 0 && !text.is_empty() {
            out.push((id, text));
        }
    }
    Ok(out)
}

pub async fn set_embedding(
    conn: &libsql::Connection,
    chunk_id: i64,
    embedding: &[u8],
) -> Result<()> {
    conn.execute(
        "UPDATE chunks SET embedding = ?1 WHERE id = ?2",
        params![embedding.to_vec(), chunk_id],
    )
    .await?;
    Ok(())
}
