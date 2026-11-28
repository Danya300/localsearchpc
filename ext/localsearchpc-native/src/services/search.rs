use super::textproc;
use super::types::{SearchResponse, SearchResult};
use crate::services::Core;
use anyhow::Result;
use libsql::params;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

struct Candidate {
    path: String,
    name: String,
    ext: String,
    category: String,
    semantic: f64,
    lexical: f64,
    text: String,
}

pub fn run(core: &Arc<Core>, query: &str) -> Result<SearchResponse> {
    let started = Instant::now();
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(SearchResponse {
            results: Vec::new(),
            mode: "empty".into(),
            took_ms: 0,
        });
    }
    let intent = textproc::detect_intent(&query);

    if intent.category_only {
        let guard = core.conn.lock().unwrap();
        let results = core.rt.block_on(async { category_results(&guard, &intent, &query).await })?;
        return Ok(SearchResponse {
            results,
            mode: "filter".into(),
            took_ms: started.elapsed().as_millis() as u64,
        });
    }

    let mut candidates: HashMap<String, Candidate> = HashMap::new();
    let mut used_lexical = false;
    let mut used_semantic = false;

    if let Some(match_query) = textproc::build_fts_match(&intent.semantic) {
        let guard = core.conn.lock().unwrap();
        let rows = core.rt.block_on(async {
            chunk_fts_rows(&guard, &match_query, &intent, 200).await
        })?;
        for row in rows {
            used_lexical = true;
            add_candidate(
                &mut candidates,
                &row.path,
                &row.name,
                &row.ext,
                &row.category,
                0.0,
                row.score,
                &row.text,
            );
        }
        let file_rows = core.rt.block_on(async {
            file_fts_rows(&guard, &match_query, &intent, 100).await
        })?;
        for row in file_rows {
            used_lexical = true;
            add_candidate(
                &mut candidates,
                &row.path,
                &row.name,
                &row.ext,
                &row.category,
                0.0,
                row.score,
                "",
            );
        }
    }

    let name_query = if intent.semantic.is_empty() {
        query.clone()
    } else {
        intent.semantic.clone()
    };
    {
        let guard = core.conn.lock().unwrap();
        let rows = core.rt.block_on(async {
            exact_name_rows(&guard, &name_query, &intent, 100).await
        })?;
        for row in rows {
            used_lexical = true;
            add_candidate(
                &mut candidates,
                &row.path,
                &row.name,
                &row.ext,
                &row.category,
                0.0,
                0.9,
                row.text.as_deref().unwrap_or(""),
            );
        }
    }

    if core.model.is_ready() && !intent.semantic.is_empty() {
        match core.model.embed(&[intent.semantic.clone()]) {
            Ok(mut vectors) => {
                if let Some(vector) = vectors.pop() {
                    if let Ok(query_json) = serde_json::to_string(&vector) {
                        let guard = core.conn.lock().unwrap();
                        let rows = core.rt.block_on(async {
                            vector_rows(&guard, &query_json, &intent, 300).await
                        })?;
                        for row in rows {
                            used_semantic = true;
                            add_candidate(
                                &mut candidates,
                                &row.path,
                                &row.name,
                                &row.ext,
                                &row.category,
                                row.semantic,
                                0.0,
                                &row.text,
                            );
                        }
                    }
                }
            }
            Err(err) => {
                let _ = err;
            }
        }
    } else if !core.model.is_ready() && core.model.status().state == "idle" {
        let model = core.model.clone();
        std::thread::spawn(move || {
            let _ = model.start();
        });
    }

    let terms = textproc::raw_terms(&intent.semantic);
    let query_lower = query.to_lowercase();
    let mut results: Vec<SearchResult> = candidates
        .into_values()
        .map(|candidate| {
            let name_lower = candidate.name.to_lowercase();
            let name_boost = if name_lower == query_lower {
                0.6
            } else if name_lower.contains(&query_lower) {
                0.3
            } else {
                let covered = terms
                    .iter()
                    .filter(|term| name_lower.contains(term.as_str()))
                    .count();
                (covered as f64 * 0.08).min(0.24)
            };
            let score = candidate.semantic * 0.72 + candidate.lexical * 0.22 + name_boost;
            let snippet = if candidate.text.is_empty() {
                format!("{}\n{}", candidate.name, candidate.path)
            } else {
                textproc::make_snippet(&candidate.text, &terms, 300)
            };
            SearchResult {
                dir: Path::new(&candidate.path)
                    .parent()
                    .map(|parent| parent.to_string_lossy().to_string())
                    .unwrap_or_default(),
                path: candidate.path.clone(),
                name: candidate.name,
                ext: candidate.ext,
                category: candidate.category,
                score,
                semantic: candidate.semantic,
                lexical: candidate.lexical,
                snippet,
            }
        })
        .collect();

    results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    results.truncate(40);
    let mode = if used_semantic && used_lexical {
        "hybrid"
    } else if used_semantic {
        "semantic"
    } else {
        "lexical"
    };
    Ok(SearchResponse {
        results,
        mode: mode.into(),
        took_ms: started.elapsed().as_millis() as u64,
    })
}

