use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;
use zip::write::SimpleFileOptions;

use crate::{
    common::{
        config::clean_canonicalize,
        error::{validate_skill_id, AppError, AppResult},
        CryptoService,
    },
    domain::{
        PythonDependencyReport, SkillFileEntry, SkillRecord, SkillValidationIssue,
        SkillValidationReport, SkillVersionEntry,
    },
    service::{python_env, tasks},
    state::AppState,
    storage::config_store::load_python_settings,
};

const MAX_SKILL_ARCHIVE_BYTES: usize = 32 * 1024 * 1024;
const MAX_SKILL_FILES: usize = 400;
const DISALLOWED_EXTENSIONS: &[&str] = &[".exe", ".dll", ".so", ".dylib", ".bat", ".cmd", ".msi"];

#[derive(Debug, Deserialize, Default)]
pub struct SkillFrontmatter {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    compatibility: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubImportRequest {
    pub repo_url: String,
    #[serde(default)]
    pub git_ref: String,
    #[serde(default)]
    pub subdir: String,
    #[serde(default)]
    pub github_token: String,
    /// "overwrite" | "reject"
    #[serde(default = "default_conflict_policy")]
    pub conflict_policy: String,
    #[serde(default)]
    pub visibility: Option<String>,
}

fn default_conflict_policy() -> String {
    "reject".to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct UpstreamDiffPreview {
    pub skill_id: String,
    pub current_commit: String,
    pub upstream_commit: String,
    pub has_changes: bool,
    pub current_skill_md: String,
    pub upstream_skill_md: String,
    pub added_files: Vec<String>,
    pub modified_files: Vec<String>,
    pub removed_files: Vec<String>,
}

pub async fn list_skills(state: &AppState) -> Result<Vec<SkillRecord>> {
    let rows = sqlx::query("SELECT * FROM skills ORDER BY updated_at DESC")
        .fetch_all(&state.storage.pool)
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(map_skill_row(&r)?);
    }
    Ok(out)
}

pub async fn get_skill(state: &AppState, skill_id: &str) -> Result<Option<SkillRecord>> {
    let row = sqlx::query("SELECT * FROM skills WHERE skill_id = ?")
        .bind(skill_id)
        .fetch_optional(&state.storage.pool)
        .await?;
    match row {
        Some(r) => Ok(Some(map_skill_row(&r)?)),
        None => Ok(None),
    }
}

pub async fn list_skill_versions(
    state: &AppState,
    skill_id: &str,
) -> Result<Vec<SkillVersionEntry>> {
    let rows = sqlx::query(
        "SELECT * FROM skill_versions WHERE skill_id = ? ORDER BY created_at DESC LIMIT 50",
    )
    .bind(skill_id)
    .fetch_all(&state.storage.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(SkillVersionEntry {
            id: r.try_get("id")?,
            skill_id: r.try_get("skill_id")?,
            version: r.try_get("version")?,
            source_type: r.try_get("source_type")?,
            upstream_commit: r.try_get("upstream_commit")?,
            content_sha256: r.try_get("content_sha256")?,
            summary: r.try_get("summary")?,
            created_at: r.try_get("created_at")?,
        });
    }
    Ok(out)
}

fn map_skill_row(r: &sqlx::sqlite::SqliteRow) -> Result<SkillRecord> {
    let val_str: String = r.try_get("validation_report_json")?;
    let deps_str: String = r.try_get("deps_report_json")?;
    Ok(SkillRecord {
        skill_id: r.try_get("skill_id")?,
        name: r.try_get("name")?,
        description: r.try_get("description")?,
        version: r.try_get("version")?,
        source_type: r.try_get("source_type")?,
        source_uri: r.try_get("source_uri")?,
        source_branch: r.try_get("source_branch")?,
        source_subdir: r.try_get("source_subdir")?,
        upstream_commit: r.try_get("upstream_commit")?,
        latest_upstream_commit: r.try_get("latest_upstream_commit")?,
        has_upstream_update: r.try_get::<i64, _>("has_upstream_update")? != 0,
        visibility: r.try_get("visibility")?,
        validation_status: r.try_get("validation_status")?,
        validation_report: serde_json::from_str(&val_str).unwrap_or_default(),
        enabled: r.try_get::<i64, _>("enabled")? != 0,
        file_count: r.try_get("file_count")?,
        total_bytes: r.try_get("total_bytes")?,
        content_sha256: r.try_get("content_sha256")?,
        has_python_scripts: r.try_get::<i64, _>("has_python_scripts")? != 0,
        env_strategy: r.try_get("env_strategy")?,
        deps_status: r.try_get("deps_status")?,
        deps_report: serde_json::from_str(&deps_str).unwrap_or_default(),
        created_at: r.try_get("created_at")?,
        updated_at: r.try_get("updated_at")?,
    })
}

/// Validates a skill directory against the Agent Skills open specification (`SKILL.md` + YAML frontmatter + resource tree).
pub fn validate_skill_directory(
    skill_dir: &Path,
    expected_dir_name: Option<&str>,
) -> Result<(SkillFrontmatter, SkillValidationReport, i64, i64, String)> {
    let mut issues = Vec::new();
    let skill_md_path = skill_dir.join("SKILL.md");

    if !skill_md_path.is_file() {
        issues.push(SkillValidationIssue {
            severity: "error".to_string(),
            code: "MISSING_SKILL_MD".to_string(),
            message: "缺少标准入口文件 `SKILL.md`（Agent Skills 开放规范必选文件）".to_string(),
            path: Some("SKILL.md".to_string()),
        });
        let report = SkillValidationReport {
            valid: false,
            spec_version: "agentskills.io/v1".to_string(),
            issues,
            checked_at: Utc::now().to_rfc3339(),
            ..Default::default()
        };
        return Ok((SkillFrontmatter::default(), report, 0, 0, String::new()));
    }

    let raw_md = std::fs::read_to_string(&skill_md_path)?;
    let (fm, body) = parse_yaml_frontmatter(&raw_md, &mut issues);

    if fm.name.trim().is_empty() {
        issues.push(SkillValidationIssue {
            severity: "error".to_string(),
            code: "MISSING_FRONTMATTER_NAME".to_string(),
            message: "`SKILL.md` YAML Frontmatter 缺少必填字段 `name`".to_string(),
            path: Some("SKILL.md".to_string()),
        });
    } else if validate_skill_id(&fm.name).is_err() {
        issues.push(SkillValidationIssue {
            severity: "error".to_string(),
            code: "INVALID_SKILL_NAME".to_string(),
            message: format!(
                "`name: {}` 不符合 Agent Skills 规范（仅限小写字母、数字、短横线与下划线，1~64 字符）",
                fm.name
            ),
            path: Some("SKILL.md".to_string()),
        });
    }

    if let Some(dir_name) = expected_dir_name {
        if !fm.name.trim().is_empty() && dir_name != fm.name.trim() {
            issues.push(SkillValidationIssue {
                severity: "warning".to_string(),
                code: "DIR_NAME_MISMATCH".to_string(),
                message: format!(
                    "技能源目录名 `{dir_name}` 与 Frontmatter `name: {}` 不一致，导入后将规范化为 `{}`",
                    fm.name.trim(),
                    fm.name.trim()
                ),
                path: Some("SKILL.md".to_string()),
            });
        }
    }

    if fm.description.trim().is_empty() {
        issues.push(SkillValidationIssue {
            severity: "error".to_string(),
            code: "MISSING_FRONTMATTER_DESCRIPTION".to_string(),
            message: "`SKILL.md` YAML Frontmatter 缺少必填字段 `description`".to_string(),
            path: Some("SKILL.md".to_string()),
        });
    }

    if body.trim().is_empty() {
        issues.push(SkillValidationIssue {
            severity: "warning".to_string(),
            code: "EMPTY_INSTRUCTIONS_BODY".to_string(),
            message: "`SKILL.md` Markdown 指令正文为空".to_string(),
            path: Some("SKILL.md".to_string()),
        });
    }

    let mut file_count: i64 = 0;
    let mut total_bytes: i64 = 0;
    let mut python_scripts = Vec::new();
    let mut file_digests = Vec::new();

    for entry in walkdir::WalkDir::new(skill_dir).follow_links(false) {
        let entry = entry?;
        if entry.path_is_symlink() {
            issues.push(SkillValidationIssue {
                severity: "error".to_string(),
                code: "SYMLINK_FORBIDDEN".to_string(),
                message: "技能包内不允许包含符号链接".to_string(),
                path: Some(entry.path().to_string_lossy().to_string()),
            });
            continue;
        }
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(skill_dir)?
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".git/") {
                continue;
            }
            file_count += 1;
            let bytes = std::fs::read(entry.path())?;
            total_bytes += bytes.len() as i64;

            let lower = rel.to_ascii_lowercase();
            if DISALLOWED_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
                issues.push(SkillValidationIssue {
                    severity: "error".to_string(),
                    code: "DISALLOWED_BINARY_TYPE".to_string(),
                    message: format!("技能包包含不允许的可执行二进制文件 `{rel}`"),
                    path: Some(rel.clone()),
                });
            }
            if lower.ends_with(".sh") || lower.ends_with(".js") || lower.ends_with(".ts") {
                issues.push(SkillValidationIssue {
                    severity: "info".to_string(),
                    code: "NON_PYTHON_SCRIPT_STORED_ONLY".to_string(),
                    message: format!(
                        "`{rel}` 将作为静态技能资源保留分发；网关运行环境本期仅执行 Python 3 脚本"
                    ),
                    path: Some(rel.clone()),
                });
            }
            if lower.ends_with(".py") {
                python_scripts.push(rel.clone());
            }
            file_digests.push(format!("{rel}:{}", CryptoService::sha256_hex(&bytes)));
        }
    }

    file_digests.sort();
    let content_sha256 = CryptoService::sha256_hex(file_digests.join("\n").as_bytes());
    let has_error = issues.iter().any(|i| i.severity == "error");

    let report = SkillValidationReport {
        valid: !has_error,
        spec_version: "agentskills.io/v1".to_string(),
        frontmatter_name: fm.name.trim().to_string(),
        frontmatter_description: fm.description.trim().to_string(),
        license: fm.license.clone(),
        compatibility: fm.compatibility.clone(),
        has_scripts_dir: skill_dir.join("scripts").is_dir(),
        has_references_dir: skill_dir.join("references").is_dir(),
        has_assets_dir: skill_dir.join("assets").is_dir(),
        python_scripts,
        issues,
        checked_at: Utc::now().to_rfc3339(),
    };

    Ok((fm, report, file_count, total_bytes, content_sha256))
}

