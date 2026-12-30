use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::json;

use crate::{
    common::error::{AppError, AppResult},
    service::{
        audit::verify_api_token,
        skills_center::{export_skill_zip, get_skill, list_skill_files, list_skills, read_skill_file_content},
    },
    state::AppState,
    storage::config_store::load_gateway_settings,
};

async fn resolve_public_base_url(state: &AppState) -> String {
    let gw = load_gateway_settings(&state.storage).await;
    let url = gw.public_base_url.trim().trim_end_matches('/');
    if url.is_empty() {
        state.config.public_base_url.trim_end_matches('/').to_string()
    } else {
        url.to_string()
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/.well-known/agent-skills/index.json", get(public_skills_index))
        .route("/api/public/skills", get(public_skills_index))
        .route("/api/public/skills/:skill_id", get(public_skill_manifest))
        .route("/api/public/skills/:skill_id/SKILL.md", get(public_skill_md))
        .route("/api/public/skills/:skill_id/package.zip", get(public_skill_zip))
        .route("/api/public/skills/:skill_id/files/*path", get(public_skill_file))
}

async fn check_skill_read_permission(
    state: &AppState,
    headers: &HeaderMap,
    skill_id: &str,
    visibility: &str,
) -> AppResult<()> {
    match visibility {
        "public" => Ok(()),
        "authorized" => {
            let bearer = headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
                .unwrap_or("");
            let tok = verify_api_token(
                &state.storage,
                &state.config.admin_token,
                bearer,
                "skills:read",
            )
            .await
            .ok_or_else(|| {
                AppError::Unauthorized(
                    "该技能仅对授权客户端开放，请提供具备 `skills:read` 权限的 Bearer Token"
                        .to_string(),
                )
            })?;

            let allowed = tok
                .allowed_skills
                .iter()
                .any(|s| s == "*" || s == skill_id);
            if !allowed {
                return Err(AppError::Forbidden(format!(
                    "当前凭证未被授予读取技能 `{skill_id}` 的权限"
                )));
            }
            Ok(())
        }
        _ => Err(AppError::NotFound(format!("技能 `{skill_id}` 未对外开放"))),
    }
}

async fn public_skills_index(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or("");
    let auth_tok = verify_api_token(
        &state.storage,
        &state.config.admin_token,
        bearer,
        "skills:read",
    )
    .await;

    let all = list_skills(&state).await.map_err(AppError::Internal)?;
    let base = resolve_public_base_url(&state).await;

    let mut published = Vec::new();
    for sk in all {
        if !sk.enabled || sk.validation_status == "invalid" {
            continue;
        }
        let permitted = match sk.visibility.as_str() {
            "public" => true,
            "authorized" => auth_tok
                .as_ref()
                .map(|t| t.allowed_skills.iter().any(|a| a == "*" || a == &sk.skill_id))
                .unwrap_or(false),
            _ => false,
        };
        if !permitted {
            continue;
        }

        // Strict separation: zero internal management paths, tokens, or GitHub credentials are exposed!
        published.push(json!({
            "name": sk.name,
            "skill_id": sk.skill_id,
            "description": sk.description,
            "version": sk.version,
            "spec": "https://agentskills.io/specification",
            "content_sha256": sk.content_sha256,
            "updated_at": sk.updated_at,
            "visibility": sk.visibility,
            "endpoints": {
                "manifest": format!("{base}/api/public/skills/{}", sk.skill_id),
                "skill_md": format!("{base}/api/public/skills/{}/SKILL.md", sk.skill_id),
                "package_zip": format!("{base}/api/public/skills/{}/package.zip", sk.skill_id),
            }
        }));
    }

    Ok(Json(json!({
        "spec": "agentskills.io/discovery-v1",
        "count": published.len(),
        "skills": published,
    })))
}

async fn public_skill_manifest(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(skill_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let sk = get_skill(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .filter(|s| s.enabled)
        .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在或未启用")))?;

    check_skill_read_permission(&state, &headers, &skill_id, &sk.visibility).await?;
    let files = list_skill_files(&state, &skill_id).await?;
    let base = resolve_public_base_url(&state).await;

    Ok(Json(json!({
        "name": sk.name,
        "description": sk.description,
        "version": sk.version,
        "content_sha256": sk.content_sha256,
        "updated_at": sk.updated_at,
        "package_zip_url": format!("{base}/api/public/skills/{skill_id}/package.zip"),
        "files": files.into_iter().filter(|f| !f.is_dir).map(|f| json!({
            "path": f.path,
            "size_bytes": f.size_bytes,
            "sha256": f.sha256,
            "url": format!("{base}/api/public/skills/{skill_id}/files/{}", f.path),
        })).collect::<Vec<_>>(),
    })))
}

async fn public_skill_md(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(skill_id): Path<String>,
) -> AppResult<Response> {
    let sk = get_skill(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .filter(|s| s.enabled)
        .ok_or_else(|| AppError::NotFound("技能不存在".to_string()))?;

    check_skill_read_permission(&state, &headers, &skill_id, &sk.visibility).await?;
    let bytes = read_skill_file_content(&state, &skill_id, "SKILL.md").await?;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8".to_string()),
            (header::ETAG, format!("\"{}\"", sk.content_sha256)),
        ],
        bytes,
    )
        .into_response())
}

async fn public_skill_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((skill_id, rel_path)): Path<(String, String)>,
) -> AppResult<Response> {
    let sk = get_skill(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .filter(|s| s.enabled)
        .ok_or_else(|| AppError::NotFound("技能不存在".to_string()))?;

    check_skill_read_permission(&state, &headers, &skill_id, &sk.visibility).await?;
    let bytes = read_skill_file_content(&state, &skill_id, &rel_path).await?;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Body::from(bytes),
    )
        .into_response())
}

async fn public_skill_zip(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(skill_id): Path<String>,
) -> AppResult<Response> {
    let sk = get_skill(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .filter(|s| s.enabled)
        .ok_or_else(|| AppError::NotFound("技能不存在".to_string()))?;

    check_skill_read_permission(&state, &headers, &skill_id, &sk.visibility).await?;
    let zip_bytes = export_skill_zip(&state, &skill_id).await?;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{skill_id}-{}.zip\"", sk.version),
            ),
            (header::ETAG, format!("\"{}\"", sk.content_sha256)),
        ],
        Body::from(zip_bytes),
    )
        .into_response())
}
