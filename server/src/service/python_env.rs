use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use uuid::Uuid;

use crate::{
    common::{
        config::clean_canonicalize,
        error::{validate_skill_id, AppError, AppResult},
    },
    domain::{PythonDependencyItem, PythonDependencyReport},
    service::tasks,
    state::AppState,
    storage::config_store::load_python_settings,
};

/// Zero-execution Python AST helper: parses `.py` syntax trees ONLY via `ast.parse`
/// (never imports or executes skill code) and queries `sys.stdlib_module_names`.
const AST_ANALYZER_PY: &str = r#"
import ast
import json
import os
import sys

try:
    import importlib.metadata as metadata
except Exception:
    metadata = None

skill_dir = sys.argv[1]
stdlib = set(getattr(sys, "stdlib_module_names", ())) | set(sys.builtin_module_names)

installed = {}
if metadata is not None:
    for dist in metadata.distributions():
        name = (dist.metadata.get("Name") or "").strip()
        ver = (dist.version or "").strip()
        if name:
            installed[name.lower().replace("_", "-")] = ver
        try:
            top_txt = dist.read_text("top_level.txt") or ""
            for tl in top_txt.splitlines():
                tl = tl.strip()
                if tl:
                    installed[tl.lower().replace("_", "-")] = ver
        except Exception:
            pass

NON_RUNTIME_DIRS = {"tests", "test", "examples", "example", "evals", "benchmarks", "docs"}

def is_non_runtime_script(rel_path):
    parts = rel_path.split("/")
    for seg in parts[:-1]:
        if seg.lower() in NON_RUNTIME_DIRS:
            return True
    fname = parts[-1].lower()
    if fname == "conftest.py" or fname.startswith("test_") or fname.endswith("_test.py"):
        return True
    return False

all_py_files = []
imports = set()
dynamic_warnings = []
local_modules = set()

for root, dirs, files in os.walk(skill_dir):
    dirs[:] = [d for d in dirs if not d.startswith(".") and d != "__pycache__"]
    for d in dirs:
        local_modules.add(d)
    rel_root = os.path.relpath(root, skill_dir).replace("\\", "/")
    if rel_root != ".":
        for seg in rel_root.split("/"):
            if seg and seg != ".":
                local_modules.add(seg)
    for f in files:
        if f.endswith(".py"):
            full = os.path.join(root, f)
            rel = os.path.relpath(full, skill_dir).replace("\\", "/")
            all_py_files.append(rel)
            stem = os.path.splitext(f)[0]
            if stem and stem != "__init__":
                local_modules.add(stem)

runtime_scripts = [
    r for r in all_py_files
    if not is_non_runtime_script(r) and os.path.basename(r) != "__init__.py"
]
scan_targets = [r for r in all_py_files if not is_non_runtime_script(r)]
if not scan_targets:
    scan_targets = list(all_py_files)
if not runtime_scripts and all_py_files:
    runtime_scripts = [r for r in all_py_files if os.path.basename(r) != "__init__.py"] or list(all_py_files)

for rel in sorted(scan_targets):
    full = os.path.join(skill_dir, rel)
    try:
        with open(full, "r", encoding="utf-8", errors="replace") as fh:
            src = fh.read()
        tree = ast.parse(src, filename=rel)
    except SyntaxError as exc:
        dynamic_warnings.append(f"{rel}: Python 语法解析警告 ({exc.msg}, line {exc.lineno})")
        continue

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                top = alias.name.split(".")[0].strip()
                if top:
                    imports.add(top)
        elif isinstance(node, ast.ImportFrom):
            if (node.level or 0) == 0 and node.module:
                top = node.module.split(".")[0].strip()
                if top:
                    imports.add(top)
        elif isinstance(node, ast.Call):
            fn_name = ""
            if isinstance(node.func, ast.Name):
                fn_name = node.func.id
            elif isinstance(node.func, ast.Attribute):
                fn_name = node.func.attr
            if fn_name in ("__import__", "import_module", "exec", "eval"):
                dynamic_warnings.append(
                    f"{rel}:{getattr(node, 'lineno', 0)} 检测到动态调用 `{fn_name}()`，可能存在静态分析无法完整识别的运行时依赖"
                )

stdlib_used = sorted([m for m in imports if m in stdlib])
third_party = sorted([m for m in imports if m not in stdlib and m not in local_modules])

print(json.dumps({
    "python_version": sys.version.split()[0],
    "scripts": sorted(runtime_scripts),
    "stdlib": stdlib_used,
    "third_party_imports": third_party,
    "dynamic_warnings": dynamic_warnings,
    "installed": installed,
}, ensure_ascii=False))
"#;

const GET_PIP_BOOTSTRAP_URL: &str = "https://bootstrap.pypa.io/get-pip.py";