fn parse_yaml_frontmatter(
    raw_md: &str,
    issues: &mut Vec<SkillValidationIssue>,
) -> (SkillFrontmatter, String) {
    let normalized = raw_md.replace("\r\n", "\n");
    let Some(rest) = normalized.strip_prefix("---\n") else {
        issues.push(SkillValidationIssue {
            severity: "error".to_string(),
            code: "MISSING_YAML_FRONTMATTER".to_string(),
            message: "`SKILL.md` 顶部必须以 `---` 开始的 YAML Frontmatter 声明 `name` 与 `description`".to_string(),
            path: Some("SKILL.md".to_string()),
        });
        return (SkillFrontmatter::default(), normalized);
    };

    let Some(end_idx) = rest.find("\n---") else {
        issues.push(SkillValidationIssue {
            severity: "error".to_string(),
            code: "UNCLOSED_YAML_FRONTMATTER".to_string(),
            message: "`SKILL.md` YAML Frontmatter 未找到闭合的 `---` 分隔线".to_string(),
            path: Some("SKILL.md".to_string()),
        });
        return (SkillFrontmatter::default(), String::new());
    };

    let yaml_str = &rest[..end_idx];
    let after = &rest[end_idx + 4..];
    let body = after.strip_prefix('\n').unwrap_or(after).to_string();

    match serde_yaml::from_str::<SkillFrontmatter>(yaml_str) {
        Ok(fm) => (fm, body),
        Err(e) => {
            issues.push(SkillValidationIssue {
                severity: "error".to_string(),
                code: "INVALID_YAML_FRONTMATTER".to_string(),
                message: format!("解析 YAML Frontmatter 失败: {e}"),
                path: Some("SKILL.md".to_string()),
            });
            (SkillFrontmatter::default(), body)
        }
    }
}

