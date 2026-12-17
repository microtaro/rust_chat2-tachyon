use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    routing::post,
};
use rust_chat_backend::{
    app, config::ChatConfig, model_manager::ModelManager, upstream::OpenAiChatClient,
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, task::JoinHandle};
use tower::ServiceExt;

struct TestUpstream {
    endpoint: String,
    request_body: Arc<Mutex<Option<Value>>>,
    task: JoinHandle<()>,
}

impl Drop for TestUpstream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn spawn_upstream(status: StatusCode, response_body: Value) -> TestUpstream {
    let request_body = Arc::new(Mutex::new(None));
    let captured = Arc::clone(&request_body);
    let upstream = Router::new().route(
        "/v1/chat/completions",
        post(move |Json(body): Json<Value>| {
            let captured = Arc::clone(&captured);
            let response_body = response_body.clone();
            async move {
                *captured.lock().expect("request capture lock") = Some(body);
                (status, Json(response_body))
            }
        }),
    );
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("test upstream listener");
    let address = listener.local_addr().expect("test upstream address");
    let task = tokio::spawn(async move {
        axum::serve(listener, upstream)
            .await
            .expect("test upstream server");
    });

    TestUpstream {
        endpoint: format!("http://{address}"),
        request_body,
        task,
    }
}

fn test_app(endpoint: impl Into<String>) -> Router {
    let endpoint = endpoint.into();
    let client = OpenAiChatClient::new(ChatConfig {
        endpoint: endpoint.clone(),
        model: "test-model".to_owned(),
    })
    .expect("test chat client");
    app(
        client,
        ModelManager::new(
            "/missing/llama-server",
            "/tmp/rust-chat-empty-model-cache",
            endpoint,
        ),
    )
}

async fn send(app: Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.oneshot(request).await.expect("router response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("response body");
    let body = serde_json::from_slice(&bytes).expect("json response");
    (status, body)
}

fn chat_request(body: impl Into<Body>) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/api/chat")
        .header("content-type", "application/json")
        .body(body.into())
        .expect("request")
}

#[tokio::test]
async fn health_returns_ok() {
    let request = Request::builder()
        .uri("/health")
        .body(Body::empty())
        .expect("request");

    let (status, body) = send(test_app("http://127.0.0.1:1"), request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "ok": true }));
}

#[tokio::test]
async fn model_progress_is_available_before_a_load() {
    let request = Request::builder()
        .uri("/api/models/progress")
        .body(Body::empty())
        .expect("request");

    let (status, body) = send(test_app("http://127.0.0.1:1"), request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "loading": false,
            "stages": [],
            "current": null,
            "value": 0.0
        })
    );
}

#[tokio::test]
async fn chat_sends_openai_request_and_returns_assistant_message() {
    let upstream = spawn_upstream(
        StatusCode::OK,
        json!({
            "choices": [{ "message": { "content": "Hello from Gemma" } }]
        }),
    )
    .await;

    let (status, body) = send(
        test_app(&upstream.endpoint),
        chat_request(r#"{"message":"  hello  "}"#),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "message": "Hello from Gemma" }));
    assert_eq!(
        *upstream.request_body.lock().expect("request capture lock"),
        Some(json!({
            "model": "test-model",
            "messages": [{ "role": "user", "content": "hello" }],
            "cache_prompt": true,
            "stream": false,
            "temperature": 1.0,
            "top_p": 0.95,
            "top_k": 64,
            "repeat_penalty": 1.0,
            "chat_template_kwargs": { "enable_thinking": false }
        }))
    );
}

#[tokio::test]
async fn chat_stream_relays_openai_sse() {
    let request_body = Arc::new(Mutex::new(None));
    let captured = Arc::clone(&request_body);
    let upstream_app = Router::new().route(
        "/v1/chat/completions",
        post(move |Json(body): Json<Value>| {
            let captured = Arc::clone(&captured);
            async move {
                *captured.lock().expect("request capture lock") = Some(body);
                (
                    [("content-type", "text/event-stream")],
                    "data: {\"choices\":[{\"delta\":{\"content\":\"こん\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"にちは\"}}]}\n\ndata: [DONE]\n\n",
                )
            }
        }),
    );
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("stream upstream listener");
    let address = listener.local_addr().expect("stream upstream address");
    let task = tokio::spawn(async move {
        axum::serve(listener, upstream_app)
            .await
            .expect("stream upstream server");
    });

    let response = test_app(format!("http://{address}"))
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/chat/stream")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"message":"hello"}"#))
                .expect("stream request"),
        )
        .await
        .expect("stream response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/event-stream")
    );
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("stream body");
    let stream = String::from_utf8_lossy(&bytes);
    assert!(stream.contains("こん"));
    assert!(stream.contains("にちは"));
    assert!(stream.contains("[DONE]"));
    assert_eq!(
        request_body
            .lock()
            .expect("request capture lock")
            .as_ref()
            .and_then(|body| body.get("stream")),
        Some(&json!(true))
    );
    task.abort();
}

