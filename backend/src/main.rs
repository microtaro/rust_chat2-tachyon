use rust_chat_backend::{app, config, model_manager::ModelManager, upstream::OpenAiChatClient};
use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();

    if let Err(error) = run().await {
        tracing::error!(%error, "Rust Chat backend failed");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let port = config::port_from_env().map_err(std::io::Error::other)?;
    let chat_config = config::chat_config_from_env().map_err(std::io::Error::other)?;
    let chat_client = OpenAiChatClient::new(chat_config).map_err(std::io::Error::other)?;
    let models = ModelManager::from_env().map_err(std::io::Error::other)?;
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    info!(port, "Rust Chat backend started");

    axum::serve(listener, app(chat_client, models))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(%error, "failed to listen for shutdown signal");
    }
}
