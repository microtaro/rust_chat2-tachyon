use axum::{
    Json,
    body::Body,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{Response, header},
    routing::post,
};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    error::ApiError,
    upstream::{ChatMessage, ChatSamplingSettings},
};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum ChatRole {
    User,
    Assistant,
}

#[derive(Deserialize)]
struct HistoryMessage {
    role: ChatRole,
    content: String,
    #[serde(default)]
    image_data_url: Option<String>,
}

#[derive(Deserialize)]
struct ChatRequest {
    message: String,
    #[serde(default)]
    history: Vec<HistoryMessage>,
    #[serde(default)]
    enable_thinking: bool,
    #[serde(default)]
    sampling: ChatSamplingSettings,
    #[serde(default)]
    image_data_url: Option<String>,
}

#[derive(Serialize)]
struct ChatResponse {
    message: String,
}

async fn chat(
    State(state): State<AppState>,
    payload: Result<Json<ChatRequest>, JsonRejection>,
) -> Result<Json<ChatResponse>, ApiError> {
    let Json(request) = payload.map_err(|_| ApiError::invalid_request())?;
    let model = state.models.loaded_model_id().await;
    let (messages, enable_thinking, sampling) = request.into_messages(model.as_deref())?;
    let message = state
        .chat_client
        .complete_with_model(&messages, model.as_deref(), enable_thinking, sampling)
        .await
        .map_err(ApiError::upstream)?;

    Ok(Json(ChatResponse { message }))
}

async fn chat_stream(
    State(state): State<AppState>,
    payload: Result<Json<ChatRequest>, JsonRejection>,
) -> Result<Response<Body>, ApiError> {
    let Json(request) = payload.map_err(|_| ApiError::invalid_request())?;
    let model = state.models.loaded_model_id().await;
    let (messages, enable_thinking, sampling) = request.into_messages(model.as_deref())?;
    let upstream = state
        .chat_client
        .stream_with_model(&messages, model.as_deref(), enable_thinking, sampling)
        .await
        .map_err(ApiError::upstream)?;
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(upstream.bytes_stream()))
        .map_err(|error| ApiError::internal(error.to_string()))
}

impl ChatRequest {
    fn into_messages(
        self,
        model: Option<&str>,
    ) -> Result<(Vec<ChatMessage>, bool, ChatSamplingSettings), ApiError> {
        let message = self.message.trim();
        if message.is_empty() {
            return Err(ApiError::empty_message());
        }

        let mut messages = self
            .history
            .into_iter()
            .filter_map(|item| {
                let content = item.content.trim().to_owned();
                let image = item.image_data_url.filter(|url| valid_image_data_url(url));
                (!content.is_empty()).then_some(ChatMessage::new(
                    match item.role {
                        ChatRole::User => "user",
                        ChatRole::Assistant => "assistant",
                    },
                    model_image_prompt(model, &content, image.is_some()),
                    image,
                ))
            })
            .collect::<Vec<_>>();
        if self
            .image_data_url
            .as_ref()
            .is_some_and(|url| !valid_image_data_url(url) || url.len() > 12 * 1024 * 1024)
        {
            return Err(ApiError::invalid_request());
        }
        messages.push(ChatMessage::new(
            "user",
            model_image_prompt(model, message, self.image_data_url.is_some()),
            self.image_data_url,
        ));
        let sampling = self
            .sampling
            .validate()
            .map_err(|_| ApiError::invalid_request())?;
        Ok((messages, self.enable_thinking, sampling))
    }
}

fn model_image_prompt(model: Option<&str>, message: &str, has_image: bool) -> String {
    if !has_image {
        return message.to_owned();
    }
    let model = model.unwrap_or_default().to_ascii_lowercase();
    if model.contains("glm-ocr") {
        return "Text Recognition:".to_owned();
    }
    if model.contains("deepseek-ocr") {
        return "Free OCR.".to_owned();
    }
    message.to_owned()
}

fn valid_image_data_url(value: &str) -> bool {
    ["png", "jpeg", "webp", "gif", "bmp"]
        .iter()
        .any(|kind| value.starts_with(&format!("data:image/{kind};base64,")))
}

pub fn router() -> axum::Router<crate::AppState> {
    axum::Router::new()
        .route("/api/chat", post(chat))
        .route("/api/chat/stream", post(chat_stream))
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
}

#[cfg(test)]
mod tests {
    use super::model_image_prompt;

    #[test]
    fn uses_model_specific_ocr_prompts_only_for_images() {
        assert_eq!(
            model_image_prompt(
                Some("models--local--GLM-OCR-GGUF/model.gguf"),
                "読んで",
                true
            ),
            "Text Recognition:"
        );
        assert_eq!(
            model_image_prompt(Some("deepseek-ocr-2-Q4_K_M.gguf"), "読んで", true),
            "Free OCR."
        );
        assert_eq!(
            model_image_prompt(Some("GLM-OCR-f16.gguf"), "続けて", false),
            "続けて"
        );
        assert_eq!(
            model_image_prompt(Some("gemma-4-E2B.gguf"), "説明して", true),
            "説明して"
        );
    }
}
