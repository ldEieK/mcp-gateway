pub mod admin;
pub mod mcp;
pub mod skills_public;

use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, HeaderValue, Method},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::{Any, CorsLayer};

use crate::{
    common::{
        error::{constant_time_eq, ApiResponse, AppError, AppResult},
        CryptoService,
    },
    service::audit::{record_audit, verify_api_token},
    state::AppState,
    storage::config_store::load_or_init_admin_auth,
};

pub const ADMIN_SESSION_COOKIE: &str = "mcpgw_admin_session";
pub const ADMIN_SESSION_TTL_SECS: i64 = 7 * 24 * 3600;

pub fn issue_admin_session_token(master_key: &str, password_hash: &str, ttl_secs: i64) -> String {
    let exp = Utc::now().timestamp() + ttl_secs;
    let mut nonce_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = hex::encode(nonce_bytes);
    let pw_fp = &password_hash[..password_hash.len().min(16)];
    let sig = compute_session_sig(master_key, pw_fp, exp, &nonce);
    format!("mcpgs_{exp}_{nonce}_{sig}")
}

fn compute_session_sig(master_key: &str, pw_fp: &str, exp: i64, nonce: &str) -> String {
    CryptoService::sha256_hex(
        format!("mcpgw-admin-session:v1:{master_key}:{pw_fp}:{exp}:{nonce}").as_bytes(),
    )
}

pub fn verify_admin_session_token(state: &AppState, password_hash: &str, token: &str) -> bool {
    let Some(rest) = token.strip_prefix("mcpgs_") else {
        return false;
    };
    let mut parts = rest.splitn(3, '_');
    let (Some(exp_s), Some(nonce), Some(sig)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let Ok(exp) = exp_s.parse::<i64>() else {
        return false;
    };
    let now = Utc::now().timestamp();
    if exp <= now {
        return false;
    }

    let token_digest = CryptoService::sha256_hex(token.as_bytes());
    if state.revoked_sessions.contains_key(&token_digest) {
        return false;
    }

    let pw_fp = &password_hash[..password_hash.len().min(16)];
    let expected = compute_session_sig(&state.config.master_key, pw_fp, exp, nonce);
    constant_time_eq(sig.as_bytes(), expected.as_bytes())
}

pub fn build_session_cookie(token: &str, max_age_secs: i64) -> String {
    format!(
        "{ADMIN_SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}"
    )
}

pub fn extract_admin_credential(headers: &HeaderMap, query: Option<&str>) -> Option<String> {
    if let Some(bearer) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(bearer.to_string());
    }

    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for item in cookie_hdr.split(';') {
            if let Some((k, v)) = item.trim().split_once('=') {
                if k.trim() == ADMIN_SESSION_COOKIE {
                    let val = v.trim();
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }

    if let Some(q) = query {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "token" {
                    let decoded = urlencoding::decode(v).unwrap_or_default().into_owned();
                    if !decoded.trim().is_empty() {
                        return Some(decoded);
                    }
                }
            }
        }
    }

    None
}

async fn check_credential_valid(state: &AppState, cred: &str) -> bool {
    let Ok(auth_rec) = load_or_init_admin_auth(&state.storage, &state.config).await else {
        return false;
    };

    if verify_admin_session_token(state, &auth_rec.password_hash, cred) {
        return true;
    }

    if !state.config.admin_token.is_empty()
        && constant_time_eq(cred.as_bytes(), state.config.admin_token.as_bytes())
    {
        return true;
    }

    verify_api_token(&state.storage, &state.config.admin_token, cred, "admin:*")
        .await
        .is_some()
}

pub fn auth_router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/status", get(auth_status))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/verify", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
}

async fn auth_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    req: Request,
) -> Json<ApiResponse<Value>> {
    let cred = extract_admin_credential(&headers, req.uri().query());
    let authenticated = match cred {
        Some(ref c) => check_credential_valid(&state, c).await,
        None => false,
    };
    let is_default_password = if authenticated {
        load_or_init_admin_auth(&state.storage, &state.config)
            .await
            .map(|r| r.is_default_password)
            .unwrap_or(false)
    } else {
        false
    };

    ApiResponse::ok(json!({
        "auth_required": true,
        "authenticated": authenticated,
        "is_default_password": is_default_password,
    }))
}

#[derive(Deserialize)]
struct LoginBody {
    #[serde(default)]
    password: String,
    #[serde(default)]
    token: String,
}

