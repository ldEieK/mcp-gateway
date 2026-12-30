use anyhow::Result;
use chrono::Utc;
use sqlx::Row;
use uuid::Uuid;

use crate::common::{AppConfig, CryptoService};
use crate::domain::{
    GatewaySettings, PythonDependencyReport, PythonRuntimeSettings, SkillValidationReport,
};
use crate::protocol::McpProtocol;

use super::{
    config_store::{
        load_or_init_admin_auth, save_json_config, DEFAULT_INITIAL_ADMIN_PASSWORD,
        KEY_GATEWAY_SETTINGS, KEY_PYTHON_SETTINGS,
    },
    Storage,
};

const SAMPLE_SKILL_MD: &str = r##"---
name: text-toolkit
description: "标准 Agent Skills 示例技能包：提供结构化文本字数、词频与 Markdown 摘要统计辅助脚本与规范说明。"
license: MIT
compatibility: "Python >= 3.9"
---

# Text Toolkit Skill

当需要统计长文本或 Markdown 文档的字数、行数、代码块数量与高频词时使用本技能。

## 使用说明

1. 阅读 `references/usage.md` 了解输入输出字段约定。
2. 如需对大段文本做确定性统计，可通过网关技能运行入口执行 `scripts/word_stats.py`，通过标准输入或 `--text` 参数传入内容。
"##;

const SAMPLE_SCRIPT_PY: &str = r##"#!/usr/bin/env python3
"""Deterministic text & Markdown statistics helper for the text-toolkit Agent Skill."""

import argparse
import collections
import json
import re