fn sanitize_relative_path(raw: &str) -> AppResult<PathBuf> {
    let cleaned = raw.trim().trim_start_matches('/').replace('\\', "/");
    if cleaned.is_empty() {
        return Err(AppError::BadRequest("文件路径不能为空".to_string()));
    }
    let p = Path::new(&cleaned);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s == ".git" {
                    continue;
                }
                out.push(seg);
            }
            Component::CurDir => {}
            _ => {
                return Err(AppError::BadRequest(format!(
                    "拒绝不安全路径 `{raw}`：检测到路径穿越或非法前缀"
                )));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(AppError::BadRequest("有效文件路径为空".to_string()));
    }
    Ok(out)
}

/// Imports a batch of uploaded relative files (representing either a single skill folder,
/// a multi-skill folder upload via browser directory picker, or a single `SKILL.md` file).
pub async fn import_uploaded_files(
    state: &AppState,
    files: Vec<(String, Vec<u8>)>,
    source_type: &str,
    source_label: &str,
    conflict_policy: &str,
    visibility: &str,
) -> AppResult<Vec<SkillRecord>> {
    if files.is_empty() {
        return Err(AppError::BadRequest("未接收到任何上传文件".to_string()));
    }
    if files.len() > MAX_SKILL_FILES {
        return Err(AppError::BadRequest(format!(
            "单次上传文件数量超过上限 ({MAX_SKILL_FILES})"
        )));
    }

    let stage_root = state
        .config
        .tmp_dir()
        .join(format!("import_files_{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&stage_root)
        .await
        .map_err(|e| AppError::Internal(e.into()))?;

    // Single SKILL.md upload support: wrap into its own clean directory
    if files.len() == 1 && files[0].0.trim().ends_with("SKILL.md") && !files[0].0.contains('/') {
        tokio::fs::write(stage_root.join("SKILL.md"), &files[0].1)
            .await
            .map_err(|e| AppError::Internal(e.into()))?;
    } else {
        for (rel_raw, data) in &files {
            if data.len() > MAX_SKILL_ARCHIVE_BYTES {
                let _ = tokio::fs::remove_dir_all(&stage_root).await;
                return Err(AppError::BadRequest("单个文件体积超过 32MB 限制".to_string()));
            }
            let rel = sanitize_relative_path(rel_raw)?;
            let full = stage_root.join(&rel);
            if let Some(parent) = full.parent() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|e| AppError::Internal(e.into()))?;
            }
            tokio::fs::write(&full, data)
                .await
                .map_err(|e| AppError::Internal(e.into()))?;
        }
    }

    let res = finalize_staged_skills(
        state,
        &stage_root,
        source_type,
        source_label,
        "",
        "",
        "",
        "",
        conflict_policy,
        visibility,
    )
    .await;

    let _ = tokio::fs::remove_dir_all(&stage_root).await;
    res
}

/// Imports a `.zip` archive with strict zip-slip, symlink, disallowed binary, and size checks.
pub async fn import_zip_archive(
    state: &AppState,
    zip_bytes: &[u8],
    archive_name: &str,
    conflict_policy: &str,
    visibility: &str,
) -> AppResult<Vec<SkillRecord>> {
    if zip_bytes.is_empty() || zip_bytes.len() > MAX_SKILL_ARCHIVE_BYTES {
        return Err(AppError::BadRequest(
            "ZIP 归档大小须在 1B ~ 32MB 之间".to_string(),
        ));
    }

    let stage_root = state
        .config
        .tmp_dir()
        .join(format!("import_zip_{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&stage_root)
        .await
        .map_err(|e| AppError::Internal(e.into()))?;

    let extract_res = extract_zip_safely(zip_bytes, &stage_root);
    if let Err(e) = extract_res {
        let _ = tokio::fs::remove_dir_all(&stage_root).await;
        return Err(e);
    }

    let res = finalize_staged_skills(
        state,
        &stage_root,
        "local_file",
        archive_name,
        "",
        "",
        "",
        "",
        conflict_policy,
        visibility,
    )
    .await;

    let _ = tokio::fs::remove_dir_all(&stage_root).await;
    res
}

/// Imports one or multiple skills from a server-accessible local directory path.
pub async fn import_server_local_dir(
    state: &AppState,
    local_path: &str,
    conflict_policy: &str,
    visibility: &str,
) -> AppResult<Vec<SkillRecord>> {
    let p = Path::new(local_path.trim());
    if !p.is_dir() {
        return Err(AppError::NotFound(format!(
            "本地目录 `{local_path}` 不存在或不可访问"
        )));
    }
    finalize_staged_skills(
        state,
        p,
        "local_dir",
        local_path.trim(),
        "",
        "",
        "",
        "",
        conflict_policy,
        visibility,
    )
    .await
}

pub fn extract_zip_safely(zip_bytes: &[u8], dest_root: &Path) -> AppResult<()> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| AppError::BadRequest(format!("无效的 ZIP 归档文件: {e}")))?;

    if archive.len() > MAX_SKILL_FILES {
        return Err(AppError::BadRequest(format!(
            "归档内条目数量超过安全上限 ({MAX_SKILL_FILES})"
        )));
    }

    let mut total_unpacked: usize = 0;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::BadRequest(format!("读取归档条目失败: {e}")))?;

        if entry.is_symlink() {
            return Err(AppError::BadRequest(format!(
                "安全拦截：归档包含符号链接条目 `{}`",
                entry.name()
            )));
        }

        let raw_name = entry.name().to_string();
        if entry.is_dir() {
            continue;
        }
        let rel = sanitize_relative_path(&raw_name)?;
        let out_path = dest_root.join(&rel);

        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::Internal(anyhow!("创建目录失败: {e}")))?;
        }

        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| AppError::BadRequest(format!("解压条目 `{raw_name}` 失败: {e}")))?;

        total_unpacked += buf.len();
        if total_unpacked > MAX_SKILL_ARCHIVE_BYTES {
            return Err(AppError::BadRequest(
                "解压后总大小超过 32MB 安全阈值（防止压缩炸弹）".to_string(),
            ));
        }

        std::fs::write(&out_path, &buf)
            .map_err(|e| AppError::Internal(anyhow!("写入解压文件失败: {e}")))?;
    }
    Ok(())
}

