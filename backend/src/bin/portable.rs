// The Windows build is self-contained. Start it from any working directory.
use axum::{
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use rust_chat_backend::{
    app,
    config::ChatConfig,
    model_manager::{InferenceEngine, ModelManager, ModelRuntimeSettings},
    upstream::OpenAiChatClient,
};
use std::{
    env, fs, io,
    net::TcpListener as StdListener,
    path::{Path, PathBuf},
    process::Command,
};
use tokio::net::TcpListener;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    let path = if path == "/" { "/index.html" } else { path };
    include!(concat!(env!("OUT_DIR"), "/pages.rs"))
}
async fn ui(uri: Uri) -> Response {
    match asset(uri.path()) {
        Some((mime, bytes)) => (
            [
                (header::CONTENT_TYPE, mime),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn paths(root: &Path) -> (PathBuf, PathBuf) {
    (
        root.join("bin")
            .join(format!("llama-server{}", env::consts::EXE_SUFFIX)),
        root.join("models"),
    )
}

fn check_cpu() -> Result<()> {
    #[cfg(target_arch = "x86_64")]
    if !(is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2"))
    {
        return Err("The CPU needs AVX2, FMA, F16C and BMI2 for this build.".into());
    }
    Ok(())
}

fn check_server(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err("Missing bin/llama-server. Restore the server from this Git checkout.".into());
    }
    let result = Command::new(path).arg("--version").output()?;
    let mut version = result.stdout;
    version.extend(result.stderr);
    if !result.status.success() || !String::from_utf8_lossy(&version).contains("26c4f74") {
        return Err(format!(
            "Unexpected Tachyon server. Use the server from the same Git revision. {}",
            String::from_utf8_lossy(&version)
        )
        .into());
    }
    Ok(())
}

#[cfg(windows)]
fn browser(url: &str) {
    if Command::new("cmd.exe")
        .args(["/d", "/c", "start", "", url])
        .status()
        .is_err()
    {
        eprintln!("Open {url} in your browser.");
    }
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("rust_chat2: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let mode = env::args().nth(1).unwrap_or_default();
    if !matches!(mode.as_str(), "" | "--setup" | "--no-browser") {
        return Err("Usage: rust-chat2 [--setup | --no-browser]".into());
    }
    let exe = env::current_exe()?;
    let root = exe.parent().ok_or("No application directory")?;
    let (server, models_dir) = paths(root);
    check_cpu()?;
    check_server(&server)?;
    fs::create_dir_all(&models_dir)?;
    let setup = mode == "--setup";
    // The server is reachable only from this PC. Recheck availability at load.
    let port = StdListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
    let endpoint = format!("http://127.0.0.1:{port}");
    let manager =
        ModelManager::with_engine(server, &models_dir, &endpoint, InferenceEngine::Tachyon);
    let profiles = manager.models()?;
    let Some(default) = profiles.first() else {
        let missing = "Place the converted file in models\\mobile.tmg, then run Start.cmd.";
        if setup {
            println!("Application ready. {missing}");
            return Ok(());
        }
        return Err(missing.into());
    };
    println!("Startup profile: {}", default.id);
    if setup {
        println!("Application and model header OK. Run Start.cmd.");
        return Ok(());
    }
    let listener = match TcpListener::bind(("127.0.0.1", 5109)).await {
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            TcpListener::bind(("127.0.0.1", 0)).await?
        }
        other => other?,
    };
    let url = format!("http://{}/", listener.local_addr()?);
    let client = OpenAiChatClient::new(ChatConfig {
        endpoint,
        model: default.id.clone(),
    })?;
    let threads = manager.system_info().recommended_threads.min(512) as u16;
    let settings = ModelRuntimeSettings {
        threads,
        ..Default::default()
    };
    println!("Loading Tachyon Mobile on CPU ({threads} threads, 8192 context)...");
    manager.load(&default.id, Some(8192), settings).await?;
    let router = app(client, manager.clone()).fallback_service(get(ui));
    println!("Open {url}   Press Ctrl+C in this window to stop.");
    #[cfg(windows)]
    if mode != "--no-browser" {
        browser(&url);
    }
    let outcome = axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await;
    manager.unload().await?;
    outcome?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assets_are_embedded_but_weights_and_private_files_are_not_served() {
        let page = std::str::from_utf8(asset("/").unwrap().1).unwrap();
        let refs: Vec<_> = page
            .split('"')
            .filter(|s| s.starts_with("/assets/"))
            .collect();
        assert!(refs.len() >= 2);
        for path in refs {
            assert!(!asset(path).unwrap().1.is_empty());
        }
        for path in [
            "/models/mobile.tmg",
            "/../models/mobile.tmg",
            "/.env",
            "/bin/llama-server.exe",
            "/assets/../index.html",
        ] {
            assert!(asset(path).is_none());
        }
    }
    #[test]
    fn changing_the_install_root_changes_both_paths() {
        for root in ["first", "別の 場所/テスト"] {
            let root = Path::new(root);
            let (engine, models) = paths(root);
            assert_eq!(engine.parent().unwrap(), root.join("bin"));
            assert_eq!(models, root.join("models"));
        }
    }
}
