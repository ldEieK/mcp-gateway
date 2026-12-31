use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

use anyhow::anyhow;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use zip::write::SimpleFileOptions;

use crate::{
    common::{
        error::{AppError, AppResult},
        CryptoService,
    },
    domain::{
        BackupFileDigest, BackupManifest, BackupPreviewReport, GatewaySettings,
        PythonRuntimeSettings, SkillPythonLockEntry,
    },
    service::{mcp_gateway, skills_center},
    state::AppState,
    storage::config_store::{
        load_gateway_settings, load_python_settings, save_json_config, KEY_GATEWAY_SETTINGS,
        KEY_PYTHON_SETTINGS,
    },
};

#[derive(Debug, Clone, Deserialize)]
pub struct BackupExportRequest {
    /// "full" | "config_only" | "skills_only" | "selective"
    #[serde(default = "default_export_mode")]
    pub mode: String,
    #[serde(default)]
    pub backend_ids: Vec<String>,
    #[serde(default)]
    pub skill_ids: Vec<String>,
}

fn default_export_mode() -> String {
    "full".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PortableConfigBundle {
    gateway_settings: GatewaySettings,
    python_settings: PythonRuntimeSettings,
    backends: Vec<PortableBackendDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PortableBackendDef {
    backend_id: String,
    display_name: String,
    description: String,
    #[serde(default)]
    usage_hint: String,
    #[serde(default = "default_passthrough_true")]
    passthrough_instructions: bool,
    tags: Vec<String>,
    transport_type: String,
    endpoint_url: String,
    command: String,
    args: Vec<String>,
    protocol_version: String,
    timeout_ms: i64,
    max_retries: i64,
    concurrency_limit: i64,
    enabled: bool,
    /// Never exports plaintext credentials! Marks whether secret rebinding is required after restore.
    requires_auth_secret_rebind: bool,
    requires_env_secret_rebind: bool,
}

fn default_passthrough_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PortableSkillMeta {
    skill_id: String,
    name: String,
    description: String,
    version: String,
    source_type: String,
    source_uri: String,
    source_branch: String,
    source_subdir: String,
    upstream_commit: String,
    visibility: String,
    enabled: bool,
    env_strategy: String,
    requires_git_token_rebind: bool,
}

/// Builds a portable, secret-free `.zip` migration bundle with `manifest.json` and SHA-256 digests.
pub async fn build_backup_bundle(
    state: &AppState,
    req: &BackupExportRequest,
) -> AppResult<(String, Vec<u8>)> {
    let mode = req.mode.as_str();
    let include_configs = matches!(mode, "full" | "config_only" | "selective");
    let include_skills = matches!(mode, "full" | "skills_only" | "selective");

    let all_backends = mcp_gateway::list_backends(state)
        .await
        .map_err(AppError::Internal)?;
    let selected_backends: Vec<_> = if !include_configs {
        Vec::new()
    } else if mode == "selective" && !req.backend_ids.is_empty() {
        let filter: HashSet<&str> = req.backend_ids.iter().map(|s| s.as_str()).collect();
        all_backends
            .into_iter()
            .filter(|b| filter.contains(b.backend_id.as_str()))
            .collect()
    } else if mode == "skills_only" {
        Vec::new()
    } else {
        all_backends
    };

    let all_skills = skills_center::list_skills(state)
        .await
        .map_err(AppError::Internal)?;
    let selected_skills: Vec<_> = if !include_skills {
        Vec::new()
    } else if mode == "selective" && !req.skill_ids.is_empty() {
        let filter: HashSet<&str> = req.skill_ids.iter().map(|s| s.as_str()).collect();
        all_skills
            .into_iter()
            .filter(|s| filter.contains(s.skill_id.as_str()))
            .collect()
    } else if mode == "config_only" {
        Vec::new()
    } else {
        all_skills
    };

    let mut staged_files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut unbound_secret_refs = Vec::new();

    if include_configs && mode != "skills_only" {
        let mut gw = load_gateway_settings(&state.storage).await;
        // Neutralize machine-specific loopback port assumptions only in notes; preserve portable relative config
        gw.public_base_url = gw.public_base_url.trim().to_string();
        let py = load_python_settings(&state.storage).await;

        let mut portable_backends = Vec::new();
        for b in &selected_backends {
            if b.has_auth_header {
                unbound_secret_refs.push(format!("backend:{}:auth_header", b.backend_id));
            }
            if b.has_env_secrets {
                unbound_secret_refs.push(format!("backend:{}:env_vars", b.backend_id));
            }
            portable_backends.push(PortableBackendDef {
                backend_id: b.backend_id.clone(),
                display_name: b.display_name.clone(),
                description: b.description.clone(),
                usage_hint: b.usage_hint.clone(),
                passthrough_instructions: b.passthrough_instructions,
                tags: b.tags.clone(),
                transport_type: b.transport_type.clone(),
                endpoint_url: b.endpoint_url.clone(),
                command: b.command.clone(),
                args: b.args.clone(),
                protocol_version: b.protocol_version.clone(),
                timeout_ms: b.timeout_ms,
                max_retries: b.max_retries,
                concurrency_limit: b.concurrency_limit,
                enabled: b.enabled,
                requires_auth_secret_rebind: b.has_auth_header,
                requires_env_secret_rebind: b.has_env_secrets,
            });
        }

        let cfg_bundle = PortableConfigBundle {
            gateway_settings: gw,
            python_settings: py,
            backends: portable_backends,
        };
        staged_files.push((
            "config/gateway_config.json".to_string(),
            serde_json::to_vec_pretty(&cfg_bundle).map_err(|e| AppError::Internal(e.into()))?,
        ));
    }

    let mut python_locks = Vec::new();
    let mut portable_skills_meta = Vec::new();

    for sk in &selected_skills {
        let token_row = sqlx::query("SELECT git_token_encrypted FROM skills WHERE skill_id = ?")
            .bind(&sk.skill_id)
            .fetch_optional(&state.storage.pool)
            .await?;
        let has_git_token = token_row
            .and_then(|r| r.try_get::<String, _>("git_token_encrypted").ok())
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        if has_git_token {
            unbound_secret_refs.push(format!("skill:{}:github_token", sk.skill_id));
        }

        portable_skills_meta.push(PortableSkillMeta {
            skill_id: sk.skill_id.clone(),
            name: sk.name.clone(),
            description: sk.description.clone(),
            version: sk.version.clone(),
            source_type: sk.source_type.clone(),
            source_uri: sk.source_uri.clone(),
            source_branch: sk.source_branch.clone(),
            source_subdir: sk.source_subdir.clone(),
            upstream_commit: sk.upstream_commit.clone(),
            visibility: sk.visibility.clone(),
            enabled: sk.enabled,
            env_strategy: sk.env_strategy.clone(),
            requires_git_token_rebind: has_git_token,
        });

        if sk.has_python_scripts {
            let reqs: Vec<String> = sk
                .deps_report
                .items
                .iter()
                .map(|i| {
                    if let Some(ref inst) = i.installed_version {
                        format!("{}=={}", i.package_name, inst)
                    } else {
                        format!("{}{}", i.package_name, i.version_spec)
                    }
                })
                .collect();
            python_locks.push(SkillPythonLockEntry {
                skill_id: sk.skill_id.clone(),
                version: sk.version.clone(),
                env_strategy: sk.env_strategy.clone(),
                requirements: reqs,
            });
        }

        let sk_root = state.config.skills_dir().join(&sk.skill_id);
        if sk_root.is_dir() {
            for entry in walkdir::WalkDir::new(&sk_root)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_file() {
                    let rel = entry
                        .path()
                        .strip_prefix(&sk_root)
                        .map_err(|e| AppError::Internal(e.into()))?
                        .to_string_lossy()
                        .replace('\\', "/");
                    let bytes =
                        std::fs::read(entry.path()).map_err(|e| AppError::Internal(e.into()))?;
                    staged_files.push((format!("skills/{}/{rel}", sk.skill_id), bytes));
                }
            }
        }
    }

    if !portable_skills_meta.is_empty() {
        staged_files.push((
            "skills_meta.json".to_string(),
            serde_json::to_vec_pretty(&portable_skills_meta)
                .map_err(|e| AppError::Internal(e.into()))?,
        ));
    }

    let digests: Vec<BackupFileDigest> = staged_files
        .iter()
        .map(|(path, bytes)| BackupFileDigest {
            path: path.clone(),
            size_bytes: bytes.len() as u64,
            sha256: CryptoService::sha256_hex(bytes),
        })
        .collect();

    let manifest = BackupManifest {
        format_version: "mcp-gateway-backup/v1".to_string(),
        exported_at: Utc::now().to_rfc3339(),
        export_mode: req.mode.clone(),
        gateway_version: env!("CARGO_PKG_VERSION").to_string(),
        includes_configs: include_configs && mode != "skills_only",
        backend_ids: selected_backends
            .iter()
            .map(|b| b.backend_id.clone())
            .collect(),
        skill_ids: selected_skills.iter().map(|s| s.skill_id.clone()).collect(),
        unbound_secret_refs,
        python_env_locks: python_locks,
        files: digests,
    };

    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|e| AppError::Internal(e.into()))?;

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);

        zip.start_file("manifest.json", opts)
            .map_err(|e| AppError::Internal(e.into()))?;
        zip.write_all(&manifest_bytes)
            .map_err(|e| AppError::Internal(e.into()))?;

        for (path, data) in &staged_files {
            zip.start_file(path, opts)
                .map_err(|e| AppError::Internal(e.into()))?;
            zip.write_all(data)
                .map_err(|e| AppError::Internal(e.into()))?;
        }
        zip.finish().map_err(|e| AppError::Internal(e.into()))?;
    }

    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    let filename = format!("mcp_gateway_backup_{}_{}.zip", req.mode, ts);
    Ok((filename, cursor.into_inner()))
}

