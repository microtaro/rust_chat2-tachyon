pub mod config;
pub mod error;
mod gguf;
pub mod model_manager;
pub mod upstream;

mod routes;

use model_manager::ModelManager;
use upstream::OpenAiChatClient;

#[derive(Clone)]
pub struct AppState {
    pub chat_client: OpenAiChatClient,
    pub models: ModelManager,
}

pub fn app(chat_client: OpenAiChatClient, models: ModelManager) -> axum::Router {
    let state = AppState {
        chat_client,
        models,
    };
    axum::Router::<AppState>::new()
        .merge(routes::health::router())
        .merge(routes::chat::router())
        .merge(routes::models::router())
        .with_state(state)
}
