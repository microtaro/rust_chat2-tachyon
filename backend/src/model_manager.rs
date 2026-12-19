use std::{
    collections::HashSet,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use reqwest::Client;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    process::{Child, Command},
    sync::Mutex,
    time::{Instant, sleep},
};

const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:18100";
const MODEL_STARTUP_TIMEOUT: Duration = Duration::from_secs(300);
pub const RECOMMENDED_CONTEXT_SIZE: u32 = 8192;
const MIN_CONTEXT_SIZE: u32 = 512;
const MAX_CONTEXT_SIZE: u32 = 1_048_576;
const MAX_THREADS: u16 = 512;
const MAX_REASONING_BUDGET: i32 = 1_048_576;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct SystemInfo {
    pub logical_threads: usize,
    pub physical_cores: Option<usize>,
    pub recommended_threads: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelRuntimeSettings {
    pub threads: u16,
    pub reasoning_budget: i32,
    pub spec_draft_n_max: u16,
    pub spec_draft_n_min: u16,
    pub spec_draft_p_split: f64,
    pub spec_draft_p_min: f64,
}

impl Default for ModelRuntimeSettings {
    fn default() -> Self {
        Self {
            threads: 1,
            reasoning_budget: -1,
            spec_draft_n_max: 3,
            spec_draft_n_min: 0,
            spec_draft_p_split: 0.1,
            spec_draft_p_min: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub size_bytes: u64,
    pub mtp_mode: Option<MtpMode>,
    pub supports_vision: bool,
    pub context_length: Option<u64>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MtpMode {
    Companion,
    Embedded,
}

enum MtpConfig {
    Companion(PathBuf),
    Embedded,
    None,
}

struct LoadedModel {
    id: String,
    context_size: Option<u64>,
    settings: ModelRuntimeSettings,
    child: Child,
    preset_path: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ModelLoadProgress {
    pub loading: bool,
    pub stages: Vec<String>,
    pub current: Option<String>,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InferenceEngine {
    LlamaCpp,
    IkLlamaCpp,
    Tachyon,
}

impl InferenceEngine {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "llama.cpp" => Ok(Self::LlamaCpp),
            "ik_llama.cpp" => Ok(Self::IkLlamaCpp),
            _ => Err("RUST_CHAT_INFERENCE_ENGINE must be llama.cpp or ik_llama.cpp".to_owned()),
        }
    }
}

struct Inner {
    engine: InferenceEngine,
    server: PathBuf,
    cache_root: PathBuf,
    endpoint: String,
    loaded: Mutex<Option<LoadedModel>>,
    progress: Mutex<ModelLoadProgress>,
}

#[derive(Clone)]
pub struct ModelManager(Arc<Inner>);

impl ModelManager {
    pub fn from_env() -> Result<Self, String> {
        let home = std::env::var("HOME").map_err(|_| "HOME is not set")?;
        let engine = InferenceEngine::parse(
            &std::env::var("RUST_CHAT_INFERENCE_ENGINE").unwrap_or_else(|_| "llama.cpp".to_owned()),
        )?;
        // Only the development backend uses this path. Avoid embedding the build host's path.
        let repo = std::env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .or_else(|| {
                let exe = std::env::current_exe().ok()?;
                exe.ancestors()
                    .find(|p| p.ends_with("target"))?
                    .parent()
                    .map(Path::to_path_buf)
            })
            .unwrap_or_default();
        let local_server = repo
            .join(match engine {
                InferenceEngine::LlamaCpp => ".runtime/llama.cpp-current/build/bin",
                InferenceEngine::IkLlamaCpp => ".runtime/ik_llama.cpp/build/bin",
                InferenceEngine::Tachyon => {
                    return Err("Use the portable launcher for Tachyon".into());
                }
            })
            .join(if cfg!(windows) {
                "llama-server.exe"
            } else {
                "llama-server"
            });
        Ok(Self::with_engine(
            std::env::var("RUST_CHAT_LLAMA_SERVER")
                .map(PathBuf::from)
                .unwrap_or(local_server),
            std::env::var("RUST_CHAT_MODEL_CACHE")
                .unwrap_or_else(|_| format!("{home}/.cache/huggingface/hub")),
            std::env::var("RUST_CHAT_OPENAI_ENDPOINT")
                .unwrap_or_else(|_| DEFAULT_ENDPOINT.to_owned()),
            engine,
        ))
    }

    pub fn new(
        server: impl Into<PathBuf>,
        cache_root: impl Into<PathBuf>,
        endpoint: impl Into<String>,
    ) -> Self {
        Self::with_engine(server, cache_root, endpoint, InferenceEngine::LlamaCpp)
    }

    pub fn with_engine(
        server: impl Into<PathBuf>,
        cache_root: impl Into<PathBuf>,
        endpoint: impl Into<String>,
        engine: InferenceEngine,
    ) -> Self {
        Self(Arc::new(Inner {
            engine,
            server: server.into(),
            cache_root: cache_root.into(),
            endpoint: endpoint.into(),
            loaded: Mutex::new(None),
            progress: Mutex::new(ModelLoadProgress::default()),
        }))
    }

    pub fn models(&self) -> Result<Vec<ModelInfo>, String> {
        if self.0.engine == InferenceEngine::Tachyon {
            return tachyon_models(&self.0.cache_root);
        }
        let mut models = discover_models(&self.0.cache_root)?;
        if self.0.engine == InferenceEngine::IkLlamaCpp {
            // ik rejects multimodal + speculative decoding in the same process.
            // This opt-in engine currently exposes text chat only.
            for model in &mut models {
                model.supports_vision = false;
            }
        }
        Ok(models)
    }

    pub fn system_info(&self) -> SystemInfo {
        system_info()
    }

    pub async fn loaded_model_id(&self) -> Option<String> {
        self.0
            .loaded
            .lock()
            .await
            .as_ref()
            .map(|model| model.id.clone())
    }

    pub async fn loaded_context_size(&self) -> Option<u64> {
        self.0
            .loaded
            .lock()
            .await
            .as_ref()
            .and_then(|model| model.context_size)
    }

    pub async fn loaded_settings(&self) -> Option<ModelRuntimeSettings> {
        self.0
            .loaded
            .lock()
            .await
            .as_ref()
            .map(|model| model.settings)
    }

    pub async fn load_progress(&self) -> ModelLoadProgress {
        self.0.progress.lock().await.clone()
    }

    pub async fn unload(&self) -> Result<(), String> {
        if let Some(mut loaded) = self.0.loaded.lock().await.take() {
            loaded
                .child
                .kill()
                .await
                .map_err(|error| format!("failed to stop llama-server: {error}"))?;
            if let Some(path) = loaded.preset_path {
                let _ = std::fs::remove_file(path);
            }
        }
        *self.0.progress.lock().await = ModelLoadProgress::default();
        Ok(())
    }

    pub async fn load(
        &self,
        id: &str,
        context_size: Option<u32>,
        settings: ModelRuntimeSettings,
    ) -> Result<(), String> {
        let models = self.models()?;
        let model = models
            .iter()
            .find(|model| model.id == id)
            .ok_or("model not found")?;
        let path = self.0.cache_root.join(&model.id);
        let context_size = context_size.unwrap_or(RECOMMENDED_CONTEXT_SIZE);
        validate_context_size(context_size, model.context_length)?;
        validate_runtime_settings(settings)?;
        if self.0.engine == InferenceEngine::Tachyon {
            let (args, effective) = tachyon_args(&self.0.endpoint, id, context_size, settings)?;
            return self.load_direct(model, args, context_size, effective).await;
        }
        let mtp = detect_mtp(&path)?;
        let mmproj = find_companion(&path, "mmproj-")?;
        if self.0.engine == InferenceEngine::IkLlamaCpp {
            let args = ik_server_args(
                &self.0.endpoint,
                &model.id,
                &path,
                context_size,
                &mtp,
                settings,
            )?;
            return self.load_direct(model, args, context_size, settings).await;
        }
        let mtp_supported = self.server_supports_draft_mtp().await;
        let load_stages = expected_load_stages(&mtp, mtp_supported, mmproj.is_some());
        self.unload().await?;

        let url = reqwest::Url::parse(&self.0.endpoint)
            .map_err(|error| format!("invalid endpoint: {error}"))?;
        let host = url.host_str().ok_or("endpoint host is missing")?;
        if !matches!(host, "127.0.0.1" | "localhost" | "::1") {
            return Err("managed llama-server endpoint must be loopback".to_owned());
        }
        let port = url
            .port_or_known_default()
            .ok_or("endpoint port is missing")?;
        let preset_path = router_preset_path(port);
        let preset = router_preset(
            id,
            &path,
            context_size,
            &mtp,
            mtp_supported,
            mmproj.as_deref(),
            settings,
        )?;
        std::fs::write(&preset_path, preset)
            .map_err(|error| format!("failed to write llama-server preset: {error}"))?;

        let mut command = Command::new(&self.0.server);
        command.args([
            "--models-preset",
            preset_path.to_str().ok_or("preset path is not UTF-8")?,
            "--no-models-autoload",
            "--models-max",
            "1",
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
        ]);
        let mut child = match command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = std::fs::remove_file(&preset_path);
                return Err(format!("failed to start llama-server: {error}"));
            }
        };

        let health = format!("{}/health", self.0.endpoint.trim_end_matches('/'));
        let models_endpoint = format!("{}/models", self.0.endpoint.trim_end_matches('/'));
        let load_endpoint = format!("{}/models/load", self.0.endpoint.trim_end_matches('/'));
        let events_endpoint = format!("{}/models/sse", self.0.endpoint.trim_end_matches('/'));
        let client = Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|error| error.to_string())?;
        let router_deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < router_deadline {
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                let _ = std::fs::remove_file(&preset_path);
                return Err(format!("llama-server exited during startup: {status}"));
            }
            if client
                .get(&health)
                .send()
                .await
                .is_ok_and(|response| response.status().is_success())
            {
                break;
            }
            sleep(Duration::from_millis(500)).await;
        }

        let router_ready = client
            .get(&health)
            .send()
            .await
            .is_ok_and(|response| response.status().is_success());
        if !router_ready {
            child.kill().await.map_err(|error| error.to_string())?;
            let _ = std::fs::remove_file(&preset_path);
            return Err("llama-server router startup timed out".to_owned());
        }

        *self.0.progress.lock().await = ModelLoadProgress {
            loading: true,
            stages: load_stages.clone(),
            ..ModelLoadProgress::default()
        };
        let progress_client = Client::new();
        let events = match progress_client.get(&events_endpoint).send().await {
            Ok(events) => events,
            Err(error) => {
                child.kill().await.map_err(|error| error.to_string())?;
                let _ = std::fs::remove_file(&preset_path);
                *self.0.progress.lock().await = ModelLoadProgress::default();
                return Err(format!(
                    "failed to subscribe to model load progress: {error}"
                ));
            }
        };
        if !events.status().is_success() {
            child.kill().await.map_err(|error| error.to_string())?;
            let _ = std::fs::remove_file(&preset_path);
            *self.0.progress.lock().await = ModelLoadProgress::default();
            return Err(format!(
                "llama-server rejected progress subscription: {}",
                events.status()
            ));
        }
        let progress_manager = self.clone();
        let progress_model_id = id.to_owned();
        let event_load_stages = load_stages.clone();
        let progress_task = tokio::spawn(async move {
            track_router_progress(
                events,
                &progress_model_id,
                &event_load_stages,
                &progress_manager,
            )
            .await;
        });
        let response = match client
            .post(&load_endpoint)
            .json(&json!({ "model": id }))
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                child.kill().await.map_err(|error| error.to_string())?;
                let _ = std::fs::remove_file(&preset_path);
                *self.0.progress.lock().await = ModelLoadProgress::default();
                return Err(format!("failed to request model load: {error}"));
            }
        };
        if !response.status().is_success() {
            child.kill().await.map_err(|error| error.to_string())?;
            let _ = std::fs::remove_file(&preset_path);
            *self.0.progress.lock().await = ModelLoadProgress::default();
            return Err(format!(
                "llama-server rejected model load: {}",
                response.status()
            ));
        }

        let startup_deadline = Instant::now() + MODEL_STARTUP_TIMEOUT;
        while Instant::now() < startup_deadline {
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                let _ = std::fs::remove_file(&preset_path);
                *self.0.progress.lock().await = ModelLoadProgress::default();
                return Err(format!("llama-server exited during model load: {status}"));
            }
            if let Ok(response) = client.get(&models_endpoint).send().await
                && let Ok(body) = response.json::<Value>().await
                && let Some(status) = router_model_status(&body, id)
            {
                if status.failed {
                    child.kill().await.map_err(|error| error.to_string())?;
                    let _ = std::fs::remove_file(&preset_path);
                    *self.0.progress.lock().await = ModelLoadProgress::default();
                    return Err("llama-server failed to load the model".to_owned());
                }
                if let Some(progress) = status.progress {
                    update_load_progress(&self.0.progress, progress, &load_stages).await;
                }
                if status.loaded {
                    progress_task.abort();
                    *self.0.progress.lock().await = ModelLoadProgress {
                        loading: false,
                        stages: vec!["ready".to_owned()],
                        current: Some("ready".to_owned()),
                        value: 1.0,
                    };
                    *self.0.loaded.lock().await = Some(LoadedModel {
                        id: id.to_owned(),
                        context_size: if context_size == 0 {
                            model.context_length
                        } else {
                            Some(context_size.into())
                        },
                        settings,
                        child,
                        preset_path: Some(preset_path),
                    });
                    return Ok(());
                }
            }
            sleep(Duration::from_millis(200)).await;
        }
        child.kill().await.map_err(|error| error.to_string())?;
        progress_task.abort();
        let _ = std::fs::remove_file(&preset_path);
        *self.0.progress.lock().await = ModelLoadProgress::default();
        Err(format!(
            "llama-server startup timed out after {} seconds",
            MODEL_STARTUP_TIMEOUT.as_secs()
        ))
    }

    async fn load_direct(
        &self,
        model: &ModelInfo,
        args: Vec<String>,
        context_size: u32,
        settings: ModelRuntimeSettings,
    ) -> Result<(), String> {
        let tachyon = self.0.engine == InferenceEngine::Tachyon;
        let label = if tachyon { "Tachyon" } else { "ik_llama.cpp" };
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|error| error.to_string())?;
        self.unload().await?;
        let health = format!("{}/health", self.0.endpoint.trim_end_matches('/'));
        // Do not mistake an unrelated process on the requested port for our child.
        if client.get(&health).send().await.is_ok() {
            return Err(format!("{label} endpoint is already in use"));
        }
        let mut command = Command::new(&self.0.server);
        if tachyon {
            // Give the native loader a fixed ASCII filename even in a Unicode install directory.
            command.current_dir(&self.0.cache_root);
            for (key, _) in std::env::vars_os() {
                if key
                    .to_string_lossy()
                    .to_ascii_uppercase()
                    .starts_with("LLAMA_ARG_")
                {
                    command.env_remove(key);
                }
            }
        }
        let mut child = command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("failed to start {label}: {error}"))?;
        *self.0.progress.lock().await = ModelLoadProgress {
            loading: true,
            stages: vec!["model".to_owned()],
            current: Some("model".to_owned()),
            value: 0.0,
        };
        let deadline = Instant::now() + MODEL_STARTUP_TIMEOUT;
        let result = loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    break Err(format!(
                        "{label} exited during model load: {status}; see backend log"
                    ));
                }
                Err(error) => break Err(error.to_string()),
                Ok(None) => {}
            }
            if client
                .get(&health)
                .send()
                .await
                .is_ok_and(|response| response.status().is_success())
            {
                break Ok(());
            }
            if Instant::now() >= deadline {
                break Err(format!("{label} model load timed out after 300 seconds"));
            }
            sleep(Duration::from_millis(200)).await;
        };
        if let Err(error) = result {
            let _ = child.kill().await;
            *self.0.progress.lock().await = ModelLoadProgress::default();
            return Err(error);
        }
        *self.0.loaded.lock().await = Some(LoadedModel {
            id: model.id.clone(),
            context_size: if context_size == 0 {
                model.context_length
            } else {
                Some(context_size.into())
            },
            settings,
            child,
            preset_path: None,
        });
        *self.0.progress.lock().await = ModelLoadProgress {
            loading: false,
            stages: vec!["ready".to_owned()],
            current: Some("ready".to_owned()),
            value: 1.0,
        };
        Ok(())
    }

    async fn server_supports_draft_mtp(&self) -> bool {
        Command::new(&self.0.server)
            .arg("--help")
            .output()
            .await
            .is_ok_and(|output| {
                output
                    .stdout
                    .windows(b"draft-mtp".len())
                    .any(|value| value == b"draft-mtp")
                    || output
                        .stderr
                        .windows(b"draft-mtp".len())
                        .any(|value| value == b"draft-mtp")
            })
    }
}