/// Inspects a backup `.zip` bundle before restoring: verifies SHA-256 digests, lists conflicts,
/// and warns about unbound secrets or backend URLs that need review in the target environment.
pub async fn preview_backup_bundle(
    state: &AppState,
    zip_bytes: &[u8],
) -> AppResult<BackupPreviewReport> {
    let (manifest, entries) = read_and_verify_bundle(zip_bytes)?;

    let existing_backends: HashSet<String> = mcp_gateway::list_backends(state)
        .await
        .map_err(AppError::Internal)?
        .into_iter()
        .map(|b| b.backend_id)
        .collect();
    let existing_skills: HashSet<String> = skills_center::list_skills(state)
        .await
        .map_err(AppError::Internal)?
        .into_iter()
        .map(|s| s.skill_id)
        .collect();

    let conflicting_backends: Vec<String> = manifest
        .backend_ids
        .iter()
        .filter(|id| existing_backends.contains(*id))
        .cloned()
        .collect();
    let conflicting_skills: Vec<String> = manifest
        .skill_ids
        .iter()
        .filter(|id| existing_skills.contains(*id))
        .cloned()
        .collect();

    let mut warnings = Vec::new();
    if !manifest.unbound_secret_refs.is_empty() {
        warnings.push(format!(
            "导出包按安全策略未包含明文密钥，恢复后需重新绑定 {} 项凭证：{}",
            manifest.unbound_secret_refs.len(),
            manifest.unbound_secret_refs.join(", ")
        ));
    }
    if !manifest.python_env_locks.is_empty() {
        warnings.push(format!(
            "包含 {} 个 Python 技能依赖清单，恢复后可在「Python 运行环境」按新机器架构一键重建并校验虚拟环境",
            manifest.python_env_locks.len()
        ));
    }
    if entries.contains_key("config/gateway_config.json") {
        warnings.push("如跨机器或容器迁移，恢复后请核对各 MCP 后端连接地址（尤其是 127.0.0.1 本地地址与 stdio 命令路径）".to_string());
    }

    Ok(BackupPreviewReport {
        manifest,
        checksum_verified: true,
        conflicting_backends,
        conflicting_skills,
        warnings,
    })
}

