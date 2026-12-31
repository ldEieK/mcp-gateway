export interface ApiResponse<T> {
  code: number
  msg: string
  data: T
}

export interface McpBackend {
  backend_id: string
  display_name: string
  description: string
  usage_hint?: string
  tags: string[]
  transport_type: "http" | "sse" | "stdio" | string
  endpoint_url: string
  command: string
  args: string[]
  has_auth_header: boolean
  has_env_secrets: boolean
  custom_header_keys?: string[]
  protocol_version: string
  negotiated_protocol?: string
  server_info?: string
  server_instructions?: string
  capabilities?: Record<string, unknown>
  passthrough_instructions?: boolean
  timeout_ms: number
  max_retries: number
  concurrency_limit: number
  enabled: boolean
  health_status: "healthy" | "degraded" | "offline" | "unknown" | string
  last_connected_at?: string | null
  last_synced_at?: string | null
  last_error: string
  tool_count: number
  prompt_count?: number
  resource_count?: number
  remote_skill_count?: number
  created_at: string
  updated_at: string
}

export interface UpsertBackendInput {
  backend_id: string
  display_name: string
  description: string
  usage_hint?: string
  passthrough_instructions?: boolean
  tags: string[]
  transport_type: "http" | "sse" | "stdio"
  endpoint_url: string
  command: string
  args: string[]
  auth_header?: string
  clear_auth?: boolean
  custom_headers?: Record<string, string>
  clear_custom_headers?: boolean
  env_vars?: Record<string, string>
  clear_env?: boolean
  protocol_version: string
  timeout_ms: number
  max_retries: number
  concurrency_limit: number
  enabled: boolean
}

export interface TestBackendResult {
  ok: boolean
  latency_ms: number
  protocol_version: string
  negotiated_protocol: string
  server_info: string
  server_instructions?: string
  tool_count: number
  sample_tools: string[]
  prompt_count?: number
  sample_prompts?: string[]
  resource_count?: number
  remote_skill_count?: number
  error?: string | null
}

export interface PromptArgumentDef {
  name: string
  description: string
  required: boolean
}

export interface AggregatedPrompt {
  id: string
  backend_id: string
  backend_display_name: string
  original_name: string
  gateway_name: string
  title: string
  description: string
  arguments: PromptArgumentDef[]
  enabled: boolean
  synced_at: string
}

export interface AggregatedResource {
  id: string
  backend_id: string
  backend_display_name: string
  kind: "resource" | "template" | string
  uri: string
  name: string
  title: string
  description: string
  mime_type: string
  meta: Record<string, unknown>
  synced_at: string
}

export interface AggregatedRemoteSkill {
  id: string
  backend_id: string
  backend_display_name: string
  uri: string
  name: string
  description: string
  version: string
  frontmatter: Record<string, unknown>
  resources: Record<string, unknown>[]
  meta: Record<string, unknown>
  synced_at: string
}

export interface BackendDetailData {
  backend: McpBackend
  rewritten_server_instructions: string
  effective_passthrough_block: string
  tools: AggregatedTool[]
  prompts: AggregatedPrompt[]
  resources: AggregatedResource[]
  remote_skills: AggregatedRemoteSkill[]
}

export interface PromptPreviewResponse {
  backend_id: string
  original_name: string
  gateway_name: string
  raw_result: {
    description?: string
    messages?: {
      role?: string
      content?: { type?: string; text?: string; [k: string]: unknown }
    }[]
    [k: string]: unknown
  }
  rewritten_result: {
    description?: string
    messages?: {
      role?: string
      content?: { type?: string; text?: string; [k: string]: unknown }
    }[]
    [k: string]: unknown
  }
}

export interface BackendImpactPreview {
  backend_id: string
  display_name: string
  affected_tool_count: number
  affected_gateway_tools: string[]
  renamed_preview: { old_gateway_name: string; new_gateway_name: string }[]
  warning: string
}

