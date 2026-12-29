use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;

pub const TOOL_NAMESPACE_SEP: &str = "__";

#[derive(Debug, Serialize)]
pub struct ApiResponse<T: Serialize> {
    pub code: i32,
    pub msg: String,
    pub data: T,
}

impl<T: Serialize> ApiResponse<T> {
    pub fn ok(data: T) -> Json<Self> {
        Json(Self {
            code: 0,
            msg: "ok".to_string(),
            data,
        })
    }
}

#[allow(dead_code)]
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("参数错误: {0}")]
    BadRequest(String),
    #[error("冲突: {0}")]
    Conflict(String),
    #[error("未授权: {0}")]
    Unauthorized(String),
    #[error("无权限: {0}")]
    Forbidden(String),
    #[error("资源不存在: {0}")]
    NotFound(String),
    #[error("操作超时: {0}")]
    Timeout(String),
    #[error("数据库错误: {0}")]
    Db(#[from] sqlx::Error),
    #[error("内部错误: {0}")]
    Internal(#[from] anyhow::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, 400),
            AppError::Conflict(_) => (StatusCode::CONFLICT, 409),
            AppError::Unauthorized(_) => (StatusCode::UNAUTHORIZED, 401),
            AppError::Forbidden(_) => (StatusCode::FORBIDDEN, 403),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, 404),
            AppError::Timeout(_) => (StatusCode::REQUEST_TIMEOUT, 408),
            AppError::Db(_) | AppError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, 500),
        };
        (
            status,
            Json(ApiResponse {
                code,
                msg: self.to_string(),
                data: serde_json::Value::Null,
            }),
        )
            .into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// Validates `backend_id`: lowercase ASCII letters, digits, single `_` or `-`, 1..=48 chars.
/// Explicitly forbids consecutive `__` so `{backend_id}__{original_tool_name}` is unambiguous and reversible.
pub fn validate_backend_id(raw: &str) -> AppResult<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 48 {
        return Err(AppError::BadRequest(
            "backend_id 长度须在 1~48 字符之间".to_string(),
        ));
    }
    if s.contains(TOOL_NAMESPACE_SEP) {
        return Err(AppError::BadRequest(
            "backend_id 不能包含双下划线 `__`（保留作网关工具命名空间分隔符）".to_string(),
        ));
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err(AppError::BadRequest(
            "backend_id 必须以小写字母或数字开头".to_string(),
        ));
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(AppError::BadRequest(
            "backend_id 仅允许小写字母、数字、单下划线(_)和短横线(-)".to_string(),
        ));
    }
    Ok(s.to_string())
}

/// Validates Agent Skills slug / ID (`name` in SKILL.md frontmatter: lowercase letters, numbers, hyphens/underscores).
pub fn validate_skill_id(raw: &str) -> AppResult<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 64 {
        return Err(AppError::BadRequest(
            "技能标识长度须在 1~64 字符之间".to_string(),
        ));
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(AppError::BadRequest(
            "技能标识仅允许小写字母、数字、短横线(-)和下划线(_)".to_string(),
        ));
    }
    Ok(s.to_string())
}

/// Normalizes original MCP tool name into client-compatible characters `[A-Za-z0-9_-]`
/// while keeping mapping deterministic.
pub fn normalize_mcp_tool_segment(original: &str) -> String {
    let mut out = String::with_capacity(original.len());
    for ch in original.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "tool".to_string()
    } else {
        out
    }
}

pub fn build_gateway_tool_name(backend_id: &str, original_tool_name: &str) -> String {
    let norm_tool = normalize_mcp_tool_segment(original_tool_name);
    format!("{backend_id}{TOOL_NAMESPACE_SEP}{norm_tool}")
}

pub fn split_gateway_tool_name(gateway_tool_name: &str) -> Option<(&str, &str)> {
    gateway_tool_name.split_once(TOOL_NAMESPACE_SEP)
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backend_id_and_tool_namespace() {
        assert!(validate_backend_id("github").is_ok());
        assert!(validate_backend_id("fs-local_1").is_ok());
        assert!(validate_backend_id("bad__id").is_err());
        assert!(validate_backend_id("Upper").is_err());

        let gw = build_gateway_tool_name("github", "search_repositories");
        assert_eq!(gw, "github__search_repositories");
        assert_eq!(
            split_gateway_tool_name(&gw),
            Some(("github", "search_repositories"))
        );
    }
}