#[derive(Debug, Deserialize)]
struct AstProbeOutput {
    #[allow(dead_code)]
    python_version: String,
    scripts: Vec<String>,
    stdlib: Vec<String>,
    third_party_imports: Vec<String>,
    dynamic_warnings: Vec<String>,
    installed: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PythonRuntimeOverview {
    pub python_available: bool,
    pub python_version: String,
    pub python_bin: String,
    pub default_env_strategy: String,
    pub shared_env_initialized: bool,
    pub shared_env_path: String,
    pub shared_packages: Vec<InstalledPkg>,
    pub isolated_envs: Vec<IsolatedEnvSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPkg {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IsolatedEnvSummary {
    pub dir_name: String,
    pub skill_id: Option<String>,
    pub size_bytes: u64,
    pub is_orphan: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScriptExecutionResult {
    pub skill_id: String,
    pub script_path: String,
    pub env_used: String,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

fn map_import_to_pypi(import_name: &str) -> &'static str {
    match import_name {
        "yaml" => "PyYAML",
        "bs4" => "beautifulsoup4",
        "PIL" => "Pillow",
        "cv2" => "opencv-python",
        "sklearn" => "scikit-learn",
        "dotenv" => "python-dotenv",
        "jwt" => "PyJWT",
        "dateutil" => "python-dateutil",
        "Crypto" | "Cryptodome" => "pycryptodome",
        "git" => "GitPython",
        "docx" => "python-docx",
        "pptx" => "python-pptx",
        _ => "",
    }
}

fn venv_python_path(venv_dir: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        venv_dir.join("Scripts").join("python.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        venv_dir.join("bin").join("python")
    }
}

/// Checks that a virtualenv both has its Python interpreter binary AND a working `pip` module.
/// On Debian/Ubuntu without `python3-venv`, `python3 -m venv` leaves behind a half-initialized
/// directory containing `bin/python` without `pip`; treating that directory as ready breaks later installs.
async fn venv_has_pip(venv_py: &Path) -> bool {
    if !venv_py.exists() {
        return false;
    }
    match Command::new(venv_py)
        .args(["-m", "pip", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
    {
        Ok(st) => st.success(),
        Err(_) => false,
    }
}

pub fn resolve_skill_venv_dir(state: &AppState, skill_id: &str, version: &str) -> PathBuf {
    let safe_ver: String = version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    state
        .config
        .skill_envs_dir()
        .join(format!("{skill_id}__v{safe_ver}"))
}

pub async fn probe_python_overview(state: &AppState) -> Result<PythonRuntimeOverview> {
    let py_settings = load_python_settings(&state.storage).await;
    let ver_out = Command::new(&py_settings.python_bin)
        .arg("--version")
        .output()
        .await;

    let (available, version) = match ver_out {
        Ok(o) if o.status.success() => {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let s = if s.is_empty() {
                String::from_utf8_lossy(&o.stderr).trim().to_string()
            } else {
                s
            };
            (true, s)
        }
        _ => (false, "未检测到可用的 Python 3 解释器".to_string()),
    };

    let shared_dir = state.config.shared_env_dir();
    let shared_py = venv_python_path(&shared_dir);
    let shared_init = venv_has_pip(&shared_py).await;
    let shared_packages = if shared_init {
        list_venv_packages(&shared_py).await.unwrap_or_default()
    } else {
        Vec::new()
    };

    // Enumerate isolated skill virtual environments and detect orphans
    let active_skills: Vec<(String,)> =
        sqlx::query_as("SELECT skill_id FROM skills").fetch_all(&state.storage.pool).await?;
    let active_set: BTreeSet<String> = active_skills.into_iter().map(|(s,)| s).collect();

    let mut isolated_envs = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(state.config.skill_envs_dir()).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            if let Ok(ft) = entry.file_type().await {
                if ft.is_dir() {
                    let dir_name = entry.file_name().to_string_lossy().to_string();
                    let skill_id = dir_name
                        .split_once("__v")
                        .map(|(s, _)| s.to_string())
                        .or_else(|| Some(dir_name.clone()));
                    let is_orphan = skill_id
                        .as_ref()
                        .map(|sid| !active_set.contains(sid))
                        .unwrap_or(true);
                    let size_bytes = compute_dir_size(&entry.path());
                    isolated_envs.push(IsolatedEnvSummary {
                        dir_name,
                        skill_id,
                        size_bytes,
                        is_orphan,
                    });
                }
            }
        }
    }

    Ok(PythonRuntimeOverview {
        python_available: available,
        python_version: version,
        python_bin: py_settings.python_bin,
        default_env_strategy: py_settings.default_env_strategy,
        shared_env_initialized: shared_init,
        shared_env_path: shared_dir.to_string_lossy().to_string(),
        shared_packages,
        isolated_envs,
    })
}

fn compute_dir_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

pub async fn cleanup_orphan_venvs(state: &AppState, dry_run: bool) -> Result<Value> {
    let overview = probe_python_overview(state).await?;
    let mut targets = Vec::new();
    let mut total_freed: u64 = 0;

    for env in overview.isolated_envs {
        if env.is_orphan {
            total_freed += env.size_bytes;
            if !dry_run {
                let p = state.config.skill_envs_dir().join(&env.dir_name);
                let _ = tokio::fs::remove_dir_all(&p).await;
            }
            targets.push(json!({
                "dir_name": env.dir_name,
                "skill_id": env.skill_id,
                "size_bytes": env.size_bytes,
            }));
        }
    }

    Ok(json!({
        "dry_run": dry_run,
        "orphan_count": targets.len(),
        "estimated_freed_bytes": total_freed,
        "environments": targets,
    }))
}

async fn list_venv_packages(python_exe: &Path) -> Result<Vec<InstalledPkg>> {
    let out = Command::new(python_exe)
        .args(["-m", "pip", "list", "--format=json", "--disable-pip-version-check"])
        .output()
        .await?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let parsed: Vec<InstalledPkg> = serde_json::from_slice(&out.stdout).unwrap_or_default();
    Ok(parsed)
}

/// Performs static dependency analysis on a skill directory without executing any skill code.
pub async fn analyze_skill_dependencies(
    state: &AppState,
    skill_id: &str,
    version: &str,
    skill_dir: &Path,
    env_strategy_override: &str,
) -> Result<PythonDependencyReport> {
    let py_settings = load_python_settings(&state.storage).await;
    let effective_strategy = match env_strategy_override {
        "shared" | "isolated" => env_strategy_override.to_string(),
        _ => py_settings.default_env_strategy.clone(),
    };

    let target_venv_dir = if effective_strategy == "isolated" {
        resolve_skill_venv_dir(state, skill_id, version)
    } else {
        state.config.shared_env_dir()
    };

    let venv_py = venv_python_path(&target_venv_dir);
    let probe_python = if venv_has_pip(&venv_py).await {
        venv_py.to_string_lossy().to_string()
    } else {
        py_settings.python_bin.clone()
    };

    let probe_out = Command::new(&probe_python)
        .arg("-c")
        .arg(AST_ANALYZER_PY)
        .arg(skill_dir)
        .output()
        .await
        .map_err(|e| anyhow!("调用 Python 3 静态分析器失败 (`{probe_python}`): {e}"))?;

    if !probe_out.status.success() {
        let stderr = String::from_utf8_lossy(&probe_out.stderr);
        return Err(anyhow!("Python AST 分析返回异常: {stderr}"));
    }

    let ast_data: AstProbeOutput = serde_json::from_slice(&probe_out.stdout)?;
    let mut declaration_files = Vec::new();
    let mut declared_reqs: HashMap<String, (String, String, String)> = HashMap::new(); // norm_pkg -> (pkg, spec, source)
    let mut requires_python: Option<String> = None;

    // 1. Parse requirements.txt
    let req_path = skill_dir.join("requirements.txt");
    if req_path.is_file() {
        declaration_files.push("requirements.txt".to_string());
        if let Ok(raw) = tokio::fs::read_to_string(&req_path).await {
            for line in raw.lines() {
                let clean = line.split('#').next().unwrap_or("").trim();
                if clean.is_empty() || clean.starts_with('-') {
                    continue;
                }
                let (pkg, spec) = split_requirement_spec(clean);
                if !pkg.is_empty() {
                    declared_reqs.insert(
                        normalize_pkg_key(&pkg),
                        (pkg, spec, "requirements.txt".to_string()),
                    );
                }
            }
        }
    }

    // 2. Parse pyproject.toml
    let pyproj_path = skill_dir.join("pyproject.toml");
    if pyproj_path.is_file() {
        declaration_files.push("pyproject.toml".to_string());
        if let Ok(raw) = tokio::fs::read_to_string(&pyproj_path).await {
            if let Ok(doc) = toml::from_str::<toml::Value>(&raw) {
                if let Some(rp) = doc
                    .get("project")
                    .and_then(|p| p.get("requires-python"))
                    .and_then(|v| v.as_str())
                {
                    requires_python = Some(rp.to_string());
                }
                if let Some(deps) = doc
                    .get("project")
                    .and_then(|p| p.get("dependencies"))
                    .and_then(|v| v.as_array())
                {
                    for d in deps {
                        if let Some(s) = d.as_str() {
                            let (pkg, spec) = split_requirement_spec(s);
                            if !pkg.is_empty() {
                                declared_reqs
                                    .entry(normalize_pkg_key(&pkg))
                                    .or_insert((pkg, spec, "pyproject.toml".to_string()));
                            }
                        }
                    }
                }
            }
        }
    }

    let has_scripts = !ast_data.scripts.is_empty() || !declared_reqs.is_empty();
    if !has_scripts {
        // Markdown-only skill: do not create any virtualenv!
        return Ok(PythonDependencyReport {
            has_python_scripts: false,
            script_files: Vec::new(),
            declaration_files,
            requires_python,
            target_env: "none".to_string(),
            target_env_path: String::new(),
            stdlib_modules: Vec::new(),
            items: Vec::new(),
            missing_count: 0,
            conflict_count: 0,
            satisfied_count: 0,
            dynamic_import_warnings: Vec::new(),
            recommend_isolated: false,
            recommendation_reason: "纯文档/静态资源技能包，不含 Python 脚本，无需分配虚拟环境".to_string(),
            analyzed_at: Utc::now().to_rfc3339(),
        });
    }

    // If the target virtualenv is not initialized yet, ignore host system site-packages
    // so all required third-party dependencies are properly installed into the virtualenv.
    let target_installed = if venv_has_pip(&venv_py).await {
        &ast_data.installed
    } else {
        // Empty installed map when target venv does not exist yet
        static EMPTY_MAP: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
        EMPTY_MAP.get_or_init(HashMap::new)
    };

    // Collect other skills' declared specs in shared mode to detect cross-skill version conflicts
    let peer_specs = load_other_shared_skill_specs(state, skill_id).await.unwrap_or_default();

    let mut items = Vec::new();
    let mut covered_keys = BTreeSet::new();

    for (norm_key, (pkg_name, spec, source)) in &declared_reqs {
        covered_keys.insert(norm_key.clone());
        let installed_ver = target_installed.get(norm_key).cloned();
        let (category, conflict_detail) = evaluate_dep_status(
            norm_key,
            spec,
            installed_ver.as_deref(),
            &effective_strategy,
            &peer_specs,
        );
        items.push(PythonDependencyItem {
            import_name: pkg_name.clone(),
            package_name: pkg_name.clone(),
            version_spec: spec.clone(),
            installed_version: installed_ver,
            category,
            source: source.clone(),
            conflict_detail,
        });
    }

    for imp in &ast_data.third_party_imports {
        let mapped = map_import_to_pypi(imp);
        let pkg_name = if mapped.is_empty() {
            imp.clone()
        } else {
            mapped.to_string()
        };
        let norm_key = normalize_pkg_key(&pkg_name);
        let imp_key = normalize_pkg_key(imp);
        if covered_keys.contains(&norm_key) || covered_keys.contains(&imp_key) {
            continue;
        }
        covered_keys.insert(norm_key.clone());

        let installed_ver = target_installed
            .get(&norm_key)
            .or_else(|| target_installed.get(&imp_key))
            .cloned();
        let category = if installed_ver.is_some() {
            "satisfied".to_string()
        } else {
            "missing".to_string()
        };
        items.push(PythonDependencyItem {
            import_name: imp.clone(),
            package_name: pkg_name,
            version_spec: String::new(),
            installed_version: installed_ver,
            category,
            source: "ast_scan".to_string(),
            conflict_detail: None,
        });
    }

    let missing_count = items.iter().filter(|i| i.category == "missing").count();
    let conflict_count = items.iter().filter(|i| i.category == "conflict").count();
    let satisfied_count = items.iter().filter(|i| i.category == "satisfied").count();

    let recommend_isolated = conflict_count > 0 || items.len() >= 8;
    let recommendation_reason = if conflict_count > 0 {
        "检测到与共享环境或其他技能的版本约束冲突，强烈建议切换为技能独立虚拟环境 (isolated)".to_string()
    } else if items.len() >= 8 {
        "第三方依赖数量较多（>= 8），建议启用独立虚拟环境以降低跨技能耦合".to_string()
    } else {
        "依赖精简且无版本冲突，可安全复用网关共享基础环境".to_string()
    };

    Ok(PythonDependencyReport {
        has_python_scripts: true,
        script_files: ast_data.scripts,
        declaration_files,
        requires_python,
        target_env: effective_strategy,
        target_env_path: target_venv_dir.to_string_lossy().to_string(),
        stdlib_modules: ast_data.stdlib,
        items,
        missing_count,
        conflict_count,
        satisfied_count,
        dynamic_import_warnings: ast_data.dynamic_warnings,
        recommend_isolated,
        recommendation_reason,
        analyzed_at: Utc::now().to_rfc3339(),
    })
}

async fn load_other_shared_skill_specs(
    state: &AppState,
    exclude_skill_id: &str,
) -> Result<HashMap<String, (String, String)>> {
    let rows = sqlx::query(
        "SELECT skill_id, deps_report_json FROM skills WHERE skill_id != ? AND env_strategy != 'isolated'",
    )
    .bind(exclude_skill_id)
    .fetch_all(&state.storage.pool)
    .await?;

    let mut map = HashMap::new();
    for r in rows {
        let sid: String = r.try_get("skill_id")?;
        let rep_str: String = r.try_get("deps_report_json")?;
        if let Ok(rep) = serde_json::from_str::<PythonDependencyReport>(&rep_str) {
            for item in rep.items {
                if !item.version_spec.is_empty() {
                    map.insert(
                        normalize_pkg_key(&item.package_name),
                        (sid.clone(), item.version_spec),
                    );
                }
            }
        }
    }
    Ok(map)
}

fn evaluate_dep_status(
    norm_key: &str,
    spec: &str,
    installed_ver: Option<&str>,
    strategy: &str,
    peer_specs: &HashMap<String, (String, String)>,
) -> (String, Option<String>) {
    if strategy == "shared" {
        if let Some((other_skill, other_spec)) = peer_specs.get(norm_key) {
            if !spec.is_empty() && !other_spec.is_empty() && spec != other_spec {
                if let (Some(pin_a), Some(pin_b)) =
                    (spec.strip_prefix("=="), other_spec.strip_prefix("=="))
                {
                    if pin_a.trim() != pin_b.trim() {
                        return (
                            "conflict".to_string(),
                            Some(format!(
                                "与共享环境中的技能 `{other_skill}` 锁定版本 `{other_spec}` 冲突（当前要求 `{spec}`）"
                            )),
                        );
                    }
                }
            }
        }
    }

    match installed_ver {
        Some(ver) => {
            if let Some(pinned) = spec.strip_prefix("==") {
                if pinned.trim() != ver.trim() {
                    return (
                        "conflict".to_string(),
                        Some(format!(
                            "当前环境已安装版本 `{ver}` 与精确版本约束 `{spec}` 不一致"
                        )),
                    );
                }
            }
            ("satisfied".to_string(), None)
        }
        None => ("missing".to_string(), None),
    }
}

fn normalize_pkg_key(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('_', "-")
}

fn split_requirement_spec(raw: &str) -> (String, String) {
    let trimmed = raw.split(';').next().unwrap_or("").trim();
    let idx = trimmed.find(['=', '<', '>', '~', '!']);
    match idx {
        Some(pos) => (
            trimmed[..pos].trim().to_string(),
            trimmed[pos..].trim().to_string(),
        ),
        None => (trimmed.to_string(), String::new()),
    }
}

/// Initializes a Python 3 virtualenv and verifies `pip` is usable inside it.
/// Self-heals half-initialized virtualenvs and falls back to `--without-pip` + `get-pip.py`
/// when minimal Debian/Ubuntu hosts lack `python3-venv` (`ensurepip`).
async fn ensure_working_venv(
    state: &AppState,
    task_id: &str,
    python_bin: &str,
    pypi_index_url: &str,
    venv_dir: &Path,
    target_env: &str,
    total_pkgs: i64,
) -> Result<()> {
    let venv_py = venv_python_path(venv_dir);
    if venv_has_pip(&venv_py).await {
        return Ok(());
    }

    if venv_dir.exists() {
        let _ = tasks::append_task_log(
            state,
            task_id,
            &format!(
                "检测到虚拟环境 `{}` 未完整初始化（缺少 pip 模块），正在清理残余目录并重建...\n",
                venv_dir.display()
            ),
        )
        .await;
        let _ = tokio::fs::remove_dir_all(venv_dir).await;
    }

    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "creating_venv",
        &format!("阶段 2/4：正在初始化 {} Python 3 虚拟环境...", target_env),
        Some(25),
        0,
        total_pkgs,
        &venv_dir.to_string_lossy(),
        Some(&format!("执行 `{} -m venv {:?}`", python_bin, venv_dir)),
    )
    .await?;

    let std_venv = Command::new(python_bin)
        .args(["-m", "venv"])
        .arg(venv_dir)
        .output()
        .await?;

    if std_venv.status.success() && venv_has_pip(&venv_py).await {
        return Ok(());
    }

    let std_err = String::from_utf8_lossy(&std_venv.stderr).trim().to_string();
    let _ = tasks::append_task_log(
        state,
        task_id,
        &format!(
            "标准 `python -m venv` 未生成可用 pip（{}），尝试使用 `--without-pip` + 自动引导安装 pip...\n",
            if std_err.is_empty() { "ensurepip 不可用" } else { &std_err }
        ),
    )
    .await;

    // Clean any half-created directory before running `--without-pip`
    let _ = tokio::fs::remove_dir_all(venv_dir).await;
    let bare_venv = Command::new(python_bin)
        .args(["-m", "venv", "--without-pip"])
        .arg(venv_dir)
        .output()
        .await?;

    if !bare_venv.status.success() || !venv_py.exists() {
        let _ = tokio::fs::remove_dir_all(venv_dir).await;
        let bare_err = String::from_utf8_lossy(&bare_venv.stderr).trim().to_string();
        return Err(anyhow!(
            "创建基础虚拟环境失败: {}（请在宿主机安装 `apt-get install -y python3-venv python3-pip`）",
            if bare_err.is_empty() { &std_err } else { &bare_err }
        ));
    }

    // Attempt 1: `ensurepip --upgrade`
    let _ = Command::new(&venv_py)
        .args(["-m", "ensurepip", "--upgrade"])
        .output()
        .await;
    if venv_has_pip(&venv_py).await {
        return Ok(());
    }

    // Attempt 2: Download official `get-pip.py` and bootstrap pip inside the new venv
    let get_pip_script = state
        .config
        .tmp_dir()
        .join(format!("get_pip_{}.py", Uuid::new_v4().simple()));
    let bootstrap_res: Result<()> = async {
        let resp = state
            .http_client
            .get(GET_PIP_BOOTSTRAP_URL)
            .timeout(Duration::from_secs(45))
            .send()
            .await
            .map_err(|e| anyhow!("下载 get-pip.py 失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(anyhow!("下载 get-pip.py 返回 HTTP {}", resp.status()));
        }
        let bytes = resp.bytes().await?;
        tokio::fs::write(&get_pip_script, &bytes).await?;

        let mut cmd = Command::new(&venv_py);
        cmd.arg(&get_pip_script)
            .args(["--disable-pip-version-check", "--no-input"]);
        if !pypi_index_url.is_empty() {
            cmd.arg("-i").arg(pypi_index_url);
        }
        let out = cmd.output().await?;
        if !out.status.success() {
            let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(anyhow!("get-pip.py 引导失败: {err_txt}"));
        }
        Ok(())
    }
    .await;

    let _ = tokio::fs::remove_file(&get_pip_script).await;

    if let Err(boot_err) = bootstrap_res {
        // Never leave a pip-less broken venv directory on disk
        let _ = tokio::fs::remove_dir_all(venv_dir).await;
        return Err(anyhow!(
            "宿主机缺少 python3-venv/pip 模块且自动引导失败（{boot_err}）。请在服务器执行 `apt-get update && apt-get install -y python3-venv python3-pip` 后重试"
        ));
    }

    if !venv_has_pip(&venv_py).await {
        let _ = tokio::fs::remove_dir_all(venv_dir).await;
        return Err(anyhow!(
            "虚拟环境 pip 校验未通过，请在服务器执行 `apt-get update && apt-get install -y python3-venv python3-pip` 后重试"
        ));
    }

    let _ = tasks::append_task_log(state, task_id, "✓ 虚拟环境 pip 自动引导完成\n").await;
    Ok(())
}

/// Spawns a visible, persistent background task to install Python 3 dependencies for a skill.
pub async fn spawn_skill_deps_install_task(
    state: &AppState,
    skill_id: &str,
    force_strategy: Option<String>,
) -> AppResult<crate::domain::BackgroundTask> {
    let skill_id = validate_skill_id(skill_id)?;
    let row = sqlx::query(
        "SELECT name, version, env_strategy, has_python_scripts, deps_status FROM skills WHERE skill_id = ?",
    )
    .bind(&skill_id)
    .fetch_optional(&state.storage.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;

    let name: String = row.try_get("name")?;
    let version: String = row.try_get("version")?;
    let saved_strategy: String = row.try_get("env_strategy")?;
    let has_py: i64 = row.try_get("has_python_scripts")?;
    let current_status: String = row.try_get("deps_status")?;

    if has_py == 0 {
        return Err(AppError::BadRequest(format!(
            "技能 `{skill_id}` 不包含 Python 脚本，无需安装依赖"
        )));
    }

    let running_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM background_tasks WHERE task_type = 'python_deps_install' AND target_id = ? AND status IN ('queued', 'running')",
    )
    .bind(&skill_id)
    .fetch_one(&state.storage.pool)
    .await?;

    if current_status == "installing" && running_count > 0 {
        return Err(AppError::Conflict(format!(
            "技能 `{skill_id}` 的依赖安装任务正在执行中，请勿重复触发"
        )));
    }

    let chosen_strategy = force_strategy
        .filter(|s| s == "shared" || s == "isolated")
        .unwrap_or(saved_strategy);

    let skill_dir = state.config.skills_dir().join(&skill_id);
    let report = analyze_skill_dependencies(state, &skill_id, &version, &skill_dir, &chosen_strategy)
        .await
        .map_err(AppError::Internal)?;

    if !report.has_python_scripts {
        update_skill_deps_record(state, &skill_id, "not_applicable", &report)
            .await
            .map_err(AppError::Internal)?;
        return Err(AppError::BadRequest(format!(
            "技能 `{skill_id}` 不包含可执行 Python 脚本，无需安装依赖"
        )));
    }

    if report.target_env == "shared" && report.conflict_count > 0 {
        update_skill_deps_record(state, &skill_id, "conflict", &report)
            .await
            .map_err(AppError::Internal)?;
        return Err(AppError::Conflict(
            "检测到与共享环境存在版本约束冲突，请将该技能切换为独立虚拟环境 (isolated) 后再安装".to_string(),
        ));
    }

    let venv_dir = if report.target_env == "isolated" {
        resolve_skill_venv_dir(state, &skill_id, &version)
    } else {
        state.config.shared_env_dir()
    };
    let venv_py = venv_python_path(&venv_dir);
    let has_pending_pkgs =
        report.missing_count > 0 || (report.target_env == "isolated" && report.conflict_count > 0);
    let venv_ready = report.items.is_empty() || venv_has_pip(&venv_py).await;

    if !has_pending_pkgs && venv_ready {
        if chosen_strategy == "shared" || chosen_strategy == "isolated" {
            sqlx::query("UPDATE skills SET env_strategy = ?, updated_at = ? WHERE skill_id = ?")
                .bind(&chosen_strategy)
                .bind(Utc::now().to_rfc3339())
                .bind(&skill_id)
                .execute(&state.storage.pool)
                .await?;
        }
        update_skill_deps_record(state, &skill_id, "satisfied", &report)
            .await
            .map_err(AppError::Internal)?;
        return Err(AppError::BadRequest(format!(
            "技能 `{skill_id}` 的所有 Python 3 依赖均已就绪，无需重复执行安装"
        )));
    }

    sqlx::query("UPDATE skills SET env_strategy = ?, deps_status = 'installing', updated_at = ? WHERE skill_id = ?")
        .bind(if chosen_strategy == "shared" || chosen_strategy == "isolated" {
            &chosen_strategy
        } else {
            "inherit"
        })
        .bind(Utc::now().to_rfc3339())
        .bind(&skill_id)
        .execute(&state.storage.pool)
        .await?;

    let task = tasks::create_task(
        state,
        "python_deps_install",
        &skill_id,
        &format!("技能依赖安装 · {name}"),
        "准备分析并安装 Python 3 技能依赖",
        true,
        true,
        &json!({
            "skill_id": skill_id,
            "version": version,
            "env_strategy": chosen_strategy,
        }),
    )
    .await
    .map_err(AppError::Internal)?;

    let st = state.clone();
    let sid = skill_id.clone();
    let ver = version.clone();
    let strat = chosen_strategy.clone();
    let tid = task.id.clone();

    tokio::spawn(async move {
        let _ = run_skill_deps_install(&st, &sid, &ver, &strat, &tid).await;
    });

    Ok(task)
}

pub async fn run_skill_deps_install(
    state: &AppState,
    skill_id: &str,
    version: &str,
    strategy_pref: &str,
    task_id: &str,
) -> Result<()> {
    let py_settings = load_python_settings(&state.storage).await;
    let skill_dir = state.config.skills_dir().join(skill_id);

    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "analyzing",
        "阶段 1/4：执行静态依赖扫描与冲突检查...",
        Some(10),
        0,
        0,
        skill_id,
        Some(&format!("使用解释器 `{}` 扫描 `{}`", py_settings.python_bin, skill_id)),
    )
    .await?;

    let report = analyze_skill_dependencies(state, skill_id, version, &skill_dir, strategy_pref).await?;
    if !report.has_python_scripts {
        update_skill_deps_record(state, skill_id, "not_applicable", &report).await?;
        tasks::finish_task_succeeded(state, task_id, "该技能不包含 Python 脚本，无需创建虚拟环境或安装依赖")
            .await?;
        return Ok(());
    }

    if report.target_env == "shared" && report.conflict_count > 0 {
        let msg = "共享环境冲突检查未通过：检测到版本约束冲突，请将该技能切换为独立虚拟环境 (isolated) 后重试";
        update_skill_deps_record(state, skill_id, "conflict", &report).await?;
        tasks::finish_task_failed(state, task_id, "依赖冲突阻断安装", msg).await?;
        return Err(anyhow!(msg));
    }

    let to_install: Vec<String> = report
        .items
        .iter()
        .filter(|i| i.category == "missing" || (report.target_env == "isolated" && i.category == "conflict"))
        .map(|i| format!("{}{}", i.package_name, i.version_spec))
        .collect();

    let venv_dir = if report.target_env == "isolated" {
        resolve_skill_venv_dir(state, skill_id, version)
    } else {
        state.config.shared_env_dir()
    };
    let venv_py = venv_python_path(&venv_dir);
    let newly_created_isolated = report.target_env == "isolated" && !venv_has_pip(&venv_py).await;

    if to_install.is_empty() && venv_has_pip(&venv_py).await {
        update_skill_deps_record(state, skill_id, "satisfied", &report).await?;
        tasks::finish_task_succeeded(state, task_id, "所有 Python 3 依赖均已满足，无需新安装包").await?;
        return Ok(());
    }

    if to_install.is_empty() && report.items.is_empty() {
        update_skill_deps_record(state, skill_id, "satisfied", &report).await?;
        tasks::finish_task_succeeded(state, task_id, "该技能仅使用 Python 标准库，无需安装第三方依赖").await?;
        return Ok(());
    }

    if let Err(venv_err) = ensure_working_venv(
        state,
        task_id,
        &py_settings.python_bin,
        &py_settings.pypi_index_url,
        &venv_dir,
        &report.target_env,
        to_install.len() as i64,
    )
    .await
    {
        let err_msg = venv_err.to_string();
        update_skill_deps_record(state, skill_id, "failed", &report).await?;
        tasks::finish_task_failed(state, task_id, "创建 Python 3 虚拟环境失败", &err_msg).await?;
        return Err(venv_err);
    }

    if to_install.is_empty() {
        update_skill_deps_record(state, skill_id, "satisfied", &report).await?;
        tasks::finish_task_succeeded(state, task_id, "所有 Python 3 依赖均已满足，无需新安装包").await?;
        return Ok(());
    }

    let before_pkgs = list_venv_packages(&venv_py).await.unwrap_or_default();

    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "installing",
        &format!("阶段 3/4：正在向 `{}` 环境安装 {} 个依赖包...", report.target_env, to_install.len()),
        Some(45),
        0,
        to_install.len() as i64,
        &to_install.join(", "),
        Some(&format!("待安装清单: {}", to_install.join(", "))),
    )
    .await?;

    let mut pip_cmd = Command::new(&venv_py);
    pip_cmd
        .args(["-m", "pip", "install", "--disable-pip-version-check", "--no-input"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    if !py_settings.pypi_index_url.is_empty() {
        pip_cmd.arg("-i").arg(&py_settings.pypi_index_url);
    }
    for spec in &to_install {
        pip_cmd.arg(spec);
    }

    let mut child = pip_cmd.spawn()?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    let mut out_lines = BufReader::new(stdout).lines();
    let mut err_lines = BufReader::new(stderr).lines();
    let mut stderr_tail = Vec::new();
    let mut stdout_done = false;
    let mut stderr_done = false;

    while !stdout_done || !stderr_done {
        if tasks::is_task_cancelled(state, task_id) {
            let _ = child.kill().await;
            if newly_created_isolated {
                let _ = tokio::fs::remove_dir_all(&venv_dir).await;
                let _ = tasks::append_task_log(
                    state,
                    task_id,
                    "已清理未完成的独立虚拟环境目录\n",
                )
                .await;
            }
            update_skill_deps_record(state, skill_id, "missing", &report).await?;
            return Ok(());
        }

        tokio::select! {
            line = out_lines.next_line(), if !stdout_done => {
                match line {
                    Ok(Some(l)) => {
                        let _ = tasks::append_task_log(state, task_id, &format!("{l}\n")).await;
                    }
                    _ => stdout_done = true,
                }
            }
            line = err_lines.next_line(), if !stderr_done => {
                match line {
                    Ok(Some(l)) => {
                        stderr_tail.push(l.clone());
                        if stderr_tail.len() > 30 {
                            stderr_tail.remove(0);
                        }
                        let _ = tasks::append_task_log(state, task_id, &format!("[pip] {l}\n")).await;
                    }
                    _ => stderr_done = true,
                }
            }
        }
    }

    let status = child.wait().await?;
    if !status.success() {
        if newly_created_isolated || !venv_has_pip(&venv_py).await {
            // Discard incomplete isolated env or broken pip-less env so retries start clean
            let _ = tokio::fs::remove_dir_all(&venv_dir).await;
        }
        let err_summary = if stderr_tail.is_empty() {
            format!("pip install 退出码 {:?}", status.code())
        } else {
            stderr_tail.join("\n")
        };
        update_skill_deps_record(state, skill_id, "failed", &report).await?;
        tasks::finish_task_failed(
            state,
            task_id,
            "依赖安装失败（已保留详细日志，可调整镜像源或切换独立环境重试）",
            &err_summary,
        )
        .await?;
        return Err(anyhow!(err_summary));
    }

    // Record snapshot for shared environment auditing & recovery
    let after_pkgs = list_venv_packages(&venv_py).await.unwrap_or_default();
    if report.target_env == "shared" {
        let _ = sqlx::query(
            "INSERT INTO python_env_snapshots (id, env_key, skill_id, action, packages_before_json, packages_after_json, created_at)
             VALUES (?, 'shared', ?, 'pip_install', ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(skill_id)
        .bind(serde_json::to_string(&before_pkgs).unwrap_or_else(|_| "[]".to_string()))
        .bind(serde_json::to_string(&after_pkgs).unwrap_or_else(|_| "[]".to_string()))
        .bind(Utc::now().to_rfc3339())
        .execute(&state.storage.pool)
        .await;
    }

    // Stage 4: Re-verify actual installed packages
    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "verifying",
        "阶段 4/4：正在重新校验实际安装版本...",
        Some(90),
        to_install.len() as i64,
        to_install.len() as i64,
        skill_id,
        None,
    )
    .await?;

    let verified_report =
        analyze_skill_dependencies(state, skill_id, version, &skill_dir, strategy_pref).await?;
    let final_status = if verified_report.missing_count == 0 && verified_report.conflict_count == 0 {
        "satisfied"
    } else {
        "missing"
    };
    update_skill_deps_record(state, skill_id, final_status, &verified_report).await?;

    tasks::finish_task_succeeded(
        state,
        task_id,
        &format!(
            "成功安装并验证 {} 个依赖包（目标环境：{}）",
            to_install.len(),
            verified_report.target_env
        ),
    )
    .await?;
    Ok(())
}

async fn update_skill_deps_record(
    state: &AppState,
    skill_id: &str,
    deps_status: &str,
    report: &PythonDependencyReport,
) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE skills SET has_python_scripts = ?, deps_status = ?, deps_report_json = ?, updated_at = ? WHERE skill_id = ?",
    )
    .bind(i64::from(report.has_python_scripts))
    .bind(deps_status)
    .bind(serde_json::to_string(report)?)
    .bind(now)
    .bind(skill_id)
    .execute(&state.storage.pool)
    .await?;
    Ok(())
}

/// Executes a Python 3 script inside a skill directory ONLY via explicit invocation (never on import),
/// enforcing canonicalized path confinement, timeout, output byte limits, and secret-free env vars.
pub async fn execute_skill_script(
    state: &AppState,
    skill_id: &str,
    script_rel_path: &str,
    args: &[String],
    stdin_text: Option<&str>,
) -> AppResult<ScriptExecutionResult> {
    let skill_id = validate_skill_id(skill_id)?;
    if script_rel_path.contains("..") || !script_rel_path.ends_with(".py") {
        return Err(AppError::BadRequest(
            "仅允许执行技能包目录内的 `.py` Python 3 脚本，禁止路径穿越".to_string(),
        ));
    }

    let row = sqlx::query("SELECT version, enabled, env_strategy FROM skills WHERE skill_id = ?")
        .bind(&skill_id)
        .fetch_optional(&state.storage.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;

    if row.try_get::<i64, _>("enabled")? == 0 {
        return Err(AppError::Forbidden(format!("技能 `{skill_id}` 当前已停用")));
    }
    let version: String = row.try_get("version")?;
    let env_strategy: String = row.try_get("env_strategy")?;

    let py_settings = load_python_settings(&state.storage).await;
    let skill_root = clean_canonicalize(state.config.skills_dir().join(&skill_id))
        .map_err(|_| AppError::NotFound("技能文件目录不存在".to_string()))?;
    let target_script = clean_canonicalize(skill_root.join(script_rel_path))
        .map_err(|_| AppError::NotFound(format!("脚本 `{script_rel_path}` 不存在")))?;

    // Strict canonicalized path confinement check
    if !target_script.starts_with(&skill_root) {
        return Err(AppError::Forbidden(
            "安全拦截：脚本路径超出当前技能目录边界".to_string(),
        ));
    }

    let effective_env = match env_strategy.as_str() {
        "isolated" => "isolated",
        "shared" => "shared",
        _ => py_settings.default_env_strategy.as_str(),
    };
    let venv_dir = if effective_env == "isolated" {
        resolve_skill_venv_dir(state, &skill_id, &version)
    } else {
        state.config.shared_env_dir()
    };
    let venv_py = venv_python_path(&venv_dir);
    let (python_exe, env_label) = if venv_has_pip(&venv_py).await {
        (
            venv_py.to_string_lossy().to_string(),
            format!("{effective_env} ({})", venv_dir.display()),
        )
    } else {
        (
            py_settings.python_bin.clone(),
            format!("system ({})", py_settings.python_bin),
        )
    };

    let isolated_tmp = state
        .config
        .tmp_dir()
        .join(format!("run_{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&isolated_tmp)
        .await
        .map_err(|e| AppError::Internal(e.into()))?;

    let started = std::time::Instant::now();
    let mut cmd = Command::new(&python_exe);
    cmd.arg(&target_script)
        .args(args)
        .current_dir(&skill_root)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &isolated_tmp)
        .env("TMPDIR", &isolated_tmp)
        .env("PYTHONUNBUFFERED", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(if stdin_text.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    if !py_settings.allow_script_network {
        cmd.env("NO_PROXY", "*");
        cmd.env("HTTP_PROXY", "http://127.0.0.1:9");
        cmd.env("HTTPS_PROXY", "http://127.0.0.1:9");
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Internal(anyhow!("启动 Python 3 进程失败: {e}")))?;

    if let Some(input_str) = stdin_text {
        if let Some(mut sin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let _ = sin.write_all(input_str.as_bytes()).await;
        }
    }

    let max_bytes = py_settings.max_output_bytes;
    let mut out_reader = child.stdout.take().unwrap().take(max_bytes as u64);
    let mut err_reader = child.stderr.take().unwrap().take(max_bytes as u64);

    let wait_fut = async {
        let mut out_buf = Vec::new();
        let mut err_buf = Vec::new();
        let (_, _, st) = tokio::join!(
            out_reader.read_to_end(&mut out_buf),
            err_reader.read_to_end(&mut err_buf),
            child.wait()
        );
        (out_buf, err_buf, st)
    };

    let (stdout_str, stderr_str, exit_code, timed_out) =
        match tokio::time::timeout(Duration::from_secs(py_settings.script_timeout_sec), wait_fut)
            .await
        {
            Ok((out_b, err_b, Ok(st))) => (
                String::from_utf8_lossy(&out_b).to_string(),
                String::from_utf8_lossy(&err_b).to_string(),
                st.code().unwrap_or(-1),
                false,
            ),
            Ok((out_b, err_b, Err(e))) => (
                String::from_utf8_lossy(&out_b).to_string(),
                format!("{}\n进程错误: {e}", String::from_utf8_lossy(&err_b)),
                -1,
                false,
            ),
            Err(_) => (
                String::new(),
                format!(
                    "执行超时：已超过 {} 秒限制并强制终止子进程",
                    py_settings.script_timeout_sec
                ),
                124,
                true,
            ),
        };

    let _ = tokio::fs::remove_dir_all(&isolated_tmp).await;

    Ok(ScriptExecutionResult {
        skill_id,
        script_path: script_rel_path.to_string(),
        env_used: env_label,
        exit_code,
        duration_ms: started.elapsed().as_millis() as u64,
        stdout: stdout_str,
        stderr: stderr_str,
        timed_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ast_analyzer_excludes_local_packages_and_tests_dir() {
        let tmp = std::env::temp_dir().join(format!("mcp_gw_ast_test_{}", Uuid::new_v4().simple()));
        let scripts_lib = tmp.join("scripts").join("lib");
        let tests_dir = tmp.join("tests");
        tokio::fs::create_dir_all(&scripts_lib).await.unwrap();
        tokio::fs::create_dir_all(&tests_dir).await.unwrap();

        tokio::fs::write(scripts_lib.join("__init__.py"), "").await.unwrap();
        tokio::fs::write(scripts_lib.join("paramiko_client.py"), "import os\nimport paramiko\n")
            .await
            .unwrap();
        tokio::fs::write(
            tmp.join("scripts").join("ssh_exec.py"),
            "import json\nfrom scripts.lib.paramiko_client import paramiko\nfrom lib import paramiko_client\n",
        )
        .await
        .unwrap();
        tokio::fs::write(tests_dir.join("__init__.py"), "").await.unwrap();
        tokio::fs::write(tests_dir.join("support.py"), "class Dummy: pass\n")
            .await
            .unwrap();
        tokio::fs::write(
            tests_dir.join("test_ssh.py"),
            "import pytest\nfrom tests.support import Dummy\n",
        )
        .await
        .unwrap();

        let out = Command::new("python3")
            .arg("-c")
            .arg(AST_ANALYZER_PY)
            .arg(&tmp)
            .output()
            .await
            .unwrap();
        assert!(out.status.success(), "AST script failed: {}", String::from_utf8_lossy(&out.stderr));

        let parsed: AstProbeOutput = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(parsed.third_party_imports, vec!["paramiko".to_string()]);
        assert!(parsed.scripts.contains(&"scripts/ssh_exec.py".to_string()));
        assert!(!parsed.scripts.iter().any(|s| s.starts_with("tests/")));

        let _ = tokio::fs::remove_dir_all(&tmp).await;
    }

    #[tokio::test]
    async fn venv_has_pip_rejects_missing_and_pipless_venv() {
        let tmp = std::env::temp_dir().join(format!("mcp_gw_venv_test_{}", Uuid::new_v4().simple()));
        let py = venv_python_path(&tmp);
        assert!(!venv_has_pip(&py).await);

        let st = Command::new("python3")
            .args(["-m", "venv", "--without-pip"])
            .arg(&tmp)
            .status()
            .await
            .unwrap();
        assert!(st.success());
        assert!(py.exists());
        assert!(!venv_has_pip(&py).await);

        let _ = tokio::fs::remove_dir_all(&tmp).await;
    }
}
