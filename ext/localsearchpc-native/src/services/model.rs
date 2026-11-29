use super::types::ModelStatus;
use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug)]
enum EmbedError {
    Http(ureq::Error),
    Bad(String),
}

impl From<ureq::Error> for EmbedError {
    fn from(value: ureq::Error) -> Self {
        EmbedError::Http(value)
    }
}

impl std::fmt::Display for EmbedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EmbedError::Http(err) => write!(f, "{err}"),
            EmbedError::Bad(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for EmbedError {}

struct Inner {
    child: Option<Child>,
    port: Option<u16>,
    ready: bool,
}

pub struct ModelService {
    server_path: PathBuf,
    model_path: PathBuf,
    log_path: PathBuf,
    gpu_layers: i32,
    inner: Mutex<Inner>,
    start_lock: Mutex<()>,
    status: Mutex<ModelStatus>,
}

impl ModelService {
    pub fn new(server_path: PathBuf, model_path: PathBuf, log_path: PathBuf) -> Self {
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let gpu_layers = std::env::var("LOCALSEARCHPC_GPU_LAYERS")
            .ok()
            .and_then(|value| value.parse::<i32>().ok())
            .map(|value| value.max(0))
            .unwrap_or_else(|| {
                let has_vulkan = server_path
                    .parent()
                    .map(|dir| dir.join("ggml-vulkan.dll").exists())
                    .unwrap_or(false);
                if has_vulkan { 99 } else { 0 }
            });
        Self {
            server_path,
            model_path,
            log_path,
            gpu_layers,
            inner: Mutex::new(Inner {
                child: None,
                port: None,
                ready: false,
            }),
            start_lock: Mutex::new(()),
            status: Mutex::new(ModelStatus::default()),
        }
    }

    pub fn status(&self) -> ModelStatus {
        self.status.lock().map(|status| status.clone()).unwrap_or_default()
    }

    pub fn is_ready(&self) -> bool {
        self.inner.lock().map(|inner| inner.ready).unwrap_or(false)
    }

    fn set_status(&self, state: &str, message: &str, detail: Option<String>) {
        if let Ok(mut status) = self.status.lock() {
            *status = ModelStatus {
                state: state.to_string(),
                message: message.to_string(),
                detail,
            };
        }
    }

    pub fn stop(&self) {
        let mut inner = match self.inner.lock() {
            Ok(inner) => inner,
            Err(_) => return,
        };
        inner.ready = false;
        if let Some(mut child) = inner.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        inner.port = None;
        drop(inner);
        self.set_status("idle", "Модель остановлена", None);
    }

    pub fn start(&self) -> Result<()> {
        let _guard = self
            .start_lock
            .lock()
            .map_err(|_| anyhow!("Не удалось заблокировать запуск модели"))?;
        if self.is_ready() {
            return Ok(());
        }
        if !self.server_path.exists() {
            let message = format!("Не найден llama-server: {}", self.server_path.display());
            self.set_status("error", "Не найден движок модели", Some(message.clone()));
            return Err(anyhow!(message));
        }
        if !self.model_path.exists() {
            let message = format!("Не найдена модель: {}", self.model_path.display());
            self.set_status("error", "Не найдена модель", Some(message.clone()));
            return Err(anyhow!(message));
        }

        if self.gpu_layers > 0 {
            match self.start_with_layers(self.gpu_layers) {
                Ok(()) => return Ok(()),
                Err(gpu_err) => {
                    self.stop();
                    self.set_status(
                        "starting",
                        "GPU недоступен, запускаю на CPU…",
                        Some(gpu_err.to_string()),
                    );
                    return self.start_with_layers(0).map_err(|cpu_err| {
                        anyhow!("GPU: {gpu_err}; CPU: {cpu_err}")
                    });
                }
            }
        }
        self.start_with_layers(0)
    }

    fn start_with_layers(&self, gpu_layers: i32) -> Result<()> {
        self.set_status(
            "starting",
            if gpu_layers > 0 {
                "Запуск локальной модели на GPU…"
            } else {
                "Запуск локальной модели на CPU…"
            },
            None,
        );
        let port = free_port().context("Не удалось найти свободный порт")?;
        let log = File::create(&self.log_path).context("Не удалось создать лог модели")?;
        let stdout = log.try_clone().context("Не удалось открыть лог модели")?;
        let port_string = port.to_string();
        let gpu_layers_string = gpu_layers.to_string();
        let mut command = Command::new(&self.server_path);
        command
            .current_dir(
                self.server_path
                    .parent()
                    .map(|path| path.to_path_buf())
                    .unwrap_or_default(),
            )
            .arg("-m")
            .arg(&self.model_path)
            .args([
                "--embeddings",
                "--pooling",
                "mean",
                "-c",
                "2048",
                "-b",
                "2048",
                "-ub",
                "512",
                "-np",
                "1",
                "--host",
                "127.0.0.1",
                "--port",
                &port_string,
                "--no-webui",
                "--no-mmproj",
                "-ngl",
                &gpu_layers_string,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(log));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }

        let child = command.spawn().context("Не удалось запустить llama-server")?;
        {
            let mut inner = self.inner.lock().map_err(|_| anyhow!("Модель заблокирована"))?;
            inner.child = Some(child);
            inner.port = Some(port);
            inner.ready = false;
        }

        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(3))
            .build();
        let health_url = format!("http://127.0.0.1:{port}/health");
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline {
            if let Ok(response) = agent.get(&health_url).call() {
                if response.status() == 200 {
                    if let Ok(mut inner) = self.inner.lock() {
                        inner.ready = true;
                    }
                    self.set_status(
                        "ready",
                        if gpu_layers > 0 {
                            "Локальная модель готова (GPU)"
                        } else {
                            "Локальная модель готова (CPU)"
                        },
                        None,
                    );
                    return Ok(());
                }
            }

            let exited = {
                let mut inner = match self.inner.lock() {
                    Ok(inner) => inner,
                    Err(_) => return Err(anyhow!("Модель заблокирована")),
                };
                if let Some(child) = inner.child.as_mut() {
                    match child.try_wait() {
                        Ok(Some(status)) => Some(status.to_string()),
                        _ => None,
                    }
                } else {
                    Some("процесс завершился".to_string())
                }
            };
            if let Some(status) = exited {
                let message = format!("llama-server завершился: {status}");
                self.set_status("error", "Модель остановилась", Some(message.clone()));
                return Err(anyhow!(message));
            }
            std::thread::sleep(Duration::from_millis(500));
        }

        self.stop();
        self.set_status(
            "error",
            "Модель не загрузилась",
            Some("Превышено время ожидания".into()),
        );
        Err(anyhow!("Модель не загрузилась за 180 секунд"))
    }

    fn mark_dead(&self, detail: String) {
        let mut inner = match self.inner.lock() {
            Ok(inner) => inner,
            Err(_) => return,
        };
        inner.ready = false;
        if let Some(mut child) = inner.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        inner.port = None;
        drop(inner);
        self.set_status("error", "Модель недоступна", Some(detail));
    }

    pub fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let inputs: Vec<String> = texts
            .iter()
            .map(|text| text.trim().chars().take(1500).collect::<String>())
            .filter(|text| !text.is_empty())
            .collect();
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        if !self.is_ready() {
            self.start()?;
        }
        let port = self
            .inner
            .lock()
            .ok()
            .and_then(|inner| inner.port)
            .ok_or_else(|| anyhow!("Модель не запущена"))?;
        let url = format!("http://127.0.0.1:{port}/v1/embeddings");
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(180))
            .build();

        let mut result = Vec::with_capacity(inputs.len());
        for batch in inputs.chunks(32) {
            match self.embed_batch(&agent, &url, batch) {
                Ok(mut vectors) => result.append(&mut vectors),
                Err(_) if batch.len() > 1 => {
                    for text in batch {
                        let mut vectors =
                            self.embed_batch(&agent, &url, std::slice::from_ref(text))?;
                        result.append(&mut vectors);
                    }
                }
                Err(err) => {
                    if matches!(err, EmbedError::Http(ureq::Error::Transport(_))) {
                        self.mark_dead(format!("Ошибка соединения с моделью: {err}"));
                    }
                    return Err(anyhow!(err));
                }
            }
        }
        Ok(result)
    }

    fn embed_batch(
        &self,
        agent: &ureq::Agent,
        url: &str,
        batch: &[String],
    ) -> std::result::Result<Vec<Vec<f32>>, EmbedError> {
        let response = agent
            .post(url)
            .send_json(json!({ "input": batch, "model": "embedding" }))?;
        let value: Value = response
            .into_json()
            .map_err(|err| EmbedError::Bad(format!("Некорректный ответ модели: {err}")))?;
        let data = value
            .get("data")
            .and_then(|data| data.as_array())
            .ok_or_else(|| EmbedError::Bad("В ответе модели нет data".into()))?;
        let mut ordered: Vec<&Value> = data.iter().collect();
        ordered.sort_by_key(|item| item.get("index").and_then(|v| v.as_i64()).unwrap_or(0));
        let mut vectors = Vec::with_capacity(ordered.len());
        for item in ordered {
            let embedding = item
                .get("embedding")
                .and_then(|value| value.as_array())
                .ok_or_else(|| EmbedError::Bad("В ответе модели нет embedding".into()))?;
            let mut vector: Vec<f32> = embedding
                .iter()
                .filter_map(|value| value.as_f64().map(|number| number as f32))
                .collect();
            let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
            if norm > 0.0 {
                for value in &mut vector {
                    *value /= norm;
                }
            }
            vectors.push(vector);
        }
        if vectors.len() != batch.len() {
            return Err(EmbedError::Bad("Несовпадение числа векторов".into()));
        }
        Ok(vectors)
    }
}

impl Drop for ModelService {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            if let Some(mut child) = inner.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

fn free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}