/// Discovers every directory containing `SKILL.md` inside `stage_root`, validates it,
/// checks conflict policy, copies into `data/skills/{skill_id}`, and triggers dependency analysis.
#[allow(clippy::too_many_arguments)]
async fn finalize_staged_skills(
    state: &AppState,
    stage_root: &Path,
    source_type: &str,
    source_uri: &str,
    source_branch: &str,
    source_subdir: &str,
    upstream_commit: &str,
    git_token_enc: &str,
    conflict_policy: &str,
    visibility: &str,
) -> AppResult<Vec<SkillRecord>> {
    let candidate_dirs = discover_skill_dirs(stage_root)?;
    if candidate_dirs.is_empty() {
        return Err(AppError::BadRequest(
            "未在上传内容中识别到任何包含 `SKILL.md` 的标准 Agent Skills 目录".to_string(),
        ));
    }

    let vis = match visibility {
        "public" | "authorized" | "private" => visibility,
        _ => "public",
    };

    let py_settings = load_python_settings(&state.storage).await;
    let mut imported = Vec::with_capacity(candidate_dirs.len());

    for dir in candidate_dirs {
        let dir_hint = dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|n| !n.starts_with("import_"));
        let (fm, val_report, file_count, total_bytes, content_sha256) =
            validate_skill_directory(&dir, dir_hint).map_err(AppError::Internal)?;

        if !val_report.valid {
            let errs: Vec<String> = val_report
                .issues
                .iter()
                .filter(|i| i.severity == "error")
                .map(|i| format!("[{}] {}", i.code, i.message))
                .collect();
            return Err(AppError::BadRequest(format!(
                "Agent Skills 规范校验未通过：{}",
                errs.join("；")
            )));
        }

        let skill_id = validate_skill_id(&fm.name)?;
        let existing = get_skill(state, &skill_id)
            .await
            .map_err(AppError::Internal)?;

        if existing.is_some() && conflict_policy != "overwrite" {
            return Err(AppError::Conflict(format!(
                "同名技能 `{skill_id}` 已存在。如需覆盖更新，请选择「覆盖更新现有同名技能」策略"
            )));
        }

        let version = fm
            .version
            .clone()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| {
                if let Some(ref prev) = existing {
                    bump_patch_version(&prev.version)
                } else {
                    "0.1.0".to_string()
                }
            });

        let dest_dir = state.config.skills_dir().join(&skill_id);
        if dest_dir.exists() {
            tokio::fs::remove_dir_all(&dest_dir)
                .await
                .map_err(|e| AppError::Internal(e.into()))?;
        }
        copy_dir_clean(&dir, &dest_dir).map_err(AppError::Internal)?;

        let env_strategy = existing
            .as_ref()
            .map(|e| e.env_strategy.clone())
            .unwrap_or_else(|| "inherit".to_string());

        let deps_report = python_env::analyze_skill_dependencies(
            state,
            &skill_id,
            &version,
            &dest_dir,
            &env_strategy,
        )
        .await
        .unwrap_or_else(|e| PythonDependencyReport {
            has_python_scripts: !val_report.python_scripts.is_empty(),
            script_files: val_report.python_scripts.clone(),
            recommendation_reason: format!("静态依赖分析降级: {e}"),
            analyzed_at: Utc::now().to_rfc3339(),
            ..Default::default()
        });

        let deps_status = if !deps_report.has_python_scripts {
            "not_applicable"
        } else if deps_report.conflict_count > 0 {
            "conflict"
        } else if deps_report.missing_count > 0 {
            "missing"
        } else {
            "satisfied"
        };

        let val_status = if !val_report.valid {
            "invalid"
        } else if val_report.issues.iter().any(|i| i.severity == "warning") {
            "warning"
        } else {
            "valid"
        };

        let now = Utc::now().to_rfc3339();
        let subdir_recorded = if !source_subdir.is_empty() {
            source_subdir.to_string()
        } else {
            dir.strip_prefix(stage_root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default()
        };

        sqlx::query(
            "INSERT INTO skills (
                skill_id, name, description, version, source_type, source_uri,
                source_branch, source_subdir, git_token_encrypted, upstream_commit,
                latest_upstream_commit, has_upstream_update, visibility, validation_status,
                validation_report_json, enabled, file_count, total_bytes, content_sha256,
                has_python_scripts, env_strategy, deps_status, deps_report_json, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, 1, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(skill_id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                version = excluded.version,
                source_type = excluded.source_type,
                source_uri = excluded.source_uri,
                source_branch = excluded.source_branch,
                source_subdir = excluded.source_subdir,
                git_token_encrypted = CASE WHEN excluded.git_token_encrypted != '' THEN excluded.git_token_encrypted ELSE skills.git_token_encrypted END,
                upstream_commit = excluded.upstream_commit,
                latest_upstream_commit = excluded.latest_upstream_commit,
                has_upstream_update = 0,
                visibility = excluded.visibility,
                validation_status = excluded.validation_status,
                validation_report_json = excluded.validation_report_json,
                file_count = excluded.file_count,
                total_bytes = excluded.total_bytes,
                content_sha256 = excluded.content_sha256,
                has_python_scripts = excluded.has_python_scripts,
                deps_status = excluded.deps_status,
                deps_report_json = excluded.deps_report_json,
                updated_at = excluded.updated_at",
        )
        .bind(&skill_id)
        .bind(fm.name.trim())
        .bind(fm.description.trim())
        .bind(&version)
        .bind(source_type)
        .bind(source_uri)
        .bind(source_branch)
        .bind(&subdir_recorded)
        .bind(git_token_enc)
        .bind(upstream_commit)
        .bind(upstream_commit)
        .bind(vis)
        .bind(val_status)
        .bind(serde_json::to_string(&val_report).unwrap_or_else(|_| "{}".to_string()))
        .bind(file_count)
        .bind(total_bytes)
        .bind(&content_sha256)
        .bind(i64::from(deps_report.has_python_scripts))
        .bind(&env_strategy)
        .bind(deps_status)
        .bind(serde_json::to_string(&deps_report).unwrap_or_else(|_| "{}".to_string()))
        .bind(&now)
        .bind(&now)
        .execute(&state.storage.pool)
        .await?;

        sqlx::query(
            "INSERT INTO skill_versions (id, skill_id, version, source_type, upstream_commit, content_sha256, summary, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&skill_id)
        .bind(&version)
        .bind(source_type)
        .bind(upstream_commit)
        .bind(&content_sha256)
        .bind(format!("自 {source_type} ({source_uri}) 导入版本 {version}"))
        .bind(&now)
        .execute(&state.storage.pool)
        .await?;

        // Auto-install dependencies ONLY if policy enables it (never executes skill script itself!)
        if py_settings.auto_install_on_import
            && deps_report.has_python_scripts
            && deps_report.missing_count > 0
            && deps_report.conflict_count == 0
        {
            let _ = python_env::spawn_skill_deps_install_task(state, &skill_id, None).await;
        }

        if let Some(rec) = get_skill(state, &skill_id)
            .await
            .map_err(AppError::Internal)?
        {
            imported.push(rec);
        }
    }

    Ok(imported)
}

fn discover_skill_dirs(root: &Path) -> AppResult<Vec<PathBuf>> {
    if root.join("SKILL.md").is_file() {
        return Ok(vec![root.to_path_buf()]);
    }
    let mut found = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .max_depth(5)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() && entry.file_name() == "SKILL.md" {
            if let Some(parent) = entry.path().parent() {
                found.push(parent.to_path_buf());
            }
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

fn copy_dir_clean(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in walkdir::WalkDir::new(src).follow_links(false) {
        let entry = entry?;
        if entry.path_is_symlink() {
            continue;
        }
        let rel = entry.path().strip_prefix(src)?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        if rel
            .components()
            .any(|c| c.as_os_str() == ".git" || c.as_os_str() == "__pycache__")
        {
            continue;
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() {
            if let Some(p) = target.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn bump_patch_version(ver: &str) -> String {
    let parts: Vec<&str> = ver.split('.').collect();
    if parts.len() == 3 {
        if let Ok(p) = parts[2].parse::<u32>() {
            return format!("{}.{}.{}", parts[0], parts[1], p + 1);
        }
    }
    format!("{ver}.1")
}

/// Spawns a tracked background task to fetch and import skills from a GitHub repository (branch/tag/commit/subdir).
pub async fn spawn_github_import_task(
    state: &AppState,
    req: GitHubImportRequest,
) -> AppResult<crate::domain::BackgroundTask> {
    let (owner, repo) = parse_github_owner_repo(&req.repo_url)?;
    let token_enc = if req.github_token.trim().is_empty() {
        String::new()
    } else {
        state
            .storage
            .crypto
            .encrypt_str(req.github_token.trim())
            .map_err(AppError::Internal)?
    };

    let task = tasks::create_task(
        state,
        "github_skill_import",
        &format!("{owner}/{repo}"),
        &format!("GitHub 技能导入 · {owner}/{repo}"),
        "准备拉取 GitHub 仓库并扫描 Agent Skills 目录",
        true,
        true,
        &json!({
            "repo_url": format!("https://github.com/{owner}/{repo}"),
            "git_ref": req.git_ref,
            "subdir": req.subdir,
            "conflict_policy": req.conflict_policy,
            "visibility": req.visibility.clone().unwrap_or_else(|| "public".to_string()),
        }),
    )
    .await
    .map_err(AppError::Internal)?;

    let st = state.clone();
    let tid = task.id.clone();

    tokio::spawn(async move {
        let _ = run_github_import(&st, &owner, &repo, &req, &token_enc, &tid).await;
    });

    Ok(task)
}

async fn run_github_import(
    state: &AppState,
    owner: &str,
    repo: &str,
    req: &GitHubImportRequest,
    token_enc: &str,
    task_id: &str,
) -> Result<()> {
    let token_plain = state.storage.crypto.decrypt_str(token_enc).unwrap_or_default();

    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "resolving_ref",
        "正在查询 GitHub 仓库提交版本与分支信息...",
        Some(15),
        0,
        0,
        &format!("{owner}/{repo}"),
        Some("请求 GitHub REST API 解析目标 Commit SHA"),
    )
    .await?;

    let (resolved_ref, commit_sha) =
        resolve_github_commit(state, owner, repo, req.git_ref.trim(), &token_plain).await?;

    if tasks::is_task_cancelled(state, task_id) {
        return Ok(());
    }

    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "downloading_archive",
        &format!("正在拉取归档包（Commit: {}）...", &commit_sha[..commit_sha.len().min(8)]),
        Some(40),
        0,
        0,
        &commit_sha,
        Some(&format!("已解析固定提交 SHA: {commit_sha} (ref: {resolved_ref})")),
    )
    .await?;

    let zip_bytes = download_github_zipball(state, owner, repo, &commit_sha, &token_plain).await?;

    let stage_root = state
        .config
        .tmp_dir()
        .join(format!("gh_{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&stage_root).await?;

    if let Err(e) = extract_zip_safely(&zip_bytes, &stage_root) {
        let _ = tokio::fs::remove_dir_all(&stage_root).await;
        tasks::finish_task_failed(state, task_id, "GitHub 归档安全解压失败", &e.to_string())
            .await?;
        return Err(anyhow!(e.to_string()));
    }

    // GitHub zipball puts contents inside one top-level `<owner>-<repo>-<sha>/` folder
    let unpacked_root = unwrap_single_top_dir(&stage_root).unwrap_or_else(|| stage_root.clone());
    let scan_target = if req.subdir.trim().is_empty() {
        unpacked_root.clone()
    } else {
        let sub = sanitize_relative_path(req.subdir.trim()).map_err(|e| anyhow!(e.to_string()))?;
        unpacked_root.join(sub)
    };

    if !scan_target.exists() {
        let _ = tokio::fs::remove_dir_all(&stage_root).await;
        let msg = format!("指定的仓库子目录 `{}` 不存在", req.subdir.trim());
        tasks::finish_task_failed(state, task_id, "子目录未找到", &msg).await?;
        return Err(anyhow!(msg));
    }

    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "validating_and_importing",
        "正在执行 Agent Skills 规范校验与 Python 3 静态依赖分析...",
        Some(75),
        0,
        0,
        &format!("{owner}/{repo}"),
        None,
    )
    .await?;

    let canonical_repo = format!("https://github.com/{owner}/{repo}");
    let vis = req.visibility.as_deref().unwrap_or("public");
    let import_res = finalize_staged_skills(
        state,
        &scan_target,
        "github",
        &canonical_repo,
        &resolved_ref,
        req.subdir.trim(),
        &commit_sha,
        token_enc,
        &req.conflict_policy,
        vis,
    )
    .await;

    let _ = tokio::fs::remove_dir_all(&stage_root).await;

    match import_res {
        Ok(records) => {
            let names: Vec<String> = records.iter().map(|r| r.skill_id.clone()).collect();
            tasks::finish_task_succeeded(
                state,
                task_id,
                &format!(
                    "自 `{owner}/{repo}@{}` 成功导入 {} 个技能：{}",
                    &commit_sha[..commit_sha.len().min(7)],
                    records.len(),
                    names.join(", ")
                ),
            )
            .await?;
            Ok(())
        }
        Err(e) => {
            tasks::finish_task_failed(state, task_id, "技能校验或冲突处理未通过", &e.to_string())
                .await?;
            Err(anyhow!(e.to_string()))
        }
    }
}

pub fn parse_github_owner_repo(raw_url: &str) -> AppResult<(String, String)> {
    let trimmed = raw_url.trim().trim_end_matches('/').trim_end_matches(".git");
    let path_part = if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("http://github.com/") {
        rest
    } else if !trimmed.contains("://") && trimmed.split('/').count() == 2 {
        trimmed
    } else {
        return Err(AppError::BadRequest(
            "请输入有效的 GitHub 仓库地址（例如 https://github.com/agentskills/agentskills）"
                .to_string(),
        ));
    };

    let mut segs = path_part.split('/');
    let owner = segs.next().unwrap_or("").trim();
    let repo = segs.next().unwrap_or("").trim();
    if owner.is_empty() || repo.is_empty() {
        return Err(AppError::BadRequest("无法解析 GitHub owner/repo".to_string()));
    }
    Ok((owner.to_string(), repo.to_string()))
}

async fn resolve_github_commit(
    state: &AppState,
    owner: &str,
    repo: &str,
    git_ref: &str,
    token: &str,
) -> Result<(String, String)> {
    let target_ref = if git_ref.is_empty() {
        let repo_api = format!("https://api.github.com/repos/{owner}/{repo}");
        let mut req = state
            .http_client
            .get(&repo_api)
            .header("Accept", "application/vnd.github+json");
        if !token.is_empty() {
            req = req.header("Authorization", format!("Bearer {token}"));
        }
        let resp = req.send().await?;
        if !resp.status().is_success() {
            return Err(anyhow!(
                "访问 GitHub 仓库 `{owner}/{repo}` 失败 (HTTP {})",
                resp.status().as_u16()
            ));
        }
        let val: Value = resp.json().await?;
        val.get("default_branch")
            .and_then(|v| v.as_str())
            .unwrap_or("main")
            .to_string()
    } else {
        git_ref.to_string()
    };

    let commit_api = format!(
        "https://api.github.com/repos/{owner}/{repo}/commits/{}",
        urlencoding::encode(&target_ref)
    );
    let mut req = state
        .http_client
        .get(&commit_api)
        .header("Accept", "application/vnd.github+json");
    if !token.is_empty() {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        return Err(anyhow!(
            "解析 GitHub 分支/Tag/Commit `{target_ref}` 失败 (HTTP {})",
            resp.status().as_u16()
        ));
    }
    let val: Value = resp.json().await?;
    let sha = val
        .get("sha")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("GitHub API 未返回 commit sha"))?
        .to_string();

    Ok((target_ref, sha))
}

async fn download_github_zipball(
    state: &AppState,
    owner: &str,
    repo: &str,
    commit_sha: &str,
    token: &str,
) -> Result<Vec<u8>> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/zipball/{commit_sha}");
    let mut req = state
        .http_client
        .get(&url)
        .header("Accept", "application/vnd.github+json");
    if !token.is_empty() {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        return Err(anyhow!(
            "下载 GitHub 仓库归档失败 (HTTP {})",
            resp.status().as_u16()
        ));
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > MAX_SKILL_ARCHIVE_BYTES {
        return Err(anyhow!("仓库归档体积超过 32MB 限制"));
    }
    Ok(bytes.to_vec())
}

fn unwrap_single_top_dir(root: &Path) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    if entries.len() == 1 && entries[0].is_dir() {
        Some(entries[0].clone())
    } else {
        None
    }
}

/// Checks upstream GitHub commit and generates a file-level & `SKILL.md` diff preview before overwriting.
pub async fn check_github_skill_diff(
    state: &AppState,
    skill_id: &str,
) -> AppResult<UpstreamDiffPreview> {
    let row = sqlx::query(
        "SELECT source_type, source_uri, source_branch, source_subdir, git_token_encrypted, upstream_commit
         FROM skills WHERE skill_id = ?",
    )
    .bind(skill_id)
    .fetch_optional(&state.storage.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;

    let source_type: String = row.try_get("source_type")?;
    if source_type != "github" {
        return Err(AppError::BadRequest(
            "仅 GitHub 来源的技能支持上游变更对比".to_string(),
        ));
    }
    let source_uri: String = row.try_get("source_uri")?;
    let branch: String = row.try_get("source_branch")?;
    let subdir: String = row.try_get("source_subdir")?;
    let token_enc: String = row.try_get("git_token_encrypted")?;
    let current_commit: String = row.try_get("upstream_commit")?;

    let (owner, repo) = parse_github_owner_repo(&source_uri)?;
    let token = state.storage.crypto.decrypt_str(&token_enc).unwrap_or_default();
    let (_, upstream_commit) = resolve_github_commit(state, &owner, &repo, &branch, &token)
        .await
        .map_err(AppError::Internal)?;

    let has_update = !upstream_commit.is_empty() && upstream_commit != current_commit;
    sqlx::query(
        "UPDATE skills SET latest_upstream_commit = ?, has_upstream_update = ?, updated_at = ? WHERE skill_id = ?",
    )
    .bind(&upstream_commit)
    .bind(i64::from(has_update))
    .bind(Utc::now().to_rfc3339())
    .bind(skill_id)
    .execute(&state.storage.pool)
    .await?;

    let local_dir = state.config.skills_dir().join(skill_id);
    let current_skill_md = tokio::fs::read_to_string(local_dir.join("SKILL.md"))
        .await
        .unwrap_or_default();

    if !has_update {
        return Ok(UpstreamDiffPreview {
            skill_id: skill_id.to_string(),
            current_commit,
            upstream_commit,
            has_changes: false,
            current_skill_md: current_skill_md.clone(),
            upstream_skill_md: current_skill_md,
            added_files: Vec::new(),
            modified_files: Vec::new(),
            removed_files: Vec::new(),
        });
    }

    let zip_bytes = download_github_zipball(state, &owner, &repo, &upstream_commit, &token)
        .await
        .map_err(AppError::Internal)?;
    let stage = state
        .config
        .tmp_dir()
        .join(format!("diff_{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&stage)
        .await
        .map_err(|e| AppError::Internal(e.into()))?;
    extract_zip_safely(&zip_bytes, &stage)?;
    let top = unwrap_single_top_dir(&stage).unwrap_or_else(|| stage.clone());
    let remote_dir = if subdir.is_empty() {
        top
    } else {
        top.join(&subdir)
    };

    let upstream_skill_md = tokio::fs::read_to_string(remote_dir.join("SKILL.md"))
        .await
        .unwrap_or_default();

    let local_hashes = collect_dir_hashes(&local_dir);
    let remote_hashes = collect_dir_hashes(&remote_dir);
    let _ = tokio::fs::remove_dir_all(&stage).await;

    let mut added = Vec::new();
    let mut modified = Vec::new();
    let mut removed = Vec::new();

    for (path, r_hash) in &remote_hashes {
        match local_hashes.get(path) {
            None => added.push(path.clone()),
            Some(l_hash) if l_hash != r_hash => modified.push(path.clone()),
            _ => {}
        }
    }
    for path in local_hashes.keys() {
        if !remote_hashes.contains_key(path) {
            removed.push(path.clone());
        }
    }
    added.sort();
    modified.sort();
    removed.sort();

    Ok(UpstreamDiffPreview {
        skill_id: skill_id.to_string(),
        current_commit,
        upstream_commit,
        has_changes: !(added.is_empty() && modified.is_empty() && removed.is_empty()),
        current_skill_md,
        upstream_skill_md,
        added_files: added,
        modified_files: modified,
        removed_files: removed,
    })
}

fn collect_dir_hashes(root: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() {
            if let Ok(rel) = entry.path().strip_prefix(root) {
                let rel_s = rel.to_string_lossy().replace('\\', "/");
                if let Ok(bytes) = std::fs::read(entry.path()) {
                    map.insert(rel_s, CryptoService::sha256_hex(&bytes));
                }
            }
        }
    }
    map
}

pub async fn list_skill_files(state: &AppState, skill_id: &str) -> AppResult<Vec<SkillFileEntry>> {
    let skill_id = validate_skill_id(skill_id)?;
    let root = state.config.skills_dir().join(&skill_id);
    if !root.is_dir() {
        return Err(AppError::NotFound(format!("技能目录 `{skill_id}` 不存在")));
    }
    let mut entries = Vec::new();
    for entry in walkdir::WalkDir::new(&root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let rel = entry
            .path()
            .strip_prefix(&root)
            .map_err(|e| AppError::Internal(e.into()))?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        if entry.file_type().is_dir() {
            entries.push(SkillFileEntry {
                path: rel_s,
                is_dir: true,
                size_bytes: 0,
                sha256: None,
            });
        } else if entry.file_type().is_file() {
            let bytes = std::fs::read(entry.path()).unwrap_or_default();
            entries.push(SkillFileEntry {
                path: rel_s,
                is_dir: false,
                size_bytes: bytes.len() as u64,
                sha256: Some(CryptoService::sha256_hex(&bytes)),
            });
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

pub async fn read_skill_file_content(
    state: &AppState,
    skill_id: &str,
    rel_path: &str,
) -> AppResult<Vec<u8>> {
    let skill_id = validate_skill_id(skill_id)?;
    let safe_rel = sanitize_relative_path(rel_path)?;
    let root = clean_canonicalize(state.config.skills_dir().join(&skill_id))
        .map_err(|_| AppError::NotFound("技能不存在".to_string()))?;
    let target = clean_canonicalize(root.join(&safe_rel))
        .map_err(|_| AppError::NotFound("请求的文件不存在".to_string()))?;
    if !target.starts_with(&root) || !target.is_file() {
        return Err(AppError::Forbidden("文件路径越界".to_string()));
    }
    tokio::fs::read(&target)
        .await
        .map_err(|e| AppError::Internal(e.into()))
}

/// Safely creates or updates a text file inside an existing skill directory (`SKILL.md`, `references/*.md`, etc.),
/// validates Agent Skills frontmatter and directory integrity, and bumps version metadata cleanly.
pub async fn write_skill_file_content(
    state: &AppState,
    skill_id: &str,
    rel_path: &str,
    content: &str,
) -> AppResult<SkillRecord> {
    let skill_id = validate_skill_id(skill_id)?;
    let safe_rel = sanitize_relative_path(rel_path)?;
    let safe_rel_str = safe_rel.to_string_lossy().replace('\\', "/");
    let lower = safe_rel_str.to_ascii_lowercase();
    if DISALLOWED_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
        return Err(AppError::BadRequest(format!(
            "安全限制：不允许写入二进制可执行文件后缀 `{safe_rel_str}`"
        )));
    }

    let root = clean_canonicalize(state.config.skills_dir().join(&skill_id))
        .map_err(|_| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;

    if safe_rel_str == "SKILL.md" {
        let mut issues = Vec::new();
        let (fm, _) = parse_yaml_frontmatter(content, &mut issues);
        let errs: Vec<String> = issues
            .into_iter()
            .filter(|i| i.severity == "error")
            .map(|i| i.message)
            .collect();
        if !errs.is_empty() {
            return Err(AppError::BadRequest(format!(
                "SKILL.md Frontmatter 校验未通过：{}",
                errs.join("；")
            )));
        }
        if fm.name.trim().is_empty() || fm.description.trim().is_empty() {
            return Err(AppError::BadRequest(
                "`SKILL.md` Frontmatter 必须包含非空的 `name` 与 `description`".to_string(),
            ));
        }
    }

    let target = root.join(&safe_rel);
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| AppError::Internal(e.into()))?;
        let canon_parent = clean_canonicalize(parent)
            .map_err(|e| AppError::Internal(e.into()))?;
        if !canon_parent.starts_with(&root) {
            return Err(AppError::Forbidden("文件路径超出当前技能目录边界".to_string()));
        }
    }

    tokio::fs::write(&target, content.as_bytes())
        .await
        .map_err(|e| AppError::Internal(e.into()))?;

    if safe_rel_str == "SKILL.md" {
        let mut issues = Vec::new();
        let (fm, _) = parse_yaml_frontmatter(content, &mut issues);
        let cur = get_skill(state, &skill_id)
            .await
            .map_err(AppError::Internal)?
            .ok_or_else(|| AppError::NotFound(skill_id.clone()))?;
        let next_ver = fm
            .version
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| cur.version.clone());
        let next_desc = if fm.description.trim().is_empty() {
            cur.description
        } else {
            fm.description.trim().to_string()
        };
        sqlx::query("UPDATE skills SET description = ?, version = ?, updated_at = ? WHERE skill_id = ?")
            .bind(&next_desc)
            .bind(next_ver.trim())
            .bind(Utc::now().to_rfc3339())
            .bind(&skill_id)
            .execute(&state.storage.pool)
            .await?;
    }

    let updated = revalidate_skill(state, &skill_id).await?;
    state.broadcast_mcp_notification("notifications/resources/list_changed");
    state.broadcast_mcp_notification("notifications/prompts/list_changed");
    state.broadcast_mcp_notification("notifications/tools/list_changed");
    Ok(updated)
}

/// Packages a single skill into a clean, standard Agent Skills `.zip` archive
/// (preserving `<skill_id>/SKILL.md`, `scripts/`, `references/`, `assets/` with zero internal management secrets).
pub async fn export_skill_zip(state: &AppState, skill_id: &str) -> AppResult<Vec<u8>> {
    let skill_id = validate_skill_id(skill_id)?;
    let root = state.config.skills_dir().join(&skill_id);
    if !root.is_dir() {
        return Err(AppError::NotFound(format!("技能 `{skill_id}` 不存在")));
    }

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);

        for entry in walkdir::WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if entry.file_type().is_file() {
                let rel = entry
                    .path()
                    .strip_prefix(&root)
                    .map_err(|e| AppError::Internal(e.into()))?
                    .to_string_lossy()
                    .replace('\\', "/");
                let archive_path = format!("{skill_id}/{rel}");
                zip.start_file(archive_path, opts)
                    .map_err(|e| AppError::Internal(e.into()))?;
                let bytes = std::fs::read(entry.path()).map_err(|e| AppError::Internal(e.into()))?;
                zip.write_all(&bytes)
                    .map_err(|e| AppError::Internal(e.into()))?;
            }
        }
        zip.finish().map_err(|e| AppError::Internal(e.into()))?;
    }

    Ok(cursor.into_inner())
}

pub async fn revalidate_skill(state: &AppState, skill_id: &str) -> AppResult<SkillRecord> {
    let skill_id = validate_skill_id(skill_id)?;
    let current = get_skill(state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;

    let dir = state.config.skills_dir().join(&skill_id);
    let (_, val_report, file_count, total_bytes, content_sha256) =
        validate_skill_directory(&dir, Some(&skill_id)).map_err(AppError::Internal)?;

    let deps_report = python_env::analyze_skill_dependencies(
        state,
        &skill_id,
        &current.version,
        &dir,
        &current.env_strategy,
    )
    .await
    .map_err(AppError::Internal)?;

    let val_status = if !val_report.valid {
        "invalid"
    } else if val_report.issues.iter().any(|i| i.severity == "warning") {
        "warning"
    } else {
        "valid"
    };

    let deps_status = if !deps_report.has_python_scripts {
        "not_applicable"
    } else if deps_report.conflict_count > 0 {
        "conflict"
    } else if deps_report.missing_count > 0 {
        "missing"
    } else {
        "satisfied"
    };

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE skills
         SET validation_status = ?, validation_report_json = ?, file_count = ?,
             total_bytes = ?, content_sha256 = ?, has_python_scripts = ?,
             deps_status = ?, deps_report_json = ?, updated_at = ?
         WHERE skill_id = ?",
    )
    .bind(val_status)
    .bind(serde_json::to_string(&val_report).unwrap_or_else(|_| "{}".to_string()))
    .bind(file_count)
    .bind(total_bytes)
    .bind(content_sha256)
    .bind(i64::from(deps_report.has_python_scripts))
    .bind(deps_status)
    .bind(serde_json::to_string(&deps_report).unwrap_or_else(|_| "{}".to_string()))
    .bind(now)
    .bind(&skill_id)
    .execute(&state.storage.pool)
    .await?;

    get_skill(state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(skill_id))
}

pub async fn delete_skill(
    state: &AppState,
    skill_id: &str,
    delete_isolated_venv: bool,
) -> AppResult<()> {
    let skill_id = validate_skill_id(skill_id)?;
    let existing = get_skill(state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;

    sqlx::query("DELETE FROM skills WHERE skill_id = ?")
        .bind(&skill_id)
        .execute(&state.storage.pool)
        .await?;

    let dir = state.config.skills_dir().join(&skill_id);
    if dir.exists() {
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
    if delete_isolated_venv {
        let venv = python_env::resolve_skill_venv_dir(state, &skill_id, &existing.version);
        if venv.exists() {
            let _ = tokio::fs::remove_dir_all(&venv).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_frontmatter_parsing_and_path_guard() {
        let md = "---\nname: demo-skill\ndescription: Demo skill desc\n---\n# Body\nHello";
        let mut issues = Vec::new();
        let (fm, body) = parse_yaml_frontmatter(md, &mut issues);
        assert!(issues.is_empty());
        assert_eq!(fm.name, "demo-skill");
        assert_eq!(fm.description, "Demo skill desc");
        assert!(body.contains("# Body"));

        assert!(sanitize_relative_path("../etc/passwd").is_err());
        assert!(sanitize_relative_path("scripts/run.py").is_ok());
    }
}