/// Restores configurations and/or skills from a verified backup `.zip` bundle with overwrite control.
pub async fn restore_backup_bundle(
    state: &AppState,
    zip_bytes: &[u8],
    overwrite_conflicts: bool,
) -> AppResult<Value> {
    let (manifest, entries) = read_and_verify_bundle(zip_bytes)?;
    let mut restored_backends = 0usize;
    let mut restored_skills = 0usize;
    let mut skipped_items = Vec::new();

    if let Some(cfg_bytes) = entries.get("config/gateway_config.json") {
        let bundle: PortableConfigBundle = serde_json::from_slice(cfg_bytes)
            .map_err(|e| AppError::BadRequest(format!("解析配置备份失败: {e}")))?;

        save_json_config(
            &state.storage,
            KEY_GATEWAY_SETTINGS,
            "MCP 网关协议与安全配置",
            &bundle.gateway_settings,
        )
        .await
        .map_err(AppError::Internal)?;

        save_json_config(
            &state.storage,
            KEY_PYTHON_SETTINGS,
            "Python 3 技能运行环境策略",
            &bundle.python_settings,
        )
        .await
        .map_err(AppError::Internal)?;

        let now = Utc::now().to_rfc3339();
        for b in bundle.backends {
            let exists: Option<(String,)> =
                sqlx::query_as("SELECT backend_id FROM mcp_backends WHERE backend_id = ?")
                    .bind(&b.backend_id)
                    .fetch_optional(&state.storage.pool)
                    .await?;
            if exists.is_some() && !overwrite_conflicts {
                skipped_items.push(format!("backend:{}", b.backend_id));
                continue;
            }
            sqlx::query(
                "INSERT INTO mcp_backends (
                    backend_id, display_name, description, usage_hint, passthrough_instructions, tags_json, transport_type,
                    endpoint_url, command, args_json, env_encrypted, auth_header_encrypted,
                    protocol_version, timeout_ms, max_retries, concurrency_limit,
                    enabled, health_status, last_error, created_at, updated_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, '', '', ?, ?, ?, ?, ?, 'unknown', ?, ?, ?)
                 ON CONFLICT(backend_id) DO UPDATE SET
                    display_name = excluded.display_name,
                    description = excluded.description,
                    usage_hint = excluded.usage_hint,
                    passthrough_instructions = excluded.passthrough_instructions,
                    tags_json = excluded.tags_json,
                    transport_type = excluded.transport_type,
                    endpoint_url = excluded.endpoint_url,
                    command = excluded.command,
                    args_json = excluded.args_json,
                    protocol_version = excluded.protocol_version,
                    timeout_ms = excluded.timeout_ms,
                    max_retries = excluded.max_retries,
                    concurrency_limit = excluded.concurrency_limit,
                    enabled = excluded.enabled,
                    updated_at = excluded.updated_at",
            )
            .bind(&b.backend_id)
            .bind(&b.display_name)
            .bind(&b.description)
            .bind(&b.usage_hint)
            .bind(i64::from(b.passthrough_instructions))
            .bind(serde_json::to_string(&b.tags).unwrap_or_else(|_| "[]".to_string()))
            .bind(&b.transport_type)
            .bind(&b.endpoint_url)
            .bind(&b.command)
            .bind(serde_json::to_string(&b.args).unwrap_or_else(|_| "[]".to_string()))
            .bind(&b.protocol_version)
            .bind(b.timeout_ms)
            .bind(b.max_retries)
            .bind(b.concurrency_limit)
            .bind(i64::from(b.enabled))
            .bind(if b.requires_auth_secret_rebind || b.requires_env_secret_rebind {
                "迁移恢复完成：请重新绑定该后端密钥并刷新工具清单"
            } else {
                ""
            })
            .bind(&now)
            .bind(&now)
            .execute(&state.storage.pool)
            .await?;
            restored_backends += 1;
        }
    }

    if let Some(meta_bytes) = entries.get("skills_meta.json") {
        let metas: Vec<PortableSkillMeta> = serde_json::from_slice(meta_bytes)
            .map_err(|e| AppError::BadRequest(format!("解析技能元数据失败: {e}")))?;

        for m in metas {
            let exists = skills_center::get_skill(state, &m.skill_id)
                .await
                .map_err(AppError::Internal)?
                .is_some();
            if exists && !overwrite_conflicts {
                skipped_items.push(format!("skill:{}", m.skill_id));
                continue;
            }

            let prefix = format!("skills/{}/", m.skill_id);
            let sk_dir = state.config.skills_dir().join(&m.skill_id);
            if sk_dir.exists() {
                let _ = tokio::fs::remove_dir_all(&sk_dir).await;
            }
            tokio::fs::create_dir_all(&sk_dir)
                .await
                .map_err(|e| AppError::Internal(e.into()))?;

            for (path, bytes) in &entries {
                if let Some(rel) = path.strip_prefix(&prefix) {
                    let out = sk_dir.join(rel);
                    if let Some(parent) = out.parent() {
                        tokio::fs::create_dir_all(parent)
                            .await
                            .map_err(|e| AppError::Internal(e.into()))?;
                    }
                    tokio::fs::write(&out, bytes)
                        .await
                        .map_err(|e| AppError::Internal(e.into()))?;
                }
            }

            let now = Utc::now().to_rfc3339();
            sqlx::query(
                "INSERT INTO skills (
                    skill_id, name, description, version, source_type, source_uri,
                    source_branch, source_subdir, git_token_encrypted, upstream_commit,
                    latest_upstream_commit, has_upstream_update, visibility, validation_status,
                    validation_report_json, enabled, file_count, total_bytes, content_sha256,
                    has_python_scripts, env_strategy, deps_status, deps_report_json, created_at, updated_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, '', ?, ?, 0, ?, 'valid', '{}', ?, 0, 0, '', 0, ?, 'not_applicable', '{}', ?, ?)
                 ON CONFLICT(skill_id) DO UPDATE SET
                    name = excluded.name,
                    description = excluded.description,
                    version = excluded.version,
                    source_type = excluded.source_type,
                    source_uri = excluded.source_uri,
                    source_branch = excluded.source_branch,
                    source_subdir = excluded.source_subdir,
                    upstream_commit = excluded.upstream_commit,
                    visibility = excluded.visibility,
                    enabled = excluded.enabled,
                    env_strategy = excluded.env_strategy,
                    updated_at = excluded.updated_at",
            )
            .bind(&m.skill_id)
            .bind(&m.name)
            .bind(&m.description)
            .bind(&m.version)
            .bind(&m.source_type)
            .bind(&m.source_uri)
            .bind(&m.source_branch)
            .bind(&m.source_subdir)
            .bind(&m.upstream_commit)
            .bind(&m.upstream_commit)
            .bind(&m.visibility)
            .bind(i64::from(m.enabled))
            .bind(&m.env_strategy)
            .bind(&now)
            .bind(&now)
            .execute(&state.storage.pool)
            .await?;

            // Re-run Agent Skills spec validation & target-host Python dependency verification!
            let _ = skills_center::revalidate_skill(state, &m.skill_id).await;
            restored_skills += 1;
        }
    }

    Ok(json!({
        "format_version": manifest.format_version,
        "restored_backends": restored_backends,
        "restored_skills": restored_skills,
        "skipped_items": skipped_items,
        "unbound_secret_refs": manifest.unbound_secret_refs,
    }))
}