export interface AggregatedTool {
  id: string
  backend_id: string
  backend_display_name: string
  backend_health: string
  backend_usage_hint?: string
  original_name: string
  gateway_name: string
  description: string
  custom_description?: string
  input_schema: Record<string, unknown>
  enabled: boolean
  synced_at: string
}

export interface ToolCallLog {
  id: string
  request_id: string
  client_name: string
  protocol_version: string
  gateway_tool_name: string
  backend_id: string
  original_tool_name: string
  status: string
  latency_ms: number
  params_redacted: Record<string, unknown>
  error_message: string
  created_at: string
}

export interface SkillValidationIssue {
  severity: "error" | "warning" | "info" | string
  code: string
  message: string
  path?: string | null
}

export interface SkillValidationReport {
  valid: boolean
  spec_version: string
  frontmatter_name: string
  frontmatter_description: string
  license?: string | null
  compatibility?: string | null
  has_scripts_dir: boolean
  has_references_dir: boolean
  has_assets_dir: boolean
  python_scripts: string[]
  issues: SkillValidationIssue[]
  checked_at: string
}

export interface PythonDependencyItem {
  import_name: string
  package_name: string
  version_spec: string
  installed_version?: string | null
  category: "stdlib" | "satisfied" | "missing" | "conflict" | string
  source: string
  conflict_detail?: string | null
}

export interface PythonDependencyReport {
  has_python_scripts: boolean
  script_files: string[]
  declaration_files: string[]
  requires_python?: string | null
  target_env: "none" | "shared" | "isolated" | string
  target_env_path: string
  stdlib_modules: string[]
  items: PythonDependencyItem[]
  missing_count: number
  conflict_count: number
  satisfied_count: number
  dynamic_import_warnings: string[]
  recommend_isolated: boolean
  recommendation_reason: string
  analyzed_at: string
}

export interface SkillRecord {
  skill_id: string
  name: string
  description: string
  version: string
  source_type: "local_dir" | "local_file" | "github" | "builtin" | string
  source_uri: string
  source_branch: string
  source_subdir: string
  upstream_commit: string
  latest_upstream_commit: string
  has_upstream_update: boolean
  visibility: "public" | "authorized" | "private" | string
  validation_status: "valid" | "warning" | "invalid" | string
  validation_report: SkillValidationReport
  enabled: boolean
  file_count: number
  total_bytes: number
  content_sha256: string
  has_python_scripts: boolean
  env_strategy: "inherit" | "shared" | "isolated" | string
  deps_status: "not_applicable" | "satisfied" | "missing" | "conflict" | "installing" | "failed" | string
  deps_report: PythonDependencyReport
  created_at: string
  updated_at: string
}

export interface SkillFileEntry {
  path: string
  is_dir: boolean
  size_bytes: number
  sha256?: string | null
}

export interface SkillVersionEntry {
  id: string
  skill_id: string
  version: string
  source_type: string
  upstream_commit: string
  content_sha256: string
  summary: string
  created_at: string
}

export interface UpstreamDiffPreview {
  skill_id: string
  current_commit: string
  upstream_commit: string
  has_changes: boolean
  current_skill_md: string
  upstream_skill_md: string
  added_files: string[]
  modified_files: string[]
  removed_files: string[]
}

export interface PythonRuntimeOverview {
  python_available: boolean
  python_version: string
  python_bin: string
  default_env_strategy: "shared" | "isolated" | string
  shared_env_initialized: boolean
  shared_env_path: string
  shared_packages: { name: string; version: string }[]
  isolated_envs: {
    dir_name: string
    skill_id?: string | null
    size_bytes: number
    is_orphan: boolean
  }[]
}

export interface ScriptExecutionResult {
  skill_id: string
  script_path: string
  env_used: string
  exit_code: number
  duration_ms: number
  stdout: string
  stderr: string
  timed_out: boolean
}