pub const TACHYON_FILE: &str = "mobile.tmg";
const TACHYON_SIZE: u64 = 19_857_521_024;

// The portable launcher uses relative ASCII filenames even when the install
// path is non-ASCII. Only these tested external Qwen4 NextN heads are eligible.
struct TachyonHead {
    id: &'static str,
    name: &'static str,
    filename: &'static str,
    size: u64,
}

const TACHYON_HEADS: [TachyonHead; 2] = [
    TachyonHead {
        id: "mobile.tmg+mixed",
        name: "Tachyon / 混合MTP",
        filename: "mtp-mixed.gguf",
        size: 1_498_246_592,
    },
    TachyonHead {
        id: "mobile.tmg+q4k",
        name: "Tachyon / Q4_K MTP",
        filename: "mtp-Qwen4-35B-A3B-Q4_K.gguf",
        size: 1_578_429_920,
    },
];

fn check_tachyon_head(root: &Path, head: &TachyonHead) -> Result<bool, String> {
    let path = root.join(head.filename);
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(false);
    }
    let meta = path.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() != head.size {
        return Err(format!(
            "expected {} bytes, found {}",
            head.size,
            meta.len()
        ));
    }
    let mut header = [0_u8; 4096];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|e| e.to_string())?;
    // Both supported files have 32 tensors and one NextN prediction layer.
    let key = b"qwen4exp.nextn_predict_layers\x04\0\0\0\x01\0\0\0";
    if &header[..4] != b"GGUF"
        || header[4..8] != 3_u32.to_le_bytes()
        || header[8..16] != 32_u64.to_le_bytes()
        || !header.windows(key.len()).any(|x| x == key)
    {
        return Err("expected a Qwen4 NextN GGUF header".into());
    }
    Ok(true)
}

