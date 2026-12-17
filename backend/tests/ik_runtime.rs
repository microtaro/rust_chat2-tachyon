use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use rust_chat_backend::{
    app,
    config::ChatConfig,
    model_manager::{InferenceEngine, ModelManager, ModelRuntimeSettings},
    upstream::OpenAiChatClient,
};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};
use tower::ServiceExt;

#[cfg(unix)]
#[tokio::test]
async fn ik_child_failure_resets_loading_state() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("rust-chat-ik-failure-{}", std::process::id()));
    let snapshot = root.join("models--test--gemma/snapshots/test");
    std::fs::create_dir_all(&snapshot).unwrap();
    std::fs::write(snapshot.join("model.gguf"), b"GGUF").unwrap();
    std::fs::write(snapshot.join("mmproj-F16.gguf"), b"GGUF").unwrap();
    let server = root.join("failed-server");
    std::fs::write(&server, "#!/bin/sh\nexit 23\n").unwrap();
    std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o700)).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let manager = ModelManager::with_engine(server, &root, endpoint, InferenceEngine::IkLlamaCpp);
    assert!(!manager.models().unwrap()[0].supports_vision);
    assert!(
        ModelManager::new("unused", &root, "http://127.0.0.1:1")
            .models()
            .unwrap()[0]
            .supports_vision
    );
    let result = manager
        .load(
            "models--test--gemma/snapshots/test/model.gguf",
            Some(512),
            ModelRuntimeSettings::default(),
        )
        .await;
    assert!(result.unwrap_err().contains("exited during model load"));
    assert!(manager.loaded_model_id().await.is_none());
    assert!(!manager.load_progress().await.loading);
    manager.unload().await.unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

// Opt-in: loads a real, already-downloaded GGUF in a separate process and port.
// IK_SMOKE_RECORD_DIR must be a new output directory to preserve earlier evidence.
#[tokio::test]
#[ignore = "requires built ik_llama.cpp and IK_SMOKE_MODEL relative to the HF cache"]
async fn ik_real_model_http_lifecycle_and_speed() {
    let _ = tracing_subscriber::fmt().with_ansi(false).try_init();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let id = std::env::var("IK_SMOKE_MODEL").expect("IK_SMOKE_MODEL");
    let out = PathBuf::from(std::env::var("IK_SMOKE_RECORD_DIR").expect("IK_SMOKE_RECORD_DIR"));
    std::fs::create_dir(&out).expect("new evidence directory");
    let cache = PathBuf::from(std::env::var("HOME").unwrap()).join(".cache/huggingface/hub");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let manager = ModelManager::with_engine(
        repo.join(".runtime/ik_llama.cpp/build/bin/llama-server"),
        cache,
        &endpoint,
        InferenceEngine::IkLlamaCpp,
    );
    let client = OpenAiChatClient::new(ChatConfig {
        endpoint: endpoint.clone(),
        model: id.clone(),
    })
    .unwrap();
    let app = app(client, manager.clone());
    let n_max = std::env::var("IK_SMOKE_DRAFT_MAX")
        .unwrap_or_else(|_| "3".to_owned())
        .parse::<u16>()
        .unwrap();
    let load = json!({"id": id, "context_size":8192, "threads":8,"reasoning_budget":-1,
        "spec_draft_n_max":n_max,"spec_draft_n_min":0,"spec_draft_p_split":0.1,"spec_draft_p_min":0.0});
    let response = app
        .clone()
        .oneshot(
            Request::post("/api/models/load")
                .header("content-type", "application/json")
                .body(Body::from(load.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    std::fs::write(out.join("load-response.json"), &body).unwrap();
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(
        manager.loaded_model_id().await.as_deref(),
        Some(id.as_str())
    );
    assert_eq!(manager.load_progress().await.value, 1.0);
    let load_body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        load_body["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == id)
            .unwrap()["supports_vision"],
        false
    );
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .unwrap();
    let props: Value = http
        .get(format!("{endpoint}/props"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    std::fs::write(
        out.join("environment.json"),
        serde_json::to_vec_pretty(&json!({"endpoint":endpoint,"load_request":load,"props":props}))
            .unwrap(),
    )
    .unwrap();
    let mut request: Value = serde_json::from_slice(
        &std::fs::read(
            repo.join("evaluation/local-models/results/2026-09-08-speed-baseline/request.json"),
        )
        .unwrap(),
    )
    .unwrap();
    request["model"] = json!(id);
    std::fs::write(
        out.join("request.json"),
        serde_json::to_vec_pretty(&request).unwrap(),
    )
    .unwrap();
    let mut results = vec![];
    for run in 1..=3 {
        let start = Instant::now();
        let mut response = http
            .post(format!("{endpoint}/v1/chat/completions"))
            .json(&request)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let mut raw = Vec::new();
        let mut pending = String::new();
        let mut first_content = None;
        let mut content = String::new();
        let mut timings = Value::Null;
        let mut usage = Value::Null;
        let mut finish = Value::Null;
        let mut done = false;
        // Bytes are buffered until a full SSE line to preserve split UTF-8 sequences.
        let mut line_bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.unwrap() {
            raw.extend_from_slice(&chunk);
            line_bytes.extend_from_slice(&chunk);
            while let Some(end) = line_bytes.iter().position(|b| *b == b'\n') {
                pending.clear();
                pending.push_str(std::str::from_utf8(&line_bytes[..end]).unwrap());
                line_bytes.drain(..=end);
                let Some(data) = pending.strip_prefix("data: ") else {
                    continue;
                };
                if data.trim() == "[DONE]" {
                    done = true;
                    continue;
                }
                let event: Value = serde_json::from_str(data).unwrap();
                assert!(event.get("error").is_none(), "{event}");
                if event.get("timings").is_some() {
                    timings = event["timings"].clone();
                }
                if !event["usage"].is_null() {
                    usage = event["usage"].clone();
                }
                if let Some(text) = event["choices"][0]["delta"]["content"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                {
                    first_content.get_or_insert(start.elapsed().as_secs_f64());
                    content.push_str(text);
                }
                if !event["choices"][0]["finish_reason"].is_null() {
                    finish = event["choices"][0]["finish_reason"].clone();
                }
            }
        }
        let record = json!({"run":run,"first_content_seconds":first_content,"total_seconds":start.elapsed().as_secs_f64(),"timings":timings,"usage":usage,"finish_reason":finish,"content":content,"done":done});
        std::fs::write(out.join(format!("run-{run}.sse")), raw).unwrap();
        println!("{record}");
        results.push(record);
        std::fs::write(
            out.join("results.json"),
            serde_json::to_vec_pretty(&results).unwrap(),
        )
        .unwrap();
        assert!(done && first_content.is_some());
    }
    let response = app
        .clone()
        .oneshot(
            Request::post("/api/chat/stream")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"message":"日本の首都を一語で答えてください。","enable_thinking":false})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    std::fs::write(out.join("app-chat-stream.sse"), &body).unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains("[DONE]") && body.contains("東京"), "{body}");
    let response = app
        .clone()
        .oneshot(
            Request::post("/api/models/unload")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(manager.loaded_model_id().await.is_none());
    assert!(http.get(format!("{endpoint}/health")).send().await.is_err());
    std::fs::write(
        out.join("acceptance.json"),
        b"{\"load\":true,\"stream\":true,\"unload\":true,\"process_stopped\":true}\n",
    )
    .unwrap();
}