export interface BackgroundTask {
  id: string
  task_type: string
  target_id: string
  target_name: string
  status: "queued" | "running" | "waiting_confirm" | "succeeded" | "failed" | "cancelled" | "unknown" | string
  stage: string
  stage_message: string
  progress_percent?: number | null
  completed_items: number
  total_items: number
  current_item: string
  logs_text: string
  error_detail: string
  cancellable: boolean
  retryable: boolean
  payload: Record<string, unknown>
  started_at: string
  updated_at: string
  finished_at?: string | null
  archived: boolean
}

export interface ApiTokenView {
  id: string
  name: string
  token_prefix: string
  scopes: string[]
  allowed_skills: string[]
  note: string
  enabled: boolean
  last_used_at?: string | null
  expires_at?: string | null
  created_at: string
}

export interface CreatedTokenResult extends ApiTokenView {
  raw_token: string
}

export interface AuditLogEntry {
  id: string
  actor: string
  action: string
  target_type: string
  target_id: string
  detail: Record<string, unknown>
  created_at: string
}

export interface GatewaySettings {
  require_mcp_token: boolean
  allow_http: boolean
  allowed_origins: string[]
  enabled_protocols: string[]
  session_ttl_secs: number
  default_backend_timeout_ms: number
  global_rate_limit_rpm: number
  public_base_url: string
  gateway_instructions?: string
  expose_skills_as_tools?: boolean
  auto_append_catalog_to_instructions?: boolean
}

export interface PythonRuntimeSettings {
  python_bin: string
  default_env_strategy: "shared" | "isolated" | string
  pypi_index_url: string
  auto_install_on_import: boolean
  script_timeout_sec: number
  max_output_bytes: number
  allow_script_network: boolean
}

export interface DashboardData {
  gateway: {
    mcp_endpoint: string
    mcp_sse_endpoint: string
    skills_discovery_endpoint: string
    well_known_skills_endpoint: string
    enabled_protocols: string[]
    active_mcp_sessions: number
    is_plain_http: boolean
    require_mcp_token: boolean
    admin_auth_enabled: boolean
    allowed_origins: string[]
  }
  stats: {
    total_backends: number
    enabled_backends: number
    healthy_backends: number
    total_tools: number
    total_skills: number
    public_skills: number
    python_skills: number
    total_24h_calls: number
    ok_24h_calls: number
    avg_latency_ms: number
    active_tasks: number
  }
  backends: McpBackend[]
  recent_calls: ToolCallLog[]
  recent_tasks: BackgroundTask[]
}

export interface BackupPreviewReport {
  manifest: {
    format_version: string
    exported_at: string
    export_mode: string
    gateway_version: string
    includes_configs: boolean
    backend_ids: string[]
    skill_ids: string[]
    unbound_secret_refs: string[]
    python_env_locks: {
      skill_id: string
      version: string
      env_strategy: string
      requirements: string[]
    }[]
    files: { path: string; size_bytes: number; sha256: string }[]
  }
  checksum_verified: boolean
  conflicting_backends: string[]
  conflicting_skills: string[]
  warnings: string[]
}

const TOKEN_KEY = "mcp_gateway_admin_token"

export function getSavedAdminToken(): string {
  if (typeof window === "undefined") return ""
  return localStorage.getItem(TOKEN_KEY) || ""
}

export function setSavedAdminToken(token: string) {
  if (typeof window === "undefined") return
  if (token) {
    localStorage.setItem(TOKEN_KEY, token)
  } else {
    localStorage.removeItem(TOKEN_KEY)
  }
}