fn tachyon_profiles(
    root: &Path,
    context_length: Option<u64>,
    heads: &[TachyonHead],
) -> Vec<ModelInfo> {
    let mut models = Vec::new();
    for head in heads {
        match check_tachyon_head(root, head) {
            Ok(true) => models.push(ModelInfo {
                id: head.id.into(),
                name: head.name.into(),
                size_bytes: TACHYON_SIZE + head.size,
                mtp_mode: Some(MtpMode::Companion),
                supports_vision: false,
                context_length,
            }),
            Ok(false) => (),
            Err(e) => eprintln!(
                "Ignoring optional models/{} ({e}). Check the download.",
                head.filename
            ),
        }
    }
    models.push(ModelInfo {
        id: TACHYON_FILE.into(),
        name: "Tachyon / MTPなし".into(),
        size_bytes: TACHYON_SIZE,
        mtp_mode: None,
        supports_vision: false,
        context_length,
    });
    models
}

fn tachyon_models(root: &Path) -> Result<Vec<ModelInfo>, String> {
    let path = root.join(TACHYON_FILE);
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(vec![]);
    }
    let meta = path.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() != TACHYON_SIZE {
        return Err(format!(
            "models/mobile.tmg: expected {TACHYON_SIZE} bytes, found {}. Use the converted model.",
            meta.len()
        ));
    }
    let mut header = [0u8; 24];
    std::fs::File::open(&path)
        .and_then(|mut f| f.read_exact(&mut header))
        .map_err(|e| e.to_string())?;
    // This container is specific to the v3 repack, with private GGML types 4 and 5.
    if &header[..4] != b"GGUF"
        || header[4..8] != 3_u32.to_le_bytes()
        || header[8..16] != 962_u64.to_le_bytes()
        || header[16..24] != 57_u64.to_le_bytes()
    {
        return Err("Invalid Tachyon v3 container header in models/mobile.tmg".into());
    }
    let context_length = crate::gguf::context_length(&path)?;
    if context_length != Some(1_048_576) {
        return Err("Invalid Qwen4 context metadata in models/mobile.tmg".into());
    }
    Ok(tachyon_profiles(root, context_length, &TACHYON_HEADS))
}