struct ChunkRow {
    path: String,
    name: String,
    ext: String,
    category: String,
    text: String,
    score: f64,
}

struct FileRow {
    path: String,
    name: String,
    ext: String,
    category: String,
    score: f64,
}

struct NameRow {
    path: String,
    name: String,
    ext: String,
    category: String,
    text: Option<String>,
}

struct VectorRow {
    path: String,
    name: String,
    ext: String,
    category: String,
    text: String,
    semantic: f64,
}

fn quote_list(values: &[String]) -> String {
    values
        .iter()
        .map(|value| format!("'{}'", value.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",")
}

fn filter_sql(intent: &textproc::QueryIntent) -> String {
    let mut parts = Vec::new();
    if !intent.categories.is_empty() {
        parts.push(format!("f.category IN ({})", quote_list(&intent.categories)));
    }
    if !intent.exts.is_empty() {
        parts.push(format!("f.ext IN ({})", quote_list(&intent.exts)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" AND {}", parts.join(" AND "))
    }
}

async fn chunk_fts_rows(
    conn: &libsql::Connection,
    match_query: &str,
    intent: &textproc::QueryIntent,
    limit: usize,
) -> Result<Vec<ChunkRow>> {
    let sql = format!(
        "SELECT f.path, f.name, f.ext, f.category, c.text, bm25(chunks_fts) AS score \
         FROM chunks_fts \
         JOIN chunks c ON c.id = chunks_fts.rowid \
         JOIN files f ON f.id = c.file_id \
         WHERE chunks_fts MATCH ?1{} \
         ORDER BY score ASC LIMIT ?2",
        filter_sql(intent)
    );
    let mut rows = conn.query(&sql, params![match_query, limit as i64]).await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let score = row.get::<f64>(5).unwrap_or(0.0);
        out.push(ChunkRow {
            path: row.get::<String>(0).unwrap_or_default(),
            name: row.get::<String>(1).unwrap_or_default(),
            ext: row.get::<String>(2).unwrap_or_default(),
            category: row.get::<String>(3).unwrap_or_default(),
            text: row.get::<String>(4).unwrap_or_default(),
            score: 1.0 / (1.0 + score.abs()),
        });
    }
    Ok(out)
}

async fn file_fts_rows(
    conn: &libsql::Connection,
    match_query: &str,
    intent: &textproc::QueryIntent,
    limit: usize,
) -> Result<Vec<FileRow>> {
    let sql = format!(
        "SELECT f.path, f.name, f.ext, f.category, bm25(files_fts) AS score \
         FROM files_fts \
         JOIN files f ON f.id = files_fts.rowid \
         WHERE files_fts MATCH ?1{} \
         ORDER BY score ASC LIMIT ?2",
        filter_sql(intent)
    );
    let mut rows = conn.query(&sql, params![match_query, limit as i64]).await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let score = row.get::<f64>(4).unwrap_or(0.0);
        out.push(FileRow {
            path: row.get::<String>(0).unwrap_or_default(),
            name: row.get::<String>(1).unwrap_or_default(),
            ext: row.get::<String>(2).unwrap_or_default(),
            category: row.get::<String>(3).unwrap_or_default(),
            score: 1.0 / (1.0 + score.abs()),
        });
    }
    Ok(out)
}

async fn exact_name_rows(
    conn: &libsql::Connection,
    query: &str,
    intent: &textproc::QueryIntent,
    limit: usize,
) -> Result<Vec<NameRow>> {
    let pattern = format!("%{}%", query.to_lowercase());
    let sql = format!(
        "SELECT f.path, f.name, f.ext, f.category, \
         (SELECT c.text FROM chunks c WHERE c.file_id = f.id LIMIT 1) AS snippet \
         FROM files f WHERE (LOWER(f.name) LIKE ?1 OR LOWER(f.path) LIKE ?1){} LIMIT ?2",
        filter_sql(intent)
    );
    let mut rows = conn.query(&sql, params![pattern, limit as i64]).await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        out.push(NameRow {
            path: row.get::<String>(0).unwrap_or_default(),
            name: row.get::<String>(1).unwrap_or_default(),
            ext: row.get::<String>(2).unwrap_or_default(),
            category: row.get::<String>(3).unwrap_or_default(),
            text: row.get::<String>(4).ok(),
        });
    }
    Ok(out)
}