function buildAuthHeaders(extra?: HeadersInit): Headers {
  const headers = new Headers(extra || {})
  const token = getSavedAdminToken()
  if (token) {
    headers.set("Authorization", `Bearer ${token}`)
  }
  return headers
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const isFormData = init?.body instanceof FormData
  const headers = buildAuthHeaders(init?.headers)
  if (!isFormData && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json")
  }

  const res = await fetch(path, {
    ...init,
    headers,
    credentials: "same-origin",
    cache: "no-store",
  })

  if (
    res.status === 401 &&
    path !== "/api/auth/verify" &&
    path !== "/api/auth/login" &&
    path !== "/api/auth/status"
  ) {
    setSavedAdminToken("")
    if (typeof window !== "undefined") {
      window.dispatchEvent(new CustomEvent("mcp-gateway:auth-required"))
      window.dispatchEvent(new CustomEvent("mobile-chat:auth-required"))
    }
  }

  const json = (await res.json().catch(() => null)) as ApiResponse<T> | null
  if (!res.ok || !json || json.code !== 0) {
    throw new Error(json?.msg || `请求失败 (HTTP ${res.status})`)
  }
  return json.data
}

export const adminApi = {
  getAuthStatus: () =>
    request<{
      auth_required: boolean
      authenticated: boolean
      is_default_password: boolean
    }>("/api/auth/status"),
  login: (password: string) =>
    request<{
      valid: boolean
      authenticated: boolean
      session_token: string
      expires_in: number
      is_default_password: boolean
    }>("/api/auth/login", {
      method: "POST",
      body: JSON.stringify({ password }),
    }),
  verifyToken: (token: string) =>
    request<{ valid: boolean; session_token?: string }>("/api/auth/verify", {
      method: "POST",
      body: JSON.stringify({ token }),
    }),
  logout: () =>
    request<{ logged_out: boolean }>("/api/auth/logout", {
      method: "POST",
    }),
  changeAdminPassword: (currentPassword: string, newPassword: string) =>
    request<{
      updated: boolean
      session_token: string
      is_default_password: boolean
    }>("/api/admin/auth/password", {
      method: "PUT",
      body: JSON.stringify({
        current_password: currentPassword,
        new_password: newPassword,
      }),
    }),

  getDashboard: () => request<DashboardData>("/api/admin/dashboard"),

  // MCP Backends
  listBackends: () => request<McpBackend[]>("/api/admin/backends"),
  getBackendDetail: (backendId: string) =>
    request<BackendDetailData>(
      `/api/admin/backends/${encodeURIComponent(backendId)}/detail`
    ),
  toggleBackendPassthrough: (backendId: string, passthroughInstructions: boolean) =>
    request<{ backend_id: string; passthrough_instructions: boolean }>(
      `/api/admin/backends/${encodeURIComponent(backendId)}/passthrough`,
      {
        method: "PATCH",
        body: JSON.stringify({ passthrough_instructions: passthroughInstructions }),
      }
    ),
  toggleBackendPrompt: (backendId: string, promptId: string, enabled: boolean) =>
    request<{ id: string; backend_id: string; enabled: boolean }>(
      `/api/admin/backends/${encodeURIComponent(backendId)}/prompts/${encodeURIComponent(promptId)}/toggle`,
      {
        method: "PATCH",
        body: JSON.stringify({ enabled }),
      }
    ),
  previewBackendPrompt: (
    backendId: string,
    name: string,
    args: Record<string, string>
  ) =>
    request<PromptPreviewResponse>(
      `/api/admin/backends/${encodeURIComponent(backendId)}/prompts/get`,
      {
        method: "POST",
        body: JSON.stringify({ name, arguments: args }),
      }
    ),
  previewBackendResource: (backendId: string, uri: string) =>
    request<Record<string, unknown>>(
      `/api/admin/backends/${encodeURIComponent(backendId)}/resources/read`,
      {
        method: "POST",
        body: JSON.stringify({ uri }),
      }
    ),
  createBackend: (body: UpsertBackendInput) =>
    request<McpBackend>("/api/admin/backends", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  updateBackend: (backendId: string, body: UpsertBackendInput) =>
    request<McpBackend>(`/api/admin/backends/${encodeURIComponent(backendId)}`, {
      method: "PUT",
      body: JSON.stringify(body),
    }),
  toggleBackend: (backendId: string, enabled: boolean) =>
    request<{ backend_id: string; enabled: boolean }>(
      `/api/admin/backends/${encodeURIComponent(backendId)}/toggle`,
      {
        method: "PATCH",
        body: JSON.stringify({ enabled }),
      }
    ),
  previewBackendImpact: (backendId: string, newBackendId?: string) => {
    const qs = newBackendId ? `?new_backend_id=${encodeURIComponent(newBackendId)}` : ""
    return request<BackendImpactPreview>(
      `/api/admin/backends/${encodeURIComponent(backendId)}/impact${qs}`
    )
  },
  migrateBackendId: (backendId: string, newBackendId: string) =>
    request<McpBackend>(`/api/admin/backends/${encodeURIComponent(backendId)}/migrate-id`, {
      method: "POST",
      body: JSON.stringify({
        new_backend_id: newBackendId,
      }),
    }),
  deleteBackend: (backendId: string) =>
    request<{ deleted: string }>(`/api/admin/backends/${encodeURIComponent(backendId)}`, {
      method: "DELETE",
    }),
  syncBackendTools: (backendId: string) =>
    request<BackgroundTask>(`/api/admin/backends/${encodeURIComponent(backendId)}/sync`, {
      method: "POST",
    }),
  testBackendConnection: (body: UpsertBackendInput) =>
    request<TestBackendResult>("/api/admin/backends/test", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  // Tools
  listTools: () => request<AggregatedTool[]>("/api/admin/tools"),
  toggleTool: (toolId: string, enabled: boolean) =>
    request<{ id: string; enabled: boolean }>(
      `/api/admin/tools/${encodeURIComponent(toolId)}/toggle`,
      {
        method: "PATCH",
        body: JSON.stringify({ enabled }),
      }
    ),
  updateToolDescription: (toolId: string, customDescription: string) =>
    request<{ id: string; custom_description: string }>(
      `/api/admin/tools/${encodeURIComponent(toolId)}/description`,
      {
        method: "PATCH",
        body: JSON.stringify({ custom_description: customDescription }),
      }
    ),
  testCallTool: (gatewayToolName: string, args: Record<string, unknown>) =>
    request<{ request_id: string; result: unknown }>("/api/admin/tools/call", {
      method: "POST",
      body: JSON.stringify({ gateway_tool_name: gatewayToolName, arguments: args }),
    }),
  listToolCalls: () => request<ToolCallLog[]>("/api/admin/tool-calls"),

  // Skills Center
  listSkills: () => request<SkillRecord[]>("/api/admin/skills"),
  getSkill: (skillId: string) =>
    request<SkillRecord>(`/api/admin/skills/${encodeURIComponent(skillId)}`),
  importSkillUpload: (formData: FormData) =>
    request<{ imported_count: number; skills: SkillRecord[] }>(
      "/api/admin/skills/import/upload",
      {
        method: "POST",
        body: formData,
      }
    ),
  importSkillLocalDir: (body: { path: string; conflict_policy: string; visibility: string }) =>
    request<{ imported_count: number; skills: SkillRecord[] }>(
      "/api/admin/skills/import/local-dir",
      {
        method: "POST",
        body: JSON.stringify(body),
      }
    ),
  importSkillGitHub: (body: {
    repo_url: string
    git_ref: string
    subdir: string
    github_token: string
    conflict_policy: string
    visibility: string
  }) =>
    request<BackgroundTask>("/api/admin/skills/import/github", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  updateSkillMeta: (
    skillId: string,
    body: Partial<{
      description: string
      version: string
      visibility: string
      enabled: boolean
      env_strategy: string
    }>
  ) =>
    request<SkillRecord>(`/api/admin/skills/${encodeURIComponent(skillId)}`, {
      method: "PATCH",
      body: JSON.stringify(body),
    }),
  deleteSkill: (skillId: string, deleteVenv: boolean) =>
    request<{ deleted: string }>(
      `/api/admin/skills/${encodeURIComponent(skillId)}?delete_venv=${deleteVenv}`,
      { method: "DELETE" }
    ),
  listSkillFiles: (skillId: string) =>
    request<SkillFileEntry[]>(`/api/admin/skills/${encodeURIComponent(skillId)}/files`),
  readSkillFile: (skillId: string, path: string) =>
    request<{ path: string; size_bytes: number; content: string }>(
      `/api/admin/skills/${encodeURIComponent(skillId)}/file-content?path=${encodeURIComponent(path)}`
    ),
  saveSkillFile: (skillId: string, path: string, content: string) =>
    request<SkillRecord>(`/api/admin/skills/${encodeURIComponent(skillId)}/file-content`, {
      method: "PUT",
      body: JSON.stringify({ path, content }),
    }),
  listSkillVersions: (skillId: string) =>
    request<SkillVersionEntry[]>(`/api/admin/skills/${encodeURIComponent(skillId)}/versions`),
  revalidateSkill: (skillId: string) =>
    request<SkillRecord>(`/api/admin/skills/${encodeURIComponent(skillId)}/revalidate`, {
      method: "POST",
    }),
  checkGitHubDiff: (skillId: string) =>
    request<UpstreamDiffPreview>(
      `/api/admin/skills/${encodeURIComponent(skillId)}/github-diff`,
      { method: "POST" }
    ),
  applyGitHubUpdate: (skillId: string) =>
    request<BackgroundTask>(
      `/api/admin/skills/${encodeURIComponent(skillId)}/github-update`,
      { method: "POST" }
    ),
  downloadSkillExportUrl: (skillId: string) => {
    const tok = getSavedAdminToken()
    const qs = tok ? `?token=${encodeURIComponent(tok)}` : ""
    return `/api/admin/skills/${encodeURIComponent(skillId)}/export${qs}`
  },

  // Python 3 Runtime
  getPythonOverview: () => request<PythonRuntimeOverview>("/api/admin/python/overview"),
  installSkillDeps: (skillId: string, envStrategy?: string) =>
    request<BackgroundTask>(
      `/api/admin/python/skills/${encodeURIComponent(skillId)}/install`,
      {
        method: "POST",
        body: JSON.stringify({ env_strategy: envStrategy }),
      }
    ),
  executeSkillScript: (
    skillId: string,
    body: { script_path: string; args: string[]; stdin_text?: string }
  ) =>
    request<ScriptExecutionResult>(
      `/api/admin/python/skills/${encodeURIComponent(skillId)}/execute`,
      {
        method: "POST",
        body: JSON.stringify(body),
      }
    ),
  cleanupPythonVenvs: (dryRun: boolean) =>
    request<{
      dry_run: boolean
      orphan_count: number
      estimated_freed_bytes: number
      environments: { dir_name: string; skill_id?: string; size_bytes: number }[]
    }>("/api/admin/python/cleanup", {
      method: "POST",
      body: JSON.stringify({ dry_run: dryRun }),
    }),

  // Persistent Tasks
  listTasks: (status?: string) => {
    const qs = status && status !== "all" ? `?status=${encodeURIComponent(status)}` : ""
    return request<BackgroundTask[]>(`/api/admin/tasks${qs}`)
  },
  getTask: (taskId: string) =>
    request<BackgroundTask>(`/api/admin/tasks/${encodeURIComponent(taskId)}`),
  cancelTask: (taskId: string) =>
    request<BackgroundTask>(`/api/admin/tasks/${encodeURIComponent(taskId)}/cancel`, {
      method: "POST",
    }),
  retryTask: (taskId: string) =>
    request<BackgroundTask>(`/api/admin/tasks/${encodeURIComponent(taskId)}/retry`, {
      method: "POST",
    }),
  archiveTask: (taskId: string, archived = true) =>
    request<BackgroundTask>(`/api/admin/tasks/${encodeURIComponent(taskId)}/archive`, {
      method: "POST",
      body: JSON.stringify({ archived }),
    }),
  archiveCompletedTasks: () =>
    request<{ archived_count: number }>("/api/admin/tasks/archive-completed", {
      method: "POST",
    }),

  // Access Control
  listTokens: () => request<ApiTokenView[]>("/api/admin/tokens"),
  createToken: (body: {
    name: string
    scopes: string[]
    allowed_skills: string[]
    note: string
    expires_at?: string
  }) =>
    request<CreatedTokenResult>("/api/admin/tokens", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  toggleToken: (tokenId: string, enabled: boolean) =>
    request<{ id: string; enabled: boolean }>(
      `/api/admin/tokens/${encodeURIComponent(tokenId)}`,
      {
        method: "PATCH",
        body: JSON.stringify({ enabled }),
      }
    ),
  deleteToken: (tokenId: string) =>
    request<{ deleted: string }>(`/api/admin/tokens/${encodeURIComponent(tokenId)}`, {
      method: "DELETE",
    }),
  listAuditLogs: () => request<AuditLogEntry[]>("/api/admin/audit-logs"),

  // System Settings & Backup
  getSettings: () =>
    request<{
      gateway: GatewaySettings
      python: PythonRuntimeSettings
      data_dir: string
      admin_auth_enabled: boolean
      is_default_password?: boolean
      default_gateway_instructions?: string
    }>("/api/admin/settings"),
  getInstructionsPreview: () =>
    request<{
      effective_instructions: string
      default_template: string
    }>("/api/admin/settings/instructions-preview"),
  saveGatewaySettings: (body: GatewaySettings) =>
    request<GatewaySettings>("/api/admin/settings/gateway", {
      method: "PUT",
      body: JSON.stringify(body),
    }),
  savePythonSettings: (body: PythonRuntimeSettings) =>
    request<PythonRuntimeSettings>("/api/admin/settings/python", {
      method: "PUT",
      body: JSON.stringify(body),
    }),
  restartServer: () =>
    request<{ restarting: boolean; message: string }>("/api/admin/system/restart", {
      method: "POST",
    }),
  exportBackupBlob: async (body: {
    mode: string
    backend_ids?: string[]
    skill_ids?: string[]
  }): Promise<{ filename: string; blob: Blob }> => {
    const headers = buildAuthHeaders({ "Content-Type": "application/json" })
    const res = await fetch("/api/admin/backup/export", {
      method: "POST",
      headers,
      credentials: "same-origin",
      body: JSON.stringify(body),
    })
    if (!res.ok) {
      const err = await res.json().catch(() => null)
      throw new Error(err?.msg || `导出备份失败 (HTTP ${res.status})`)
    }
    const cd = res.headers.get("Content-Disposition") || ""
    const match = cd.match(/filename="([^"]+)"/)
    const filename = match ? match[1] : `mcp_gateway_backup_${body.mode}.zip`
    const blob = await res.blob()
    return { filename, blob }
  },
  previewBackup: (file: File) => {
    const fd = new FormData()
    fd.append("file", file)
    return request<BackupPreviewReport>("/api/admin/backup/preview", {
      method: "POST",
      body: fd,
    })
  },
  restoreBackup: (file: File, overwrite: boolean) => {
    const fd = new FormData()
    fd.append("file", file)
    fd.append("overwrite", String(overwrite))
    return request<{
      format_version: string
      restored_backends: number
      restored_skills: number
      skipped_items: string[]
      unbound_secret_refs: string[]
    }>("/api/admin/backup/restore", {
      method: "POST",
      body: fd,
    })
  },
}