fn tachyon_args(
    endpoint: &str,
    id: &str,
    context_size: u32,
    settings: ModelRuntimeSettings,
) -> Result<(Vec<String>, ModelRuntimeSettings), String> {
    let head = TACHYON_HEADS.iter().find(|h| h.id == id);
    if id != TACHYON_FILE && head.is_none() {
        return Err("Unknown Tachyon profile".into());
    }
    let settings = ModelRuntimeSettings {
        threads: settings.threads,
        reasoning_budget: settings.reasoning_budget,
        spec_draft_n_max: u16::from(head.is_some()),
        ..Default::default()
    };
    let url = reqwest::Url::parse(endpoint).map_err(|e| e.to_string())?;
    if url.scheme() != "http" || url.host_str() != Some("127.0.0.1") {
        return Err("Tachyon must use a local IPv4 endpoint".into());
    }
    let port = url.port().ok_or("Missing Tachyon port")?.to_string();
    let context_size = context_size.to_string();
    let threads = settings.threads.to_string();
    let reasoning_budget = settings.reasoning_budget.to_string();
    let mut args = vec![
        "--host",
        "127.0.0.1",
        "--port",
        &port,
        "--model",
        TACHYON_FILE,
        "--alias",
        id,
        "--ctx-size",
        &context_size,
        "--parallel",
        "1",
        "--threads",
        &threads,
        "--threads-batch",
        &threads,
        "--reasoning-budget",
        &reasoning_budget,
        "--jinja",
        "--offline",
        "--no-ui",
        "--fit",
        "off",
        "--n-gpu-layers",
        "0",
    ];
    if let Some(head) = head {
        args.extend([
            "--model-draft",
            head.filename,
            "--spec-type",
            "draft-mtp",
            "--spec-draft-n-max",
            "1",
            "--spec-draft-n-min",
            "0",
            "--spec-draft-p-min",
            "0",
        ]);
    }
    Ok((args.into_iter().map(str::to_owned).collect(), settings))
}

fn ik_server_args(
    endpoint: &str,
    id: &str,
    model: &Path,
    context_size: u32,
    mtp: &MtpConfig,
    settings: ModelRuntimeSettings,
) -> Result<Vec<String>, String> {
    let url =
        reqwest::Url::parse(endpoint).map_err(|error| format!("invalid endpoint: {error}"))?;
    let host = url.host_str().ok_or("endpoint host is missing")?;
    if url.scheme() != "http" || !matches!(host, "127.0.0.1" | "localhost") {
        return Err(
            "managed ik_llama.cpp endpoint must be http on 127.0.0.1 or localhost".to_owned(),
        );
    }
    // ik's canonical speculative API has no branching p_split equivalent.
    if settings.spec_draft_p_split != ModelRuntimeSettings::default().spec_draft_p_split {
        return Err(
            "ik_llama.cpp does not support spec_draft_p_split; keep the default 0.1 (unused)"
                .to_owned(),
        );
    }
    let mut args = vec![
        "--host".to_owned(),
        "127.0.0.1".to_owned(),
        "--port".to_owned(),
        url.port_or_known_default()
            .ok_or("endpoint port is missing")?
            .to_string(),
        "--model".to_owned(),
        model.to_str().ok_or("model path is not UTF-8")?.to_owned(),
        "--alias".to_owned(),
        id.to_owned(),
        "--ctx-size".to_owned(),
        context_size.to_string(),
        "--parallel".to_owned(),
        "1".to_owned(),
        "--threads".to_owned(),
        settings.threads.to_string(),
        "--threads-batch".to_owned(),
        settings.threads.to_string(),
        "--reasoning-budget".to_owned(),
        settings.reasoning_budget.to_string(),
        "--jinja".to_owned(),
    ];
    if settings.spec_draft_n_max > 0 && !matches!(mtp, MtpConfig::None) {
        if let MtpConfig::Companion(path) = mtp {
            args.extend([
                "--model-draft".to_owned(),
                path.to_str().ok_or("draft path is not UTF-8")?.to_owned(),
            ]);
        }
        args.extend([
            "--spec-type".to_owned(),
            "ngram-mod:n_max=64,n_min=48,ngram_size_n=24".to_owned(),
            "--spec-type".to_owned(),
            format!(
                "mtp:n_max={},n_min={},p_min={}",
                settings.spec_draft_n_max, settings.spec_draft_n_min, settings.spec_draft_p_min
            ),
        ]);
    }
    Ok(args)
}

struct RouterModelStatus {
    loaded: bool,
    failed: bool,
    progress: Option<ModelLoadProgress>,
}

fn router_model_status(body: &Value, id: &str) -> Option<RouterModelStatus> {
    let model = body
        .get("data")?
        .as_array()?
        .iter()
        .find(|model| model.get("id").and_then(Value::as_str) == Some(id))?;
    let status = model.get("status")?;
    let value = status
        .get("value")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(RouterModelStatus {
        loaded: value == "loaded",
        failed: status
            .get("failed")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        progress: status.get("progress").and_then(parse_load_progress),
    })
}

fn parse_load_progress(progress: &Value) -> Option<ModelLoadProgress> {
    let stages = progress
        .get("stages")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let current = progress
        .get("current")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(ModelLoadProgress {
        loading: true,
        stages,
        current,
        value: progress
            .get("value")
            .and_then(Value::as_f64)
            .unwrap_or_default()
            .clamp(0.0, 1.0),
    })
}

fn expected_load_stages(mtp: &MtpConfig, mtp_supported: bool, has_mmproj: bool) -> Vec<String> {
    let mut stages = vec!["text_model".to_owned()];
    if mtp_supported && matches!(mtp, MtpConfig::Companion(_)) {
        stages.push("spec_model".to_owned());
    }
    if has_mmproj {
        stages.push("mmproj_model".to_owned());
    }
    stages
}

fn normalize_load_progress(
    mut progress: ModelLoadProgress,
    expected_stages: &[String],
) -> ModelLoadProgress {
    let mut stages = expected_stages.to_vec();
    for stage in progress.stages {
        if !stages.contains(&stage) {
            stages.push(stage);
        }
    }
    progress.stages = stages;
    progress
}

fn load_progress_fraction(progress: &ModelLoadProgress) -> f64 {
    let Some(current) = progress.current.as_ref() else {
        return 0.0;
    };
    let Some(index) = progress.stages.iter().position(|stage| stage == current) else {
        return 0.0;
    };
    (index as f64 + progress.value.clamp(0.0, 1.0)) / progress.stages.len().max(1) as f64
}

fn monotonic_load_progress(
    current: &ModelLoadProgress,
    incoming: ModelLoadProgress,
    expected_stages: &[String],
) -> ModelLoadProgress {
    let incoming = normalize_load_progress(incoming, expected_stages);
    if load_progress_fraction(&incoming) >= load_progress_fraction(current) {
        incoming
    } else {
        current.clone()
    }
}

async fn update_load_progress(
    stored: &Mutex<ModelLoadProgress>,
    incoming: ModelLoadProgress,
    expected_stages: &[String],
) {
    let mut current = stored.lock().await;
    *current = monotonic_load_progress(&current, incoming, expected_stages);
}

