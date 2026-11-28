use super::{db, extract, search, textproc, Core};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

pub fn run(out_path: &Path) -> i32 {
    let payload = run_checks();
    let _ = fs::write(out_path, serde_json::to_vec_pretty(&payload).unwrap_or_default());
    println!("{}", payload);
    if payload["ok"].as_bool().unwrap_or(false) {
        0
    } else {
        1
    }
}

pub fn run_checks() -> serde_json::Value {
    let tmp = std::env::temp_dir().join(format!("localsearchpc-selftest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let docs = tmp.join("docs");
    let _ = fs::create_dir_all(&docs);

    let pdf = make_pdf("Quarterly financial report with revenue tables and charts");
    let files: &[(&str, &[u8])] = &[
        (
            "animals.txt",
            "A golden retriever puppy playing fetch in the sunny park. Собака бежит по парку."
                .as_bytes(),
        ),
        (
            "invoice.md",
            "Invoice 2026-42. Payment for consulting services is due in 30 days.".as_bytes(),
        ),
        (
            "rust.md",
            "Rust ownership, borrowing and lifetimes. The borrow checker prevents data races."
                .as_bytes(),
        ),
        (
            "recipe.txt",
            "Sourdough bread recipe with flour, water, salt and starter.".as_bytes(),
        ),
        (
            "notes.txt",
            "Meeting notes about the Windows semantic search project release plan.".as_bytes(),
        ),
        ("report.pdf", pdf.as_slice()),
        ("image.jpg", &[0xff, 0xd8, 0xff, 0xe0, 0, 0, 0, 0]),
        ("video.mp4", &[]),
    ];
    for (name, bytes) in files {
        let _ = fs::write(docs.join(name), bytes);
    }

    let mut checks: Vec<serde_json::Value> = Vec::new();

    let core = match Core::open(tmp.join("index-data")) {
        Ok(core) => Arc::new(core),
        Err(err) => {
            checks.push(json!({ "name": "core", "ok": false, "detail": err.to_string() }));
            return finish_payload(&tmp, false, checks);
        }
    };

    if let Err(err) = core.model.start() {
        checks.push(json!({ "name": "model start", "ok": false, "detail": err.to_string() }));
        core.model.stop();
        return finish_payload(&tmp, false, checks);
    }
    checks.push(json!({ "name": "model start", "ok": true, "detail": core.model.status() }));

    for (name, _) in files {
        let path = docs.join(name);
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(err) => {
                checks.push(json!({ "name": format!("stat {name}"), "ok": false, "detail": err.to_string() }));
                continue;
            }
        };
        let ext = textproc::ext_for_path(&path);
        let category = textproc::category_for_ext(&ext).to_string();
        let text = extract::extract_file(&path, &ext, meta.len());
        let chunks = extract::chunk_text(&text);
        let vectors: Vec<Vec<f32>> = if chunks.is_empty() {
            Vec::new()
        } else {
            match core.model.embed(&chunks) {
                Ok(vectors) => vectors,
                Err(err) => {
                    checks.push(json!({ "name": format!("embed {name}"), "ok": false, "detail": err.to_string() }));
                    Vec::new()
                }
            }
        };
        let new_chunks: Vec<db::NewChunk> = chunks
            .iter()
            .enumerate()
            .map(|(index, chunk)| db::NewChunk {
                text: chunk.clone(),
                search_text: textproc::stem_text(chunk),
                embedding: vectors.get(index).map(|vector| vector_to_bytes(vector)),
            })
            .collect();
        let search_name = format!(
            "{} {}",
            textproc::stem_text(name),
            textproc::stem_text(&path.to_string_lossy())
        );
        if let Err(err) = core.rt.block_on(async {
            db::replace_file(
                &core.conn.lock().unwrap(),
                &path.to_string_lossy(),
                name,
                &ext,
                &category,
                meta.len(),
                mtime_ms(&meta),
                &search_name,
                &new_chunks,
            )
            .await
        }) {
            checks.push(json!({ "name": format!("index {name}"), "ok": false, "detail": err.to_string() }));
        }
    }

    let stats = {
        let guard = core.conn.lock().unwrap();
        core.rt.block_on(async { db::stats(&guard).await })
    };
    match stats {
        Ok(stats) => checks.push(json!({ "name": "index", "ok": stats.files >= 8, "detail": stats })),
        Err(err) => checks.push(json!({ "name": "index", "ok": false, "detail": err.to_string() })),
    }

    let cases = [
        ("собака", "animals.txt", "hybrid"),
        ("invoice payment", "invoice.md", "hybrid"),
        ("rust borrow checker", "rust.md", "hybrid"),
        ("financial revenue", "report.pdf", "hybrid"),
        ("bread recipe", "recipe.txt", "hybrid"),
        ("видео", "video.mp4", "filter"),
    ];
    for (query, expected, expected_mode) in cases {
        match search::run(&core, query) {
            Ok(response) => {
                let top = response
                    .results
                    .first()
                    .map(|result| result.name.clone())
                    .unwrap_or_default();
                checks.push(json!({
                    "name": format!("search: {query}"),
                    "ok": top == expected && response.mode == expected_mode,
                    "detail": { "top": top, "expected": expected, "mode": response.mode }
                }));
            }
            Err(err) => {
                checks.push(json!({ "name": format!("search: {query}"), "ok": false, "detail": err.to_string() }));
            }
        }
    }
    // The temp core's model is a separate instance; stop it before dropping.
    core.model.stop();
    let ok = checks.iter().all(|check| check["ok"].as_bool().unwrap_or(false));
    finish_payload(&tmp, ok, checks)
}

fn finish_payload(tmp: &Path, ok: bool, checks: Vec<serde_json::Value>) -> serde_json::Value {
    let _ = fs::remove_dir_all(tmp);
    json!({ "ok": ok, "checks": checks, "version": env!("CARGO_PKG_VERSION") })
}

fn make_pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 18 Tf 72 720 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content.len(),
            content
        ),
    ];
    let mut body = String::from("%PDF-1.4\n");
    let mut offsets = vec![0usize];
    for (index, object) in objects.iter().enumerate() {
        offsets.push(body.len());
        body.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, object));
    }
    let xref = body.len();
    body.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in offsets.iter().skip(1) {
        body.push_str(&format!("{offset:010} 00000 n \n"));
    }
    body.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1,
        xref
    ));
    body.into_bytes()
}

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn vector_to_bytes(vector: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}