async fn vector_rows(
    conn: &libsql::Connection,
    query_json: &str,
    intent: &textproc::QueryIntent,
    limit: usize,
) -> Result<Vec<VectorRow>> {
    let sql = format!(
        "SELECT f.path, f.name, f.ext, f.category, c.text, \
         vector_distance_cos(c.embedding, vector32(?1)) AS dist \
         FROM chunks c JOIN files f ON f.id = c.file_id \
         WHERE c.embedding IS NOT NULL{} \
         ORDER BY dist ASC LIMIT ?2",
        filter_sql(intent)
    );
    let mut rows = conn.query(&sql, params![query_json, limit as i64]).await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let dist = row.get::<f64>(5).unwrap_or(1.0);
        out.push(VectorRow {
            path: row.get::<String>(0).unwrap_or_default(),
            name: row.get::<String>(1).unwrap_or_default(),
            ext: row.get::<String>(2).unwrap_or_default(),
            category: row.get::<String>(3).unwrap_or_default(),
            text: row.get::<String>(4).unwrap_or_default(),
            semantic: (1.0 - dist).clamp(0.0, 1.0),
        });
    }
    Ok(out)
}

async fn category_results(
    conn: &libsql::Connection,
    intent: &textproc::QueryIntent,
    query: &str,
) -> Result<Vec<SearchResult>> {
    let sql = format!(
        "SELECT f.path, f.name, f.ext, f.category, f.mtime, \
         (SELECT c.text FROM chunks c WHERE c.file_id = f.id LIMIT 1) AS snippet \
         FROM files f WHERE 1=1{} ORDER BY f.mtime DESC LIMIT 160",
        filter_sql(intent)
    );
    let mut rows = conn.query(&sql, ()).await?;
    let terms = textproc::raw_terms(query);
    let mut results = Vec::new();
    while let Some(row) = rows.next().await? {
        let path = row.get::<String>(0).unwrap_or_default();
        let name = row.get::<String>(1).unwrap_or_default();
        let ext = row.get::<String>(2).unwrap_or_default();
        let category = row.get::<String>(3).unwrap_or_default();
        let snippet_text = row.get::<String>(5).unwrap_or_default();
        let snippet = if snippet_text.is_empty() {
            format!("{name}\n{path}")
        } else {
            textproc::make_snippet(&snippet_text, &terms, 300)
        };
        results.push(SearchResult {
            dir: Path::new(&path)
                .parent()
                .map(|parent| parent.to_string_lossy().to_string())
                .unwrap_or_default(),
            path,
            name,
            ext,
            category,
            score: 1.0,
            semantic: 0.0,
            lexical: 1.0,
            snippet,
        });
    }
    Ok(results)
}

#[allow(clippy::too_many_arguments)]
fn add_candidate(
    map: &mut HashMap<String, Candidate>,
    path: &str,
    name: &str,
    ext: &str,
    category: &str,
    semantic: f64,
    lexical: f64,
    text: &str,
) {
    if path.is_empty() {
        return;
    }
    let entry = map.entry(path.to_string()).or_insert_with(|| Candidate {
        path: path.to_string(),
        name: name.to_string(),
        ext: ext.to_string(),
        category: category.to_string(),
        semantic: 0.0,
        lexical: 0.0,
        text: String::new(),
    });
    if semantic > entry.semantic {
        entry.semantic = semantic;
        if !text.is_empty() {
            entry.text = text.to_string();
        }
    }
    if lexical > entry.lexical {
        entry.lexical = lexical;
        if entry.text.is_empty() && !text.is_empty() {
            entry.text = text.to_string();
        }
    }
    if entry.text.is_empty() && !text.is_empty() {
        entry.text = text.to_string();
    }
    if entry.name.is_empty() && !name.is_empty() {
        entry.name = name.to_string();
    }
    if entry.ext.is_empty() && !ext.is_empty() {
        entry.ext = ext.to_string();
    }
    if entry.category.is_empty() && !category.is_empty() {
        entry.category = category.to_string();
    }
}
