use crate::{
    AppState,
    error::ApiError,
    model_manager::{ModelInfo, ModelLoadProgress, ModelRuntimeSettings, SystemInfo},
};
use axum::{
    Json,
    extract::State,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct ModelsResponse {
    models: Vec<ModelInfo>,
    loaded_model_id: Option<String>,
    loaded_context_size: Option<u64>,
    loaded_threads: Option<u16>,
    loaded_reasoning_budget: Option<i32>,
    loaded_spec_draft_n_max: Option<u16>,
    loaded_spec_draft_n_min: Option<u16>,
    loaded_spec_draft_p_split: Option<f64>,
    loaded_spec_draft_p_min: Option<f64>,
    system: SystemInfo,
}

#[derive(Deserialize)]
struct LoadRequest {
    id: String,
    context_size: Option<u32>,
    threads: u16,
    reasoning_budget: i32,
    spec_draft_n_max: u16,
    spec_draft_n_min: u16,
    spec_draft_p_split: f64,
    spec_draft_p_min: f64,
}

async fn list(State(state): State<AppState>) -> Result<Json<ModelsResponse>, ApiError> {
    let loaded_model_id = state.models.loaded_model_id().await;
    let loaded_context_size = state.models.loaded_context_size().await;
    let loaded_settings = state.models.loaded_settings().await;
    Ok(Json(ModelsResponse {
        models: state.models.models().map_err(ApiError::internal)?,
        loaded_model_id,
        loaded_context_size,
        loaded_threads: loaded_settings.map(|settings| settings.threads),
        loaded_reasoning_budget: loaded_settings.map(|settings| settings.reasoning_budget),
        loaded_spec_draft_n_max: loaded_settings.map(|settings| settings.spec_draft_n_max),
        loaded_spec_draft_n_min: loaded_settings.map(|settings| settings.spec_draft_n_min),
        loaded_spec_draft_p_split: loaded_settings.map(|settings| settings.spec_draft_p_split),
        loaded_spec_draft_p_min: loaded_settings.map(|settings| settings.spec_draft_p_min),
        system: state.models.system_info(),
    }))
}

async fn load(
    State(state): State<AppState>,
    Json(request): Json<LoadRequest>,
) -> Result<Json<ModelsResponse>, ApiError> {
    state
        .models
        .load(
            &request.id,
            request.context_size,
            ModelRuntimeSettings {
                threads: request.threads,
                reasoning_budget: request.reasoning_budget,
                spec_draft_n_max: request.spec_draft_n_max,
                spec_draft_n_min: request.spec_draft_n_min,
                spec_draft_p_split: request.spec_draft_p_split,
                spec_draft_p_min: request.spec_draft_p_min,
            },
        )
        .await
        .map_err(ApiError::internal)?;
    list(State(state)).await
}

async fn unload(State(state): State<AppState>) -> Result<Json<ModelsResponse>, ApiError> {
    state.models.unload().await.map_err(ApiError::internal)?;
    list(State(state)).await
}

async fn progress(State(state): State<AppState>) -> Json<ModelLoadProgress> {
    Json(state.models.load_progress().await)
}

pub fn router() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/api/models", get(list))
        .route("/api/models/progress", get(progress))
        .route("/api/models/load", post(load))
        .route("/api/models/unload", post(unload))
}