def analyze_text(text: str) -> dict:
    lines = text.splitlines()
    words = re.findall(r"[A-Za-z0-9_]+|[\u4e00-\u9fff]", text)
    headings = [ln.strip() for ln in lines if ln.lstrip().startswith('#')]
    freq = collections.Counter(w.lower() for w in words if len(w.strip()) > 1).most_common(10)
    return {
        "char_count": len(text),
        "line_count": len(lines),
        "token_estimate": len(words),
        "heading_count": len(headings),
        "top_terms": [{"term": k, "count": v} for k, v in freq],
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Analyze text statistics")
    parser.add_argument("--text", default="", help="Inline text to analyze")
    args = parser.parse_args()
    content = args.text or ("MCP Gateway & Agent Skills Center sample text.\n# Heading 1\nRust + Python 3.")
    result = analyze_text(content)
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
"##;

const SAMPLE_REF_MD: &str = r##"# Text Toolkit 参数与输出说明

- 脚本路径：`scripts/word_stats.py`
- 依赖范围：仅使用 Python 3 标准库（`argparse`, `collections`, `json`, `re`），零第三方包依赖。
- 输出格式：UTF-8 JSON，包含 `char_count`、`line_count`、`token_estimate`、`heading_count` 与 `top_terms`。
"##;

pub async fn ensure_default_records(storage: &Storage, cfg: &AppConfig) -> Result<()> {
    let admin_auth = load_or_init_admin_auth(storage, cfg).await?;
    if admin_auth.is_default_password {
        tracing::warn!(
            "管理后台已启用默认初始管理员密码 `{}`（可通过环境变量 ADMIN_PASSWORD 覆盖，或登录后在「系统设置」中修改）",
            DEFAULT_INITIAL_ADMIN_PASSWORD
        );
    }

    let existing_gw: Option<(String,)> =
        sqlx::query_as("SELECT key FROM system_configs WHERE key = ?")
            .bind(KEY_GATEWAY_SETTINGS)
            .fetch_optional(&storage.pool)
            .await?;

    if existing_gw.is_none() {
        let gw = GatewaySettings {
            require_mcp_token: cfg.require_mcp_token,
            allow_http: cfg.allow_http,
            allowed_origins: cfg.allowed_origins.clone(),
            enabled_protocols: McpProtocol::ALL_STRS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            session_ttl_secs: 3600,
            default_backend_timeout_ms: 30_000,
            global_rate_limit_rpm: 600,
            public_base_url: cfg.public_base_url.clone(),
            ..GatewaySettings::default()
        };
        save_json_config(storage, KEY_GATEWAY_SETTINGS, "MCP 网关多协议与安全配置", &gw).await?;
    }

    let existing_py: Option<(String,)> =
        sqlx::query_as("SELECT key FROM system_configs WHERE key = ?")
            .bind(KEY_PYTHON_SETTINGS)
            .fetch_optional(&storage.pool)
            .await?;

    if existing_py.is_none() {
        let py = PythonRuntimeSettings {
            python_bin: cfg.python_bin.clone(),
            default_env_strategy: cfg.default_env_strategy.clone(),
            pypi_index_url: cfg.pypi_index_url.clone(),
            auto_install_on_import: cfg.auto_install_on_import,
            script_timeout_sec: cfg.script_timeout_sec,
            max_output_bytes: cfg.max_output_bytes,
            allow_script_network: false,
        };
        save_json_config(storage, KEY_PYTHON_SETTINGS, "Python 3 技能运行环境策略", &py).await?;
    }

    let count_row = sqlx::query("SELECT COUNT(*) as cnt FROM skills")
        .fetch_one(&storage.pool)
        .await?;
    let count: i64 = count_row.try_get("cnt")?;

    if count == 0 {
        let skill_dir = cfg.skills_dir().join("text-toolkit");
        tokio::fs::create_dir_all(skill_dir.join("scripts")).await?;
        tokio::fs::create_dir_all(skill_dir.join("references")).await?;
        tokio::fs::write(skill_dir.join("SKILL.md"), SAMPLE_SKILL_MD).await?;
        tokio::fs::write(skill_dir.join("scripts/word_stats.py"), SAMPLE_SCRIPT_PY).await?;
        tokio::fs::write(skill_dir.join("references/usage.md"), SAMPLE_REF_MD).await?;

        let now = Utc::now().to_rfc3339();
        let total_bytes =
            (SAMPLE_SKILL_MD.len() + SAMPLE_SCRIPT_PY.len() + SAMPLE_REF_MD.len()) as i64;
        let combined_hash = CryptoService::sha256_hex(
            format!("{SAMPLE_SKILL_MD}{SAMPLE_SCRIPT_PY}{SAMPLE_REF_MD}").as_bytes(),
        );

        let val_report = SkillValidationReport {
            valid: true,
            spec_version: "agentskills.io/v1".to_string(),
            frontmatter_name: "text-toolkit".to_string(),
            frontmatter_description: "标准 Agent Skills 示例技能包：提供结构化文本字数、词频与 Markdown 摘要统计辅助脚本与规范说明。".to_string(),
            license: Some("MIT".to_string()),
            compatibility: Some("Python >= 3.9".to_string()),
            has_scripts_dir: true,
            has_references_dir: true,
            has_assets_dir: false,
            python_scripts: vec!["scripts/word_stats.py".to_string()],
            issues: Vec::new(),
            checked_at: now.clone(),
        };

        let deps_report = PythonDependencyReport {
            has_python_scripts: true,
            script_files: vec!["scripts/word_stats.py".to_string()],
            declaration_files: Vec::new(),
            requires_python: Some(">=3.9".to_string()),
            target_env: "shared".to_string(),
            target_env_path: cfg.shared_env_dir().to_string_lossy().to_string(),
            stdlib_modules: vec![
                "argparse".to_string(),
                "collections".to_string(),
                "json".to_string(),
                "re".to_string(),
            ],
            items: Vec::new(),
            missing_count: 0,
            conflict_count: 0,
            satisfied_count: 0,
            dynamic_import_warnings: Vec::new(),
            recommend_isolated: false,
            recommendation_reason: "仅使用 Python 3 标准库，无需安装第三方包，可直接复用共享基础环境".to_string(),
            analyzed_at: now.clone(),
        };

        sqlx::query(
            "INSERT INTO skills (
                skill_id, name, description, version, source_type, source_uri,
                source_branch, source_subdir, git_token_encrypted, upstream_commit,
                latest_upstream_commit, has_upstream_update, visibility, validation_status,
                validation_report_json, enabled, file_count, total_bytes, content_sha256,
                has_python_scripts, env_strategy, deps_status, deps_report_json, created_at, updated_at
             ) VALUES (?, ?, ?, '1.0.0', 'builtin', 'examples/skills/text-toolkit', '', '', '', '', '', 0, 'public', 'valid', ?, 1, 3, ?, ?, 1, 'inherit', 'satisfied', ?, ?, ?)",
        )
        .bind("text-toolkit")
        .bind("text-toolkit")
        .bind("标准 Agent Skills 示例技能包：提供结构化文本字数、词频与 Markdown 摘要统计辅助脚本与规范说明。")
        .bind(serde_json::to_string(&val_report)?)
        .bind(total_bytes)
        .bind(&combined_hash)
        .bind(serde_json::to_string(&deps_report)?)
        .bind(&now)
        .bind(&now)
        .execute(&storage.pool)
        .await?;

        sqlx::query(
            "INSERT INTO skill_versions (id, skill_id, version, source_type, upstream_commit, content_sha256, summary, created_at)
             VALUES (?, 'text-toolkit', '1.0.0', 'builtin', '', ?, '系统初始化内置示例技能包', ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&combined_hash)
        .bind(&now)
        .execute(&storage.pool)
        .await?;
    }

    Ok(())
}