#[tokio::test]
async fn chat_forwards_thinking_mode() {
    let upstream = spawn_upstream(
        StatusCode::OK,
        json!({ "choices": [{ "message": { "content": "thinking" } }] }),
    )
    .await;
    let (status, _) = send(
        test_app(&upstream.endpoint),
        chat_request(r#"{"message":"hello","enable_thinking":true}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        upstream
            .request_body
            .lock()
            .expect("request capture lock")
            .as_ref()
            .and_then(|body| body.pointer("/chat_template_kwargs/enable_thinking")),
        Some(&json!(true))
    );
}

#[tokio::test]
async fn chat_forwards_conversation_history() {
    let upstream = spawn_upstream(
        StatusCode::OK,
        json!({ "choices": [{ "message": { "content": "ミクロです" } }] }),
    )
    .await;
    let (status, _) = send(
        test_app(&upstream.endpoint),
        chat_request(
            r#"{
                "message":"名前は？",
                "history":[
                    {"role":"user","content":"名前はミクロ"},
                    {"role":"assistant","content":"覚えました"}
                ]
            }"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        upstream
            .request_body
            .lock()
            .expect("request capture lock")
            .as_ref()
            .and_then(|body| body.get("messages")),
        Some(&json!([
            { "role": "user", "content": "名前はミクロ" },
            { "role": "assistant", "content": "覚えました" },
            { "role": "user", "content": "名前は？" }
        ]))
    );
}

#[tokio::test]
async fn chat_forwards_image_as_openai_typed_content() {
    let upstream = spawn_upstream(
        StatusCode::OK,
        json!({ "choices": [{ "message": { "content": "画像です" } }] }),
    )
    .await;
    let image = "data:image/png;base64,AA==";
    let (status, _) = send(
        test_app(&upstream.endpoint),
        chat_request(json!({ "message": "これは？", "image_data_url": image }).to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        upstream
            .request_body
            .lock()
            .expect("request capture lock")
            .as_ref()
            .and_then(|body| body.get("messages")),
        Some(&json!([{
            "role": "user",
            "content": [
                { "type": "image_url", "image_url": { "url": image } },
                { "type": "text", "text": "これは？" }
            ]
        }]))
    );
}

#[tokio::test]
async fn chat_maps_upstream_http_failure_to_bad_gateway() {
    let upstream = spawn_upstream(
        StatusCode::SERVICE_UNAVAILABLE,
        json!({ "error": "model unavailable" }),
    )
    .await;

    let (status, body) = send(
        test_app(&upstream.endpoint),
        chat_request(r#"{"message":"hello"}"#),
    )
    .await;

    assert_upstream_error(status, body);
}

#[tokio::test]
async fn chat_maps_upstream_communication_failure_to_bad_gateway() {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("temporary listener");
    let address = listener.local_addr().expect("temporary address");
    drop(listener);

    let (status, body) = send(
        test_app(format!("http://{address}")),
        chat_request(r#"{"message":"hello"}"#),
    )
    .await;

    assert_upstream_error(status, body);
}

#[tokio::test]
async fn chat_maps_invalid_upstream_response_to_bad_gateway() {
    let upstream = spawn_upstream(StatusCode::OK, json!({ "choices": [] })).await;

    let (status, body) = send(
        test_app(&upstream.endpoint),
        chat_request(r#"{"message":"hello"}"#),
    )
    .await;

    assert_upstream_error(status, body);
}

fn assert_upstream_error(status: StatusCode, body: Value) {
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(
        body,
        json!({
            "error": {
                "code": "upstream_error",
                "message": "推論サーバーから応答を取得できませんでした"
            }
        })
    );
}

#[tokio::test]
async fn chat_rejects_blank_message() {
    for message in ["", "   ", "\n\t"] {
        let body = serde_json::to_string(&json!({ "message": message })).expect("request json");
        let (status, body) = send(test_app("http://127.0.0.1:1"), chat_request(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body,
            json!({
                "error": {
                    "code": "empty_message",
                    "message": "メッセージを入力してください"
                }
            })
        );
    }
}

#[tokio::test]
async fn chat_hides_json_rejection_details() {
    let (status, body) = send(
        test_app("http://127.0.0.1:1"),
        chat_request(r#"{"message":"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        json!({
            "error": {
                "code": "invalid_request",
                "message": "リクエスト形式が不正です"
            }
        })
    );
}