async fn track_router_progress(
    mut response: reqwest::Response,
    model_id: &str,
    expected_stages: &[String],
    manager: &ModelManager,
) {
    let mut buffer = String::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(newline) = buffer.find('\n') {
            let line = buffer[..newline].trim().to_owned();
            buffer.drain(..=newline);
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            let Ok(event) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            if event.get("model").and_then(Value::as_str) != Some(model_id) {
                continue;
            }
            let Some(progress) = event
                .pointer("/data/progress")
                .and_then(parse_load_progress)
            else {
                continue;
            };
            update_load_progress(&manager.0.progress, progress, expected_stages).await;
        }
    }
}

fn router_preset_path(port: u16) -> PathBuf {
    std::env::temp_dir().join(format!("rust-chat2-llama-models-{port}.ini"))
}

fn router_preset(
    id: &str,
    model: &Path,
    context_size: u32,
    mtp: &MtpConfig,
    mtp_supported: bool,
    mmproj: Option<&Path>,
    settings: ModelRuntimeSettings,
) -> Result<String, String> {
    if id.contains(['\n', '\r', ']']) {
        return Err("model id cannot be represented in a llama-server preset".to_owned());
    }
    let model = model.to_str().ok_or("model path is not UTF-8")?;
    let glm_ocr = is_glm_ocr_model(model);
    let deepseek_ocr = is_deepseek_ocr_model(model);
    let mut preset = format!(
        "version = 1\n\n[{id}]\nmodel = {model}\nc = {context_size}\nparallel = 1\njinja = {}\nthreads = {}\nthreads-batch = {}\nreasoning-budget = {}\nspec-draft-n-max = {}\nspec-draft-n-min = {}\nspec-draft-p-split = {}\nspec-draft-p-min = {}\n",
        !deepseek_ocr,
        settings.threads,
        settings.threads,
        settings.reasoning_budget,
        settings.spec_draft_n_max,
        settings.spec_draft_n_min,
        settings.spec_draft_p_split,
        settings.spec_draft_p_min
    );
    if glm_ocr {
        // GLM-OCR's known-good llama.cpp configuration disables automatic memory
        // fitting and Flash Attention. MTP is intentionally omitted for image
        // requests because speculative decoding and multimodal input can conflict.
        preset.push_str("flash-attn = off\nfit = off\n");
    } else if deepseek_ocr {
        preset.push_str("chat-template = deepseek-ocr\nflash-attn = off\nno-warmup = true\n");
    } else {
        for pair in mtp_args(mtp, mtp_supported)?.as_chunks::<2>().0 {
            let key = pair[0].trim_start_matches('-');
            preset.push_str(&format!("{key} = {}\n", pair[1]));
        }
    }
    if let Some(mmproj) = mmproj {
        preset.push_str(&format!(
            "mmproj = {}\n",
            mmproj.to_str().ok_or("mmproj path is not UTF-8")?
        ));
    }
    Ok(preset)
}

fn is_glm_ocr_model(model: &str) -> bool {
    std::path::Path::new(model)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().starts_with("glm-ocr"))
}

fn is_deepseek_ocr_model(model: &str) -> bool {
    std::path::Path::new(model)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().starts_with("deepseek-ocr"))
}

fn validate_runtime_settings(settings: ModelRuntimeSettings) -> Result<(), String> {
    if settings.threads == 0 || settings.threads > MAX_THREADS {
        return Err(format!("threads must be between 1 and {MAX_THREADS}"));
    }
    if settings.reasoning_budget < -1 || settings.reasoning_budget > MAX_REASONING_BUDGET {
        return Err(format!(
            "reasoning budget must be -1 or between 0 and {MAX_REASONING_BUDGET}"
        ));
    }
    if settings.spec_draft_n_max > 1024 || settings.spec_draft_n_min > settings.spec_draft_n_max {
        return Err("speculative draft tokens must satisfy 0 <= min <= max <= 1024".to_owned());
    }
    if !(0.0..=1.0).contains(&settings.spec_draft_p_split)
        || !(0.0..=1.0).contains(&settings.spec_draft_p_min)
    {
        return Err("speculative probabilities must be between 0 and 1".to_owned());
    }
    Ok(())
}

fn system_info() -> SystemInfo {
    let logical_threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1);
    let physical_cores = physical_core_count();
    let recommended_threads = physical_cores
        .unwrap_or(logical_threads)
        .clamp(1, logical_threads);
    SystemInfo {
        logical_threads,
        physical_cores,
        recommended_threads,
    }
}

#[cfg(target_os = "linux")]
fn physical_core_count() -> Option<usize> {
    let entries = std::fs::read_dir("/sys/devices/system/cpu").ok()?;
    let mut cores = HashSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.strip_prefix("cpu").is_some_and(|value| {
            !value.is_empty() && value.chars().all(|character| character.is_ascii_digit())
        }) {
            continue;
        }
        let topology = entry.path().join("topology");
        let package = std::fs::read_to_string(topology.join("physical_package_id")).ok()?;
        let core = std::fs::read_to_string(topology.join("core_id")).ok()?;
        cores.insert((package.trim().to_owned(), core.trim().to_owned()));
    }
    (!cores.is_empty()).then_some(cores.len())
}

#[cfg(windows)]
fn physical_core_count() -> Option<usize> {
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformation, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
    };
    type Record = SYSTEM_LOGICAL_PROCESSOR_INFORMATION;
    let mut bytes = 0;
    // SAFETY: A null buffer and zero length request only the required byte count.
    unsafe { GetLogicalProcessorInformation(std::ptr::null_mut(), &mut bytes) };
    let count = bytes as usize / size_of::<Record>();
    if count == 0 || count * size_of::<Record>() != bytes as usize {
        return None;
    }
    let mut records = vec![Record::default(); count];
    // SAFETY: records has exactly the requested capacity and alignment. A topology
    // change can fail the call, in which case we fall back to logical threads.
    if unsafe { GetLogicalProcessorInformation(records.as_mut_ptr(), &mut bytes) } == 0 {
        return None;
    }
    let cores = records
        .iter()
        .take(bytes as usize / size_of::<Record>())
        .filter(|record| record.Relationship == RelationProcessorCore)
        .count();
    (cores > 0).then_some(cores)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn physical_core_count() -> Option<usize> {
    None
}

fn validate_context_size(context_size: u32, model_maximum: Option<u64>) -> Result<(), String> {
    if context_size != 0 && !(MIN_CONTEXT_SIZE..=MAX_CONTEXT_SIZE).contains(&context_size) {
        return Err(format!(
            "context size must be 0 or between {MIN_CONTEXT_SIZE} and {MAX_CONTEXT_SIZE}"
        ));
    }
    if context_size != 0 && model_maximum.is_some_and(|maximum| u64::from(context_size) > maximum) {
        return Err("context size exceeds the model maximum".to_owned());
    }
    Ok(())
}

