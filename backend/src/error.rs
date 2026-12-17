use axum::{Json, http::StatusCode, response::IntoResponse};
use serde::Serialize;

#[derive(Serialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Serialize)]
struct ErrorBody {
    code: &'static str,
    message: &'static str,
}

pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
}

impl ApiError {
    pub fn empty_message() -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "empty_message",
            message: "メッセージを入力してください",
        }
    }

    pub fn invalid_request() -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_request",
            message: "リクエスト形式が不正です",
        }
    }

    pub fn internal(error: impl std::fmt::Display) -> Self {
        tracing::error!(%error, "internal request error");
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal_error",
            message: "内部エラーが発生しました",
        }
    }

    pub fn upstream(error: impl std::fmt::Display) -> Self {
        tracing::error!(%error, "upstream chat request failed");
        Self {
            status: StatusCode::BAD_GATEWAY,
            code: "upstream_error",
            message: "推論サーバーから応答を取得できませんでした",
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        (
            self.status,
            Json(ErrorEnvelope {
                error: ErrorBody {
                    code: self.code,
                    message: self.message,
                },
            }),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::to_bytes, response::IntoResponse};
    use serde_json::{Value, json};

    use super::ApiError;

    #[tokio::test]
    async fn internal_error_hides_details() {
        let response = ApiError::internal("secret path /srv/private").into_response();
        assert_eq!(
            response.status(),
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        );
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("response body");
        let body: Value = serde_json::from_slice(&body).expect("json response");
        assert_eq!(
            body,
            json!({
                "error": {
                    "code": "internal_error",
                    "message": "内部エラーが発生しました"
                }
            })
        );
        assert!(!body.to_string().contains("/srv/private"));
    }
}
