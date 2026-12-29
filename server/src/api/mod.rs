pub mod admin;
pub mod mcp;
pub mod skills_public;

use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, Method},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::{Any, CorsLayer};

use crate::{
    common::error::{constant_time_eq, ApiResponse, AppError, AppResult},
    service::audit::verify_api_token,
    state::AppState,
};

pub fn auth_router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/status", get(auth_status))
        .route("/api/auth/verify", post(auth_verify))
}

async fn auth_status(State(state): State<AppState>) -> Json<ApiResponse<Value>> {
    ApiResponse::ok(json!({
        "auth_required": !state.config.admin_token.is_empty()
    }))
}

#[derive(Deserialize)]
struct VerifyBody {
    token: String,
}

async fn auth_verify(
    State(state): State<AppState>,
    Json(body): Json<VerifyBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let raw = body.token.trim();
    if state.config.admin_token.is_empty()
        || constant_time_eq(raw.as_bytes(), state.config.admin_token.as_bytes())
        || verify_api_token(&state.storage, &state.config.admin_token, raw, "admin:*")
            .await
            .is_some()
    {
        Ok(ApiResponse::ok(json!({ "valid": true })))
    } else {
        Err(AppError::Unauthorized("管理端访问口令错误".to_string()))
    }
}

pub async fn require_admin_auth(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    if state.config.admin_token.is_empty() || req.method() == Method::OPTIONS {
        return Ok(next.run(req).await);
    }

    let header_token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));

    let query_token = req.uri().query().and_then(|q| {
        q.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            if k == "token" {
                Some(v)
            } else {
                None
            }
        })
    });

    let provided = header_token.map(|s| s.to_string()).or_else(|| {
        query_token.map(|v| urlencoding::decode(v).unwrap_or_default().into_owned())
    });

    if let Some(t) = provided {
        if constant_time_eq(t.as_bytes(), state.config.admin_token.as_bytes())
            || verify_api_token(&state.storage, &state.config.admin_token, &t, "admin:*")
                .await
                .is_some()
        {
            return Ok(next.run(req).await);
        }
    }

    Err(AppError::Unauthorized(
        "需要提供有效的管理端访问口令 (ADMIN_TOKEN)".to_string(),
    ))
}

pub fn build_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    // Separate management API plane from MCP protocol endpoint & open Agent Skills distribution plane
    let protected_admin = admin::router()
        .layer(DefaultBodyLimit::max(40 * 1024 * 1024))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_admin_auth,
        ));

    Router::new()
        .route(
            "/api/health",
            get(|| async {
                Json(json!({
                    "code": 0,
                    "msg": "ok",
                    "service": "mcp-gateway-server",
                    "version": env!("CARGO_PKG_VERSION")
                }))
            }),
        )
        .merge(auth_router())
        .merge(mcp::router())
        .merge(skills_public::router())
        .merge(protected_admin)
        .layer(cors)
        .with_state(state)
}