fn discover_models(root: &Path) -> Result<Vec<ModelInfo>, String> {
    let mut models = Vec::new();
    let mut seen = HashSet::new();
    visit(root, root, &mut models, &mut seen)?;
    sort_models(&mut models);
    Ok(models)
}

fn sort_models(models: &mut [ModelInfo]) {
    models.sort_by(|left, right| {
        let family_rank = |name: &str| {
            let name = name.to_ascii_lowercase();
            if name.contains("gemma-4") || name.contains("gemma4") {
                0
            } else if name.contains("qwen") {
                1
            } else {
                2
            }
        };

        family_rank(&left.name)
            .cmp(&family_rank(&right.name))
            .then_with(|| left.size_bytes.cmp(&right.size_bytes))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
}

fn visit(
    root: &Path,
    path: &Path,
    models: &mut Vec<ModelInfo>,
    seen: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if path == root => return Err(error.to_string()),
        Err(_) => return Ok(()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit(root, &path, models, seen)?;
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower_name = name.to_ascii_lowercase();
        if !lower_name.ends_with(".gguf")
            || lower_name.starts_with("mmproj-")
            || lower_name.starts_with("mtp-")
        {
            continue;
        }
        let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
        let repo = relative
            .components()
            .next()
            .and_then(|value| value.as_os_str().to_str())
            .unwrap_or_default();
        if !repo.starts_with("models--") {
            continue;
        }
        let canonical = path.canonicalize().map_err(|error| error.to_string())?;
        if !seen.insert(canonical) {
            continue;
        }
        models.push(ModelInfo {
            id: relative.to_string_lossy().into_owned(),
            name: name.trim_end_matches(".gguf").to_owned(),
            size_bytes: path.metadata().map_err(|error| error.to_string())?.len(),
            mtp_mode: match detect_mtp(&path)? {
                MtpConfig::Companion(_) => Some(MtpMode::Companion),
                MtpConfig::Embedded => Some(MtpMode::Embedded),
                MtpConfig::None => None,
            },
            supports_vision: find_companion(&path, "mmproj-")?.is_some(),
            context_length: crate::gguf::context_length(&path).ok().flatten(),
        });
    }
    Ok(())
}

fn detect_mtp(model: &Path) -> Result<MtpConfig, String> {
    if let Some(path) = find_companion(model, "mtp-")? {
        return Ok(MtpConfig::Companion(path));
    }

    let mut header = Vec::with_capacity(64 * 1024);
    std::fs::File::open(model)
        .map_err(|error| error.to_string())?
        .take(64 * 1024)
        .read_to_end(&mut header)
        .map_err(|error| error.to_string())?;
    if header
        .windows(b"nextn_predict_layers".len())
        .any(|window| window == b"nextn_predict_layers")
    {
        return Ok(MtpConfig::Embedded);
    }
    Ok(MtpConfig::None)
}

fn find_companion(model: &Path, prefix: &str) -> Result<Option<PathBuf>, String> {
    let parent = model.parent().ok_or("model has no parent directory")?;
    let mut companions = std::fs::read_dir(parent)
        .map_err(|error| error.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    let name = name.to_ascii_lowercase();
                    name.starts_with(&prefix.to_ascii_lowercase()) && name.ends_with(".gguf")
                })
        })
        .collect::<Vec<_>>();
    companions.sort();
    if let Some(path) = companions.into_iter().next() {
        return Ok(Some(path));
    }
    Ok(None)
}

