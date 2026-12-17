use std::{fmt, time::Duration};

use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};

use crate::config::ChatConfig;

#[derive(Clone)]
pub struct OpenAiChatClient {
    client: Client,
    completions_endpoint: Url,
    model: String,
}

#[derive(Debug)]
pub enum UpstreamError {
    HttpStatus(StatusCode),
    Communication(reqwest::Error),
    InvalidResponse(serde_json::Error),
    MissingMessage,
}

impl fmt::Display for UpstreamError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HttpStatus(status) => write!(formatter, "upstream returned HTTP {status}"),
            Self::Communication(error) => {
                write!(formatter, "upstream communication failed: {error}")
            }
            Self::InvalidResponse(error) => {
                write!(formatter, "upstream response was invalid: {error}")
            }
            Self::MissingMessage => {
                formatter.write_str("upstream response had no assistant message")
            }
        }
    }
}

impl std::error::Error for UpstreamError {}

#[derive(Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    cache_prompt: bool,
    stream: bool,
    chat_template_kwargs: ChatTemplateKwargs,
    temperature: f32,
    top_p: f32,
    top_k: u32,
    repeat_penalty: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct ChatSamplingSettings {
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub repeat_penalty: f32,
}

impl Default for ChatSamplingSettings {
    fn default() -> Self {
        Self {
            temperature: 1.0,
            top_p: 0.95,
            top_k: 64,
            repeat_penalty: 1.0,
        }
    }
}

impl ChatSamplingSettings {
    pub fn validate(self) -> Result<Self, String> {
        if !(0.0..=2.0).contains(&self.temperature)
            || !(0.0..=1.0).contains(&self.top_p)
            || self.top_k > 1000
            || !(0.5..=2.0).contains(&self.repeat_penalty)
        {
            return Err("invalid sampling settings".to_owned());
        }
        Ok(self)
    }
}

#[derive(Serialize)]
struct ChatTemplateKwargs {
    enable_thinking: bool,
}

#[derive(Serialize)]
pub struct ChatMessage {
    pub role: &'static str,
    pub content: ChatContent,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum ChatContent {
    Text(String),
    Parts(Vec<ChatContentPart>),
}

#[derive(Serialize)]
#[serde(tag = "type")]
pub enum ChatContentPart {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "image_url")]
    Image { image_url: ImageUrl },
}

#[derive(Serialize)]
pub struct ImageUrl {
    url: String,
}

impl ChatMessage {
    pub fn new(role: &'static str, text: String, image_data_url: Option<String>) -> Self {
        let content = match image_data_url {
            Some(url) => ChatContent::Parts(vec![
                ChatContentPart::Image {
                    image_url: ImageUrl { url },
                },
                ChatContentPart::Text { text },
            ]),
            None => ChatContent::Text(text),
        };
        Self { role, content }
    }
}

#[derive(Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatCompletionChoice>,
}

#[derive(Deserialize)]
struct ChatCompletionChoice {
    message: AssistantMessage,
}

#[derive(Deserialize)]
struct AssistantMessage {
    content: String,
}

impl OpenAiChatClient {
    pub fn new(config: ChatConfig) -> Result<Self, String> {
        let endpoint = format!(
            "{}/v1/chat/completions",
            config.endpoint.trim_end_matches('/')
        );
        let completions_endpoint = Url::parse(&endpoint)
            .map_err(|error| format!("RUST_CHAT_OPENAI_ENDPOINT is invalid: {error}"))?;
        if !matches!(completions_endpoint.scheme(), "http" | "https") {
            return Err("RUST_CHAT_OPENAI_ENDPOINT must use http or https".to_owned());
        }
        let mut builder = Client::builder();
        if matches!(
            completions_endpoint.host_str(),
            Some("127.0.0.1" | "localhost" | "[::1]")
        ) {
            builder = builder.no_proxy();
        }
        let client = builder
            // OCR and long-context inference can legitimately take several minutes
            // before the first streamed token. Limit connection establishment, but
            // let the request live until the caller completes or cancels it.
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|error| format!("failed to create upstream client: {error}"))?;

        Ok(Self {
            client,
            completions_endpoint,
            model: config.model,
        })
    }

    pub async fn complete(&self, message: &str) -> Result<String, UpstreamError> {
        self.complete_with_model(
            &[ChatMessage::new("user", message.to_owned(), None)],
            None,
            false,
            ChatSamplingSettings::default(),
        )
        .await
    }

    pub async fn complete_with_model(
        &self,
        messages: &[ChatMessage],
        model: Option<&str>,
        enable_thinking: bool,
        sampling: ChatSamplingSettings,
    ) -> Result<String, UpstreamError> {
        let response = self
            .client
            .post(self.completions_endpoint.clone())
            .json(&ChatCompletionRequest {
                model: model.unwrap_or(&self.model),
                messages,
                cache_prompt: true,
                stream: false,
                chat_template_kwargs: ChatTemplateKwargs { enable_thinking },
                temperature: sampling.temperature,
                top_p: sampling.top_p,
                top_k: sampling.top_k,
                repeat_penalty: sampling.repeat_penalty,
            })
            .send()
            .await
            .map_err(UpstreamError::Communication)?;

        let status = response.status();
        if !status.is_success() {
            return Err(UpstreamError::HttpStatus(status));
        }

        let bytes = response
            .bytes()
            .await
            .map_err(UpstreamError::Communication)?;
        let response: ChatCompletionResponse =
            serde_json::from_slice(&bytes).map_err(UpstreamError::InvalidResponse)?;
        let message = response
            .choices
            .into_iter()
            .next()
            .map(|choice| choice.message.content)
            .filter(|message| !message.trim().is_empty())
            .ok_or(UpstreamError::MissingMessage)?;

        Ok(message)
    }

    pub async fn stream_with_model(
        &self,
        messages: &[ChatMessage],
        model: Option<&str>,
        enable_thinking: bool,
        sampling: ChatSamplingSettings,
    ) -> Result<reqwest::Response, UpstreamError> {
        let response = self
            .client
            .post(self.completions_endpoint.clone())
            .json(&ChatCompletionRequest {
                model: model.unwrap_or(&self.model),
                messages,
                cache_prompt: true,
                stream: true,
                chat_template_kwargs: ChatTemplateKwargs { enable_thinking },
                temperature: sampling.temperature,
                top_p: sampling.top_p,
                top_k: sampling.top_k,
                repeat_penalty: sampling.repeat_penalty,
            })
            .send()
            .await
            .map_err(UpstreamError::Communication)?;
        if !response.status().is_success() {
            return Err(UpstreamError::HttpStatus(response.status()));
        }
        Ok(response)
    }
}