fn read_and_verify_bundle(
    zip_bytes: &[u8],
) -> AppResult<(BackupManifest, std::collections::HashMap<String, Vec<u8>>)> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| AppError::BadRequest(format!("无效的备份 ZIP 文件: {e}")))?;

    let mut entries = std::collections::HashMap::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::BadRequest(format!("读取备份条目失败: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name.contains("..") {
            return Err(AppError::BadRequest("备份包包含非法路径穿越条目".to_string()));
        }
        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| AppError::Internal(anyhow!("读取备份内容失败: {e}")))?;
        entries.insert(name, buf);
    }

    let manifest_bytes = entries
        .get("manifest.json")
        .ok_or_else(|| AppError::BadRequest("备份包缺少 `manifest.json` 元数据清单".to_string()))?;
    let manifest: BackupManifest = serde_json::from_slice(manifest_bytes)
        .map_err(|e| AppError::BadRequest(format!("解析 `manifest.json` 失败: {e}")))?;

    for digest in &manifest.files {
        let Some(actual_bytes) = entries.get(&digest.path) else {
            return Err(AppError::BadRequest(format!(
                "备份包完整性校验失败：缺少清单声明文件 `{}`",
                digest.path
            )));
        };
        let actual_hash = CryptoService::sha256_hex(actual_bytes);
        if actual_hash != digest.sha256 {
            return Err(AppError::BadRequest(format!(
                "备份包 SHA-256 校验失败：文件 `{}` 摘要不匹配",
                digest.path
            )));
        }
    }

    Ok((manifest, entries))
}