fn mtp_args(config: &MtpConfig, supported: bool) -> Result<Vec<String>, String> {
    if !supported {
        return Ok(Vec::new());
    }
    Ok(match config {
        MtpConfig::Companion(draft) => vec![
            "--model-draft".to_owned(),
            draft
                .to_str()
                .ok_or("MTP model path is not UTF-8")?
                .to_owned(),
            "--spec-type".to_owned(),
            "ngram-mod,draft-mtp".to_owned(),
            "--spec-ngram-mod-n-match".to_owned(),
            "24".to_owned(),
            "--spec-ngram-mod-n-min".to_owned(),
            "48".to_owned(),
            "--spec-ngram-mod-n-max".to_owned(),
            "64".to_owned(),
        ],
        MtpConfig::Embedded => vec!["--spec-type".to_owned(), "draft-mtp".to_owned()],
        MtpConfig::None => Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        InferenceEngine, ModelInfo, ModelRuntimeSettings, MtpConfig, MtpMode, discover_models,
        expected_load_stages, ik_server_args, monotonic_load_progress, mtp_args,
        normalize_load_progress, parse_load_progress, router_model_status, router_preset,
        sort_models, validate_context_size, validate_runtime_settings,
    };

    #[test]
    fn ik_uses_canonical_speculation_without_multimodal_or_router_flags() {
        let args = ik_server_args(
            "http://127.0.0.1:18101",
            "model",
            std::path::Path::new("/models/model.gguf"),
            8192,
            &MtpConfig::Companion("/models/mtp.gguf".into()),
            ModelRuntimeSettings::default(),
        )
        .unwrap();
        assert!(
            args.windows(2)
                .any(|p| p == ["--model-draft", "/models/mtp.gguf"])
        );
        assert!(
            args.windows(2)
                .any(|p| p == ["--spec-type", "mtp:n_max=3,n_min=0,p_min=0"])
        );
        assert!(
            !args
                .iter()
                .any(|arg| matches!(arg.as_str(), "--mmproj" | "--models-preset" | "draft-mtp"))
        );
        let disabled = ik_server_args(
            "http://127.0.0.1:18101",
            "model",
            std::path::Path::new("/models/model.gguf"),
            8192,
            &MtpConfig::Companion("/models/mtp.gguf".into()),
            ModelRuntimeSettings {
                spec_draft_n_max: 0,
                ..ModelRuntimeSettings::default()
            },
        )
        .unwrap();
        assert!(
            !disabled
                .iter()
                .any(|arg| matches!(arg.as_str(), "--model-draft" | "--spec-type"))
        );
    }

    #[test]
    fn ik_rejects_unsupported_settings_and_engine_names() {
        assert_eq!(
            InferenceEngine::parse("ik_llama.cpp"),
            Ok(InferenceEngine::IkLlamaCpp)
        );
        assert_eq!(
            InferenceEngine::parse("llama.cpp"),
            Ok(InferenceEngine::LlamaCpp)
        );
        assert!(InferenceEngine::parse("typo").is_err());
        for (endpoint, split) in [
            ("https://127.0.0.1:18101", 0.1),
            ("http://example.com:18101", 0.1),
            ("http://127.0.0.1:18101", 0.5),
        ] {
            assert!(
                ik_server_args(
                    endpoint,
                    "model",
                    std::path::Path::new("model.gguf"),
                    8192,
                    &MtpConfig::None,
                    ModelRuntimeSettings {
                        spec_draft_p_split: split,
                        ..ModelRuntimeSettings::default()
                    }
                )
                .is_err()
            );
        }
    }

    #[test]
    fn validates_context_size_against_global_and_model_limits() {
        assert!(validate_context_size(0, Some(32_768)).is_ok());
        assert!(validate_context_size(8_192, Some(32_768)).is_ok());
        assert_eq!(
            validate_context_size(65_536, Some(32_768)),
            Err("context size exceeds the model maximum".to_owned())
        );
        assert!(validate_context_size(511, None).is_err());
        assert!(validate_context_size(1_048_577, None).is_err());
    }

    #[test]
    fn validates_threads_and_reasoning_budget() {
        assert!(
            validate_runtime_settings(ModelRuntimeSettings {
                threads: 8,
                reasoning_budget: -1,
                ..ModelRuntimeSettings::default()
            })
            .is_ok()
        );
        assert!(
            validate_runtime_settings(ModelRuntimeSettings {
                threads: 0,
                reasoning_budget: -1,
                ..ModelRuntimeSettings::default()
            })
            .is_err()
        );
        assert!(
            validate_runtime_settings(ModelRuntimeSettings {
                spec_draft_n_max: 3,
                spec_draft_n_min: 4,
                ..ModelRuntimeSettings::default()
            })
            .is_err()
        );
    }

    #[test]
    fn missing_cache_is_an_error() {
        assert!(
            discover_models(std::path::Path::new("/definitely/missing/rust-chat-models")).is_err()
        );
    }

    #[test]
    fn sorts_gemma_then_qwen_then_other_by_size() {
        let model = |name: &str, size_bytes| ModelInfo {
            id: name.to_owned(),
            name: name.to_owned(),
            size_bytes,
            mtp_mode: None,
            supports_vision: false,
            context_length: None,
        };
        let mut models = vec![
            model("other-small", 1),
            model("Qwen3.5-9B", 90),
            model("gemma-4-12B", 120),
            model("Qwen3.5-2B", 20),
            model("gemma-4-E2B", 25),
            model("gemma-4-E4B", 40),
        ];

        sort_models(&mut models);

        assert_eq!(
            models
                .iter()
                .map(|model| model.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "gemma-4-E2B",
                "gemma-4-E4B",
                "gemma-4-12B",
                "Qwen3.5-2B",
                "Qwen3.5-9B",
                "other-small",
            ]
        );
    }

    #[test]
    fn detects_companion_and_embedded_mtp_models() {
        let root = std::env::temp_dir().join(format!(
            "rust-chat-mtp-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let gemma = root.join("models--unsloth--gemma/snapshots/one");
        let qwen = root.join("models--unsloth--qwen/snapshots/two");
        std::fs::create_dir_all(&gemma).expect("gemma dir");
        std::fs::create_dir_all(&qwen).expect("qwen dir");
        std::fs::write(gemma.join("gemma.gguf"), b"GGUF").expect("gemma model");
        std::fs::write(gemma.join("mtp-gemma.gguf"), b"GGUF").expect("gemma mtp");
        std::fs::write(gemma.join("mmproj-F16.gguf"), b"GGUF").expect("gemma mmproj");
        std::fs::write(
            qwen.join("qwen.gguf"),
            b"GGUF qwen35.nextn_predict_layers embedded",
        )
        .expect("qwen model");

        let models = discover_models(&root).expect("models");
        assert_eq!(models.len(), 2);
        let gemma_model = models
            .iter()
            .find(|model| model.name == "gemma")
            .expect("gemma model");
        let qwen_model = models
            .iter()
            .find(|model| model.name == "qwen")
            .expect("qwen model");
        assert_eq!(gemma_model.mtp_mode, Some(MtpMode::Companion));
        assert!(gemma_model.supports_vision);
        assert_eq!(qwen_model.mtp_mode, Some(MtpMode::Embedded));
        assert!(!qwen_model.supports_vision);

        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn discovers_gguf_from_non_unsloth_hugging_face_repository() {
        let root = std::env::temp_dir().join(format!(
            "rust-chat-hf-model-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let snapshot = root.join("models--example-org--chat-model/snapshots/revision");
        std::fs::create_dir_all(&snapshot).expect("snapshot dir");
        std::fs::write(snapshot.join("chat-model.gguf"), b"GGUF").expect("model");
        std::fs::write(snapshot.join("mmproj-chat-model.gguf"), b"GGUF").expect("mmproj");
        std::fs::write(snapshot.join("mtp-chat-model.gguf"), b"GGUF").expect("mtp");

        let models = discover_models(&root).expect("models");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].name, "chat-model");

        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn builds_each_mtp_command_shape() {
        assert_eq!(
            mtp_args(&MtpConfig::Embedded, true).expect("embedded args"),
            ["--spec-type", "draft-mtp"]
        );
        let args = mtp_args(&MtpConfig::Companion("/models/mtp.gguf".into()), true)
            .expect("companion args");
        assert_eq!(
            &args[..4],
            [
                "--model-draft",
                "/models/mtp.gguf",
                "--spec-type",
                "ngram-mod,draft-mtp"
            ]
        );
        assert!(
            mtp_args(&MtpConfig::Companion("/models/mtp.gguf".into()), false)
                .expect("unsupported runtime")
                .is_empty()
        );
    }

    #[test]
    fn builds_router_preset_with_mtp_and_mmproj() {
        let preset = router_preset(
            "models--example/snapshots/one/model.gguf",
            std::path::Path::new("/models/model.gguf"),
            8192,
            &MtpConfig::Companion("/models/mtp.gguf".into()),
            true,
            Some(std::path::Path::new("/models/mmproj.gguf")),
            ModelRuntimeSettings {
                threads: 8,
                reasoning_budget: -1,
                ..ModelRuntimeSettings::default()
            },
        )
        .expect("preset");

        assert!(preset.contains("model = /models/model.gguf"));
        assert!(preset.contains("model-draft = /models/mtp.gguf"));
        assert!(preset.contains("spec-type = ngram-mod,draft-mtp"));
        assert!(preset.contains("mmproj = /models/mmproj.gguf"));
        assert!(preset.contains("threads = 8"));
        assert!(preset.contains("reasoning-budget = -1"));
        assert!(preset.contains("spec-draft-n-max = 3"));
        assert!(preset.contains("spec-draft-n-min = 0"));
        assert!(preset.contains("spec-draft-p-split = 0.1"));
        assert!(preset.contains("spec-draft-p-min = 0"));
    }

    #[test]
    fn builds_glm_ocr_preset_without_mtp() {
        let preset = router_preset(
            "models--local--GLM-OCR-GGUF/snapshots/local/GLM-OCR-f16.gguf",
            std::path::Path::new("/models/GLM-OCR-f16.gguf"),
            8192,
            &MtpConfig::Embedded,
            true,
            Some(std::path::Path::new("/models/mmproj-GLM-OCR-Q8_0.gguf")),
            ModelRuntimeSettings::default(),
        )
        .expect("preset");

        assert!(preset.contains("flash-attn = off"));
        assert!(preset.contains("fit = off"));
        assert!(preset.contains("mmproj = /models/mmproj-GLM-OCR-Q8_0.gguf"));
        assert!(!preset.contains("spec-type = draft-mtp"));
    }

    #[test]
    fn builds_deepseek_ocr_preset_with_required_template() {
        let preset = router_preset(
            "models--local--deepseek-ocr-2-GGUF/snapshots/local/deepseek-ocr-2-Q4_K_M.gguf",
            std::path::Path::new("/models/deepseek-ocr-2-Q4_K_M.gguf"),
            8192,
            &MtpConfig::None,
            true,
            Some(std::path::Path::new(
                "/models/mmproj-deepseek-ocr-2-bf16.gguf",
            )),
            ModelRuntimeSettings::default(),
        )
        .expect("preset");

        assert!(preset.contains("jinja = false"));
        assert!(preset.contains("chat-template = deepseek-ocr"));
        assert!(preset.contains("flash-attn = off"));
        assert!(preset.contains("no-warmup = true"));
    }

    #[test]
    fn parses_router_status_and_load_progress() {
        let progress = parse_load_progress(&json!({
            "stages": ["text_model", "spec_model"],
            "current": "spec_model",
            "value": 0.5
        }))
        .expect("progress");
        assert_eq!(progress.stages, ["text_model", "spec_model"]);
        assert_eq!(progress.current.as_deref(), Some("spec_model"));
        assert_eq!(progress.value, 0.5);

        let status = router_model_status(
            &json!({
                "data": [{
                    "id": "model-id",
                    "status": { "value": "loaded" }
                }]
            }),
            "model-id",
        )
        .expect("status");
        assert!(status.loaded);
        assert!(!status.failed);
    }

    #[test]
    fn fixes_all_expected_stages_before_progress_updates() {
        let stages = expected_load_stages(
            &MtpConfig::Companion(std::path::PathBuf::from("draft.gguf")),
            true,
            true,
        );
        assert_eq!(stages, ["text_model", "spec_model", "mmproj_model"]);

        let progress = normalize_load_progress(
            super::ModelLoadProgress {
                loading: true,
                stages: vec!["text_model".to_owned()],
                current: Some("text_model".to_owned()),
                value: 0.95,
            },
            &stages,
        );
        assert_eq!(progress.stages, stages);
        assert_eq!(progress.value, 0.95);
    }

    #[test]
    fn ignores_out_of_order_progress_updates() {
        let stages = vec!["text_model".to_owned(), "spec_model".to_owned()];
        let current = super::ModelLoadProgress {
            loading: true,
            stages: stages.clone(),
            current: Some("spec_model".to_owned()),
            value: 0.4,
        };
        let delayed = super::ModelLoadProgress {
            loading: true,
            stages: vec!["text_model".to_owned()],
            current: Some("text_model".to_owned()),
            value: 0.98,
        };

        assert_eq!(monotonic_load_progress(&current, delayed, &stages), current);
    }
}

#[cfg(test)]
mod tachyon_tests {
    use super::*;
    #[test]
    fn tachyon_uses_only_the_local_repacked_file() {
        let (args, settings) = tachyon_args(
            "http://127.0.0.1:35731",
            TACHYON_FILE,
            8192,
            ModelRuntimeSettings::default(),
        )
        .unwrap();
        assert_eq!(settings.spec_draft_n_max, 0);
        for pair in [
            ["--model", "mobile.tmg"],
            ["--host", "127.0.0.1"],
            ["--port", "35731"],
            ["--n-gpu-layers", "0"],
        ] {
            assert!(args.windows(2).any(|a| a == pair));
        }
        assert!(args.iter().any(|a| a == "--offline"));
        assert!(!args.iter().any(|a| a.contains("draft")));
        assert!(
            tachyon_args(
                "http://192.0.2.1:4444",
                TACHYON_FILE,
                8192,
                ModelRuntimeSettings::default()
            )
            .is_err()
        );
    }
    #[test]
    fn tachyon_mtp_uses_one_local_draft_and_never_changes_the_main_model() {
        for head in &TACHYON_HEADS {
            let (args, settings) = tachyon_args(
                "http://127.0.0.1:35731",
                head.id,
                8192,
                ModelRuntimeSettings::default(),
            )
            .unwrap();
            assert_eq!(settings.spec_draft_n_max, 1);
            for pair in [
                ["--model", TACHYON_FILE],
                ["--alias", head.id],
                ["--model-draft", head.filename],
                ["--spec-type", "draft-mtp"],
                ["--spec-draft-n-max", "1"],
                ["--spec-draft-n-min", "0"],
                ["--spec-draft-p-min", "0"],
                ["--n-gpu-layers", "0"],
            ] {
                assert!(args.windows(2).any(|a| a == pair));
            }
            assert_eq!(args.iter().filter(|s| *s == "--model-draft").count(), 1);
        }
        assert!(
            tachyon_args(
                "http://127.0.0.1:35731",
                "../other.gguf",
                8192,
                ModelRuntimeSettings::default()
            )
            .is_err()
        );
    }

    #[test]
    fn optional_heads_are_checked_and_ordered_without_loading_them() {
        let root = std::env::temp_dir().join(format!("rust-chat2-heads-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut heads = TACHYON_HEADS;
        for h in &mut heads {
            h.size = 4096;
        }
        let profiles = || tachyon_profiles(&root, Some(8192), &heads);
        let ids = || profiles().into_iter().map(|p| p.id).collect::<Vec<_>>();
        let mut bytes = [0u8; 4096];
        bytes[..4].copy_from_slice(b"GGUF");
        bytes[4..8].copy_from_slice(&3u32.to_le_bytes());
        bytes[8..16].copy_from_slice(&32u64.to_le_bytes());
        let key = b"qwen4exp.nextn_predict_layers\x04\0\0\0\x01\0\0\0";
        bytes[400..400 + key.len()].copy_from_slice(key);
        std::fs::write(root.join("mtp-unrelated.gguf"), bytes).unwrap();
        std::fs::write(root.join(heads[0].filename), &bytes[..512]).unwrap();
        std::fs::write(root.join(heads[1].filename), [0u8; 4096]).unwrap();
        assert_eq!(ids(), [TACHYON_FILE]);
        std::fs::write(root.join(heads[1].filename), bytes).unwrap();
        assert_eq!(ids(), [heads[1].id, TACHYON_FILE]);
        std::fs::write(root.join(heads[0].filename), bytes).unwrap();
        assert_eq!(ids(), [heads[0].id, heads[1].id, TACHYON_FILE]);
        let models = profiles();
        assert_eq!(models[0].mtp_mode, Some(MtpMode::Companion));
        assert_eq!(models[0].size_bytes, TACHYON_SIZE + 4096);
        assert_eq!(models[2].mtp_mode, None);
        std::fs::remove_file(root.join(heads[1].filename)).unwrap();
        assert_eq!(ids(), [heads[0].id, TACHYON_FILE]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_or_incomplete_model_is_not_loaded() {
        let root = std::env::temp_dir().join(format!("rust-chat2-tmg-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("original.tm"), b"TMQ4").unwrap();
        assert!(tachyon_models(&root).unwrap().is_empty());
        std::fs::write(root.join(TACHYON_FILE), b"TMQ4").unwrap();
        assert!(tachyon_models(&root).unwrap_err().contains("expected"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
