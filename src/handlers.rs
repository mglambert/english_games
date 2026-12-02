use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::assets;
use crate::models::{ApiError, CheckRequest, CreateSessionRequest, RestartRequest};
use crate::parser::{parse_and_validate, render_sample, FileFormat, ParseError};
use crate::state::{SessionStore, StoreError};

const MAX_UPLOAD_BYTES: usize = 2 * 1024 * 1024; // 2 MiB

pub fn build_router(store: SessionStore) -> Router {
    Router::new()
        .route("/", get(assets::index_html))
        .route("/styles.css", get(assets::styles_css))
        .route("/app.js", get(assets::app_js))
        .route("/api/sessions", post(create_session))
        .route("/api/sessions/{id}/check", post(check_answer))
        .route("/api/sessions/{id}/restart", post(restart_session))
        .route("/api/templates/{format}", get(download_template))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .with_state(store)
}

async fn create_session(
    State(store): State<SessionStore>,
    Json(req): Json<CreateSessionRequest>,
) -> Response {
    match parse_and_validate(&req.filename, &req.content) {
        Ok(pack) => {
            let session = store.create(pack, req.shuffle_exercises);
            (StatusCode::OK, Json(session)).into_response()
        }
        Err(ParseError::UnsupportedFormat(msg)) => {
            (StatusCode::BAD_REQUEST, Json(ApiError::single(msg))).into_response()
        }
        Err(ParseError::Syntax { format, message }) => (
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                error: format!("Error de sintaxis al leer el archivo {}.", format.extension().to_uppercase()),
                details: vec![message],
            }),
        )
            .into_response(),
        Err(ParseError::Validation(details)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(ApiError::validation(details)),
        )
            .into_response(),
    }
}

async fn check_answer(
    State(store): State<SessionStore>,
    Path(id): Path<String>,
    Json(req): Json<CheckRequest>,
) -> Response {
    match store.check(&id, req.exercise_index, &req.answer) {
        Ok(result) => (StatusCode::OK, Json(result)).into_response(),
        Err(StoreError::NotFound) => (
            StatusCode::NOT_FOUND,
            Json(ApiError::single(
                "La sesión expiró o no existe. Vuelve a cargar el archivo.",
            )),
        )
            .into_response(),
        Err(StoreError::BadRequest(msg)) => {
            (StatusCode::BAD_REQUEST, Json(ApiError::single(msg))).into_response()
        }
    }
}

async fn restart_session(
    State(store): State<SessionStore>,
    Path(id): Path<String>,
    Json(req): Json<RestartRequest>,
) -> Response {
    match store.restart(&id, req.mode, req.shuffle_exercises) {
        Ok(session) => (StatusCode::OK, Json(session)).into_response(),
        Err(StoreError::NotFound) => (
            StatusCode::NOT_FOUND,
            Json(ApiError::single(
                "La sesión expiró o no existe. Vuelve a cargar el archivo.",
            )),
        )
            .into_response(),
        Err(StoreError::BadRequest(msg)) => {
            (StatusCode::BAD_REQUEST, Json(ApiError::single(msg))).into_response()
        }
    }
}

async fn download_template(Path(format_str): Path<String>) -> Response {
    let Some(format) = FileFormat::from_str_param(&format_str) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiError::single(
                "Formato no soportado. Usa json, toml o yaml.",
            )),
        )
            .into_response();
    };

    match render_sample(format) {
        Ok(body) => {
            let disposition = format!(
                "attachment; filename=\"sample_exercises.{}\"",
                format.extension()
            );
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, format.content_type()),
                    (header::CONTENT_DISPOSITION, disposition.as_str()),
                ],
                body,
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError::single(format!(
                "No se pudo generar la plantilla: {err}"
            ))),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn full_http_session_lifecycle() {
        let app = build_router(SessionStore::new());

        // 1. Download YAML template
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/templates/yaml")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let yaml_bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let yaml_str = String::from_utf8(yaml_bytes.to_vec()).unwrap();

        // 2. Create session from downloaded YAML
        let create_body = serde_json::json!({
            "filename": "sample.yaml",
            "content": yaml_str,
            "shuffle_exercises": false
        });
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/sessions")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(create_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let session_json: Value = serde_json::from_slice(
            &resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        let session_id = session_json["session_id"].as_str().unwrap();
        assert_eq!(session_json["total"], 5);

        // 3. Submit an incorrect answer on exercise 0 (fill_blank)
        let check_body = serde_json::json!({
            "exercise_index": 0,
            "answer": { "type": "fill_blank", "values": ["go", "buy"] }
        });
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/sessions/{session_id}/check"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(check_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let check_json: Value = serde_json::from_slice(
            &resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(check_json["correct"], false);
        assert_eq!(check_json["missed_count"], 1);

        // 4. Restart in 'missed' mode -> should have only 1 exercise
        let restart_body = serde_json::json!({ "mode": "missed" });
        let resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/sessions/{session_id}/restart"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(restart_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let retry_json: Value = serde_json::from_slice(
            &resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(retry_json["total"], 1);
    }

    #[tokio::test]
    async fn embedded_static_assets_are_served() {
        let app = build_router(SessionStore::new());
        for (uri, expected_ct) in [
            ("/", "text/html"),
            ("/styles.css", "text/css"),
            ("/app.js", "application/javascript"),
        ] {
            let resp = app
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK, "failed for {uri}");
            let ct = resp
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap();
            assert!(ct.contains(expected_ct), "{uri} had content-type {ct}");
        }
    }
}