async fn auth_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> AppResult<Response> {
    let client_ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("local")
        .to_string();
    let rate_key = format!("login_fail:{client_ip}");
    let now_min = (Utc::now().timestamp() / 60) as u64;
    if let Some(entry) = state.rate_windows.get(&rate_key) {
        let (win, fails) = *entry.value();
        if win == now_min && fails >= 12 {
            return Err(AppError::BadRequest(
                "密码验证失败次数过多，请等待 1 分钟后再试".to_string(),
            ));
        }
    }

    let candidate = if !body.password.trim().is_empty() {
        body.password.trim()
    } else {
        body.token.trim()
    };

    if candidate.is_empty() {
        return Err(AppError::BadRequest("请输入管理员密码".to_string()));
    }

    let auth_rec = load_or_init_admin_auth(&state.storage, &state.config)
        .await
        .map_err(AppError::Internal)?;

    let matched = auth_rec.verify_password(candidate)
        || (!state.config.admin_token.is_empty()
            && constant_time_eq(candidate.as_bytes(), state.config.admin_token.as_bytes()))
        || verify_api_token(
            &state.storage,
            &state.config.admin_token,
            candidate,
            "admin:*",
        )
        .await
        .is_some();

    if !matched {
        let mut entry = state.rate_windows.entry(rate_key).or_insert((now_min, 0));
        if entry.0 != now_min {
            *entry = (now_min, 1);
        } else {
            entry.1 += 1;
        }
        return Err(AppError::Unauthorized("管理员密码错误，请重新输入".to_string()));
    }

    state.rate_windows.remove(&rate_key);

    let session_token = issue_admin_session_token(
        &state.config.master_key,
        &auth_rec.password_hash,
        ADMIN_SESSION_TTL_SECS,
    );
    let cookie = build_session_cookie(&session_token, ADMIN_SESSION_TTL_SECS);

    record_audit(
        &state.storage,
        "admin",
        "admin.auth.login",
        "session",
        &client_ip,
        &json!({ "is_default_password": auth_rec.is_default_password }),
    )
    .await;

    let mut resp = ApiResponse::ok(json!({
        "valid": true,
        "authenticated": true,
        "session_token": session_token,
        "expires_in": ADMIN_SESSION_TTL_SECS,
        "is_default_password": auth_rec.is_default_password,
    }))
    .into_response();

    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    Ok(resp)
}

async fn auth_logout(State(state): State<AppState>, headers: HeaderMap, req: Request) -> Response {
    if let Some(cred) = extract_admin_credential(&headers, req.uri().query()) {
        if cred.starts_with("mcpgs_") {
            let now = Utc::now().timestamp();
            state.revoked_sessions.retain(|_, exp| *exp > now);
            let digest = CryptoService::sha256_hex(cred.as_bytes());
            state
                .revoked_sessions
                .insert(digest, now + ADMIN_SESSION_TTL_SECS);
        }
    }

    let clear_cookie = build_session_cookie("", 0);
    let mut resp = ApiResponse::ok(json!({ "logged_out": true })).into_response();
    if let Ok(hv) = HeaderValue::from_str(&clear_cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

pub async fn require_admin_auth(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    if req.method() == Method::OPTIONS {
        return Ok(next.run(req).await);
    }

    if let Some(cred) = extract_admin_credential(req.headers(), req.uri().query()) {
        if check_credential_valid(&state, &cred).await {
            return Ok(next.run(req).await);
        }
    }

    Err(AppError::Unauthorized(
        "未登录或管理员会话已过期，请输入管理员密码登录".to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{common::AppConfig, storage::config_store::AdminAuthRecord, storage::Storage};

    #[tokio::test]
    async fn admin_password_hash_and_session_lifecycle() {
        let rec = AdminAuthRecord::new_with_password("MyStrongPass#2026", false);
        assert!(rec.verify_password("MyStrongPass#2026"));
        assert!(!rec.verify_password("wrong-pass"));

        let tmp_dir = std::env::temp_dir().join(format!(
            "mcpgw_auth_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let mut cfg = AppConfig::default();
        cfg.data_dir = tmp_dir.clone();
        let crypto = CryptoService::new(&cfg.master_key);
        let storage = Storage::connect_and_init(&cfg, crypto).await.unwrap();
        let state = AppState::new(cfg, storage);

        let tok = issue_admin_session_token(&state.config.master_key, &rec.password_hash, 3600);
        assert!(verify_admin_session_token(&state, &rec.password_hash, &tok));

        // Password change immediately invalidates previous session tokens
        let rotated = AdminAuthRecord::new_with_password("NewPass#2027", false);
        assert!(!verify_admin_session_token(&state, &rotated.password_hash, &tok));

        // Explicit logout revokes an otherwise unexpired token
        let tok2 = issue_admin_session_token(&state.config.master_key, &rotated.password_hash, 3600);
        assert!(verify_admin_session_token(&state, &rotated.password_hash, &tok2));
        state.revoked_sessions.insert(
            CryptoService::sha256_hex(tok2.as_bytes()),
            Utc::now().timestamp() + 3600,
        );
        assert!(!verify_admin_session_token(&state, &rotated.password_hash, &tok2));

        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    }
}
