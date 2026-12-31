"use client"

import { useEffect, useState } from "react"
import { PageLayout, DataTable } from "@/components/shared"
import {
  CodeViewer,
  GlassButton,
  GlassDrawer,
  GlassInput,
  GlassModal,
  GlassSelect,
  GlassSwitch,
  GlassTextarea,
  GlassToast,
} from "@/components/glass"
import {
  adminApi,
  AggregatedPrompt,
  BackendDetailData,
  BackendImpactPreview,
  McpBackend,
  PromptPreviewResponse,
  TestBackendResult,
  UpsertBackendInput,
} from "@/lib/api"
import {
  Server,
  RefreshCw,
  Edit,
  Trash2,
  CheckCircle2,
  AlertTriangle,
  ArrowRightLeft,
  Plus,
  X,
  Eye,
  EyeOff,
  KeyRound,
  PlugZap,
  Loader2,
  Copy,
  Check,
  AlertCircle,
  Sparkles,
  Wrench,
  FileText,
  Layers,
  Play,
  ChevronDown,
  ChevronRight,
  Search,
  Send,
} from "lucide-react"

interface HeaderRow {
  id: string
  key: string
  value: string
  secret: boolean
  revealed?: boolean
}

type DetailTabKey = "prompts" | "tools" | "resources" | "protocol"

const AUTH_HEADER_PRESETS = [
  { id: "bearer", label: "Bearer Token", key: "Authorization", value: "Bearer ", secret: true },
  { id: "api-key", label: "X-API-Key", key: "X-API-Key", value: "", secret: true },
  { id: "basic", label: "Basic Auth", key: "Authorization", value: "Basic ", secret: true },
  { id: "custom", label: "自定义请求头", key: "", value: "", secret: false },
] as const

function createDefaultBearerRows(): HeaderRow[] {
  return [
    {
      id: `hdr_${Date.now()}_0`,
      key: "Authorization",
      value: "Bearer ",
      secret: true,
      revealed: true,
    },
  ]
}

function isEmptyPresetValue(val: string): boolean {
  const t = val.trim()
  return t === "" || t === "Bearer" || t === "Basic"
}

function formatHealthStatus(status: string): { label: string; cls: string } {
  switch (status) {
    case "healthy":
      return { label: "健康", cls: "bg-emerald-500/20 text-emerald-300" }
    case "offline":
      return { label: "离线", cls: "bg-red-500/20 text-red-300" }
    case "degraded":
      return { label: "降级", cls: "bg-amber-500/20 text-amber-300" }
    default:
      return { label: "未检测", cls: "bg-white/10 text-[var(--text-secondary)]" }
  }
}

function guessSampleArgValue(argName: string): string {
  const lower = argName.toLowerCase()
  if (lower.includes("repositories")) {
    return "https://github.com/owner/repo-a, https://github.com/owner/repo-b"
  }
  if (lower.includes("url") || lower.includes("repo")) {
    return "https://github.com/owner/repo"
  }
  if (lower.includes("issue") || lower.includes("pull") || lower.includes("pr")) {
    return "42"
  }
  if (lower === "ref" || lower.includes("branch")) {
    return "main"
  }
  if (lower.includes("feature") || lower.includes("change")) {
    return "实现后端详情抽屉与技能提示透传"
  }
  if (lower.includes("focus")) {
    return "security and edge cases"
  }
  return ""
}

const EMPTY_FORM: UpsertBackendInput = {
  backend_id: "",
  display_name: "",
  description: "",
  usage_hint: "",
  passthrough_instructions: true,
  tags: [],
  transport_type: "http",
  endpoint_url: "http://127.0.0.1:3001/mcp",
  command: "",
  args: [],
  auth_header: "",
  clear_auth: false,
  custom_headers: {},
  clear_custom_headers: false,
  env_vars: {},
  clear_env: false,
  protocol_version: "auto",
  timeout_ms: 30000,
  max_retries: 1,
  concurrency_limit: 16,
  enabled: true,
}

export default function BackendsPage() {
  const [backends, setBackends] = useState<McpBackend[]>([])
  const [loading, setLoading] = useState(true)
  const [search, setSearch] = useState("")
  const [filterHealth, setFilterHealth] = useState("全部")
  const [notice, setNotice] = useState<string | null>(null)

  const [modalOpen, setModalOpen] = useState(false)
  const [editing, setEditing] = useState<McpBackend | null>(null)
  const [form, setForm] = useState<UpsertBackendInput>(EMPTY_FORM)
  const [headerRows, setHeaderRows] = useState<HeaderRow[]>(createDefaultBearerRows)
  const [argsText, setArgsText] = useState("")
  const [envText, setEnvText] = useState("")
  const [saving, setSaving] = useState(false)
  const [testing, setTesting] = useState(false)
  const [testResult, setTestResult] = useState<TestBackendResult | null>(null)
  const [copiedTestError, setCopiedTestError] = useState(false)
  const [showJsonPreview, setShowJsonPreview] = useState(false)
  const [syncingIds, setSyncingIds] = useState<Record<string, boolean>>({})
  const [errorDetailTarget, setErrorDetailTarget] = useState<McpBackend | null>(null)

  // Backend Detail Drawer state
  const [detailTarget, setDetailTarget] = useState<McpBackend | null>(null)
  const [detailData, setDetailData] = useState<BackendDetailData | null>(null)
  const [detailLoading, setDetailLoading] = useState(false)
  const [detailTab, setDetailTab] = useState<DetailTabKey>("prompts")
  const [toolSearch, setToolSearch] = useState("")
  const [expandedToolSchemas, setExpandedToolSchemas] = useState<Record<string, boolean>>({})

  // Interactive Prompt & Resource live preview inside Detail Drawer
  const [expandedPromptId, setExpandedPromptId] = useState<string | null>(null)
  const [promptArgsMap, setPromptArgsMap] = useState<Record<string, Record<string, string>>>({})
  const [promptPreviewLoading, setPromptPreviewLoading] = useState<string | null>(null)
  const [promptPreviewResults, setPromptPreviewResults] = useState<
    Record<string, PromptPreviewResponse>
  >({})
  const [promptPreviewErrors, setPromptPreviewErrors] = useState<Record<string, string>>({})

  const [resourcePreviewLoading, setResourcePreviewLoading] = useState<string | null>(null)
  const [resourcePreviewMap, setResourcePreviewMap] = useState<Record<string, string>>({})

  // Delete & ID migration impact preview modals
  const [deleteTarget, setDeleteTarget] = useState<McpBackend | null>(null)
  const [impactPreview, setImpactPreview] = useState<BackendImpactPreview | null>(null)
  const [migrateTarget, setMigrateTarget] = useState<McpBackend | null>(null)
  const [newBackendId, setNewBackendId] = useState("")

  const load = async () => {
    setLoading(true)
    try {
      const list = await adminApi.listBackends()
      setBackends(list)
    } catch (e) {
      setNotice(`加载后端列表失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
  }, [])

  const fetchBackendDetail = async (backendId: string, silent = false) => {
    if (!silent) setDetailLoading(true)
    try {
      const res = await adminApi.getBackendDetail(backendId)
      setDetailData(res)
      setDetailTarget(res.backend)
    } catch (e) {
      setNotice(`加载后端详情失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      if (!silent) setDetailLoading(false)
    }
  }

  const openDetail = (b: McpBackend) => {
    setDetailTarget(b)
    setDetailData(null)
    setDetailTab("prompts")
    setToolSearch("")
    setExpandedToolSchemas({})
    setExpandedPromptId(null)
    setPromptPreviewErrors({})
    fetchBackendDetail(b.backend_id)
  }

  const closeDetail = () => {
    setDetailTarget(null)
    setDetailData(null)
  }

  const openCreate = () => {
    setEditing(null)
    setForm({ ...EMPTY_FORM })
    setHeaderRows(createDefaultBearerRows())
    setArgsText("")
    setEnvText("")
    setTestResult(null)
    setShowJsonPreview(false)
    setModalOpen(true)
  }

  const openEdit = (b: McpBackend) => {
    setEditing(b)
    setForm({
      backend_id: b.backend_id,
      display_name: b.display_name,
      description: b.description,
      usage_hint: b.usage_hint || "",
      passthrough_instructions: b.passthrough_instructions !== false,
      tags: b.tags,
      transport_type:
        b.transport_type === "stdio" ? "stdio" : b.transport_type === "sse" ? "sse" : "http",
      endpoint_url: b.endpoint_url,
      command: b.command,
      args: b.args,
      auth_header: "",
      clear_auth: false,
      custom_headers: {},
      clear_custom_headers: false,
      env_vars: {},
      clear_env: false,
      protocol_version: b.protocol_version,
      timeout_ms: b.timeout_ms,
      max_retries: b.max_retries,
      concurrency_limit: b.concurrency_limit,
      enabled: b.enabled,
    })
    const existingKeys = b.custom_header_keys || []
    if (existingKeys.length > 0) {
      setHeaderRows(
        existingKeys.map((k, idx) => ({
          id: `hdr_edit_${idx}_${Date.now()}`,
          key: k,
          value: k.toLowerCase() === "authorization" ? "Bearer " : "",
          secret: true,
          revealed: true,
        }))
      )
    } else {
      setHeaderRows(createDefaultBearerRows())
    }
    setArgsText(b.args.join(" "))
    setEnvText("")
    setTestResult(null)
    setShowJsonPreview(false)
    setModalOpen(true)
  }

  const addHeaderPreset = (presetId: (typeof AUTH_HEADER_PRESETS)[number]["id"]) => {
    const preset = AUTH_HEADER_PRESETS.find((p) => p.id === presetId)
    if (!preset) return
    setHeaderRows((prev) => [
      ...prev,
      {
        id: `hdr_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
        key: preset.key,
        value: preset.value,
        secret: preset.secret,
        revealed: true,
      },
    ])
  }

  const updateHeaderRow = (id: string, patch: Partial<HeaderRow>) => {
    setHeaderRows((prev) => prev.map((r) => (r.id === id ? { ...r, ...patch } : r)))
  }

  const removeHeaderRow = (id: string) => {
    setHeaderRows((prev) => prev.filter((r) => r.id !== id))
  }

  const buildPayload = (): UpsertBackendInput => {
    const parsedEnv: Record<string, string> = {}
    envText
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean)
      .forEach((line) => {
        const idx = line.indexOf("=")
        if (idx > 0) {
          parsedEnv[line.slice(0, idx).trim()] = line.slice(idx + 1).trim()
        }
      })

    const customHeaders: Record<string, string> = {}
    let authHeaderValue = ""
    if (
      (form.transport_type === "http" || form.transport_type === "sse") &&
      !form.clear_custom_headers
    ) {
      for (const row of headerRows) {
        const k = row.key.trim()
        if (!k || isEmptyPresetValue(row.value)) continue
        const v = row.value.trim()
        customHeaders[k] = v
        if (k.toLowerCase() === "authorization") {
          authHeaderValue = v
        }
      }
    }

    return {
      ...form,
      auth_header: authHeaderValue,
      clear_auth: Boolean(form.clear_custom_headers),
      custom_headers: customHeaders,
      clear_custom_headers: Boolean(form.clear_custom_headers),
      args: argsText
        .split(/\s+/)
        .map((s) => s.trim())
        .filter(Boolean),
      env_vars: parsedEnv,
    }
  }

  const handleTestConnection = async () => {
    setTesting(true)
    setTestResult(null)
    setCopiedTestError(false)
    try {
      const payload = buildPayload()
      const res = await adminApi.testBackendConnection(payload)
      setTestResult(res)
    } catch (e) {
      setTestResult({
        ok: false,
        latency_ms: 0,
        protocol_version: form.protocol_version,
        negotiated_protocol: "",
        server_info: "",
        tool_count: 0,
        sample_tools: [],
        error: e instanceof Error ? e.message : String(e),
      })
    } finally {
      setTesting(false)
    }
  }

  const handleSave = async () => {
    setSaving(true)
    try {
      const payload = buildPayload()
      if (editing) {
        const updated = await adminApi.updateBackend(editing.backend_id, payload)
        setNotice(`已更新后端「${payload.display_name}」`)
        if (detailTarget && detailTarget.backend_id === editing.backend_id) {
          fetchBackendDetail(updated.backend_id, true)
        }
      } else {
        await adminApi.createBackend(payload)
        setNotice(`已注册后端「${payload.backend_id}」，可点击同步按钮发现远端工具与附带技能提示`)
      }
      setModalOpen(false)
      load()
    } catch (e) {
      setNotice(`保存失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSaving(false)
    }
  }

  const handleSync = async (b: McpBackend, openTasksPanel = true) => {
    if (syncingIds[b.backend_id]) return
    setSyncingIds((prev) => ({ ...prev, [b.backend_id]: true }))
    try {
      const task = await adminApi.syncBackendTools(b.backend_id)
      setNotice(`已发起后端握手与工具/技能提示发现任务 (${task.id})`)
      if (openTasksPanel) {
        window.dispatchEvent(new CustomEvent("mcp-gateway:open-tasks"))
      }
      // Poll task completion briefly so list & open drawer refresh automatically
      for (let i = 0; i < 12; i++) {
        await new Promise((r) => setTimeout(r, 900))
        try {
          const cur = await adminApi.getTask(task.id)
          if (cur.status !== "queued" && cur.status !== "running") {
            break
          }
        } catch {
          break
        }
      }
      await load()
      if (detailTarget && detailTarget.backend_id === b.backend_id) {
        await fetchBackendDetail(b.backend_id, true)
      }
    } catch (e) {
      setNotice(`触发同步失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSyncingIds((prev) => ({ ...prev, [b.backend_id]: false }))
    }
  }

  const handleTogglePassthrough = async (b: McpBackend, nextChecked: boolean) => {
    try {
      await adminApi.toggleBackendPassthrough(b.backend_id, nextChecked)
      setNotice(
        `${nextChecked ? "已开启" : "已关闭"}后端「${b.display_name}」原生指令与附带提示前端透传`
      )
      load()
      if (detailTarget && detailTarget.backend_id === b.backend_id) {
        fetchBackendDetail(b.backend_id, true)
      }
    } catch (e) {
      setNotice(`更新透传设置失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const toggleExpandPrompt = (p: AggregatedPrompt) => {
    if (expandedPromptId === p.id) {
      setExpandedPromptId(null)
      return
    }
    setExpandedPromptId(p.id)
    setPromptArgsMap((prev) => {
      if (prev[p.id]) return prev
      const defaults: Record<string, string> = {}
      for (const arg of p.arguments) {
        defaults[arg.name] = arg.required ? guessSampleArgValue(arg.name) : ""
      }
      return { ...prev, [p.id]: defaults }
    })
  }

  const runPromptPreview = async (backendId: string, p: AggregatedPrompt) => {
    setPromptPreviewLoading(p.id)
    setPromptPreviewErrors((prev) => {
      const next = { ...prev }
      delete next[p.id]
      return next
    })
    try {
      const args = promptArgsMap[p.id] || {}
      const res = await adminApi.previewBackendPrompt(backendId, p.original_name, args)
      setPromptPreviewResults((prev) => ({ ...prev, [p.id]: res }))
    } catch (e) {
      setPromptPreviewErrors((prev) => ({
        ...prev,
        [p.id]: e instanceof Error ? e.message : String(e),
      }))
    } finally {
      setPromptPreviewLoading(null)
    }
  }

  const runResourcePreview = async (backendId: string, uri: string) => {
    if (resourcePreviewMap[uri]) {
      setResourcePreviewMap((prev) => {
        const next = { ...prev }
        delete next[uri]
        return next
      })
      return
    }
    setResourcePreviewLoading(uri)
    try {
      const res = await adminApi.previewBackendResource(backendId, uri)
      const contents = Array.isArray((res as { contents?: unknown[] }).contents)
        ? ((res as { contents: Record<string, unknown>[] }).contents)
        : [res]
      const textChunk = contents
        .map((item) =>
          typeof item.text === "string" ? item.text : JSON.stringify(item, null, 2)
        )
        .join("\n\n")
      setResourcePreviewMap((prev) => ({ ...prev, [uri]: textChunk }))
    } catch (e) {
      setNotice(`读取远端资源失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setResourcePreviewLoading(null)
    }
  }

  const openDeletePreview = async (b: McpBackend) => {
    setDeleteTarget(b)
    setImpactPreview(null)
    try {
      const p = await adminApi.previewBackendImpact(b.backend_id)
      setImpactPreview(p)
    } catch (e) {
      setNotice(`加载影响预览失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const confirmDelete = async () => {
    if (!deleteTarget) return
    setSaving(true)
    try {
      await adminApi.deleteBackend(deleteTarget.backend_id)
      setNotice(`已删除后端「${deleteTarget.backend_id}」及其聚合工具`)
      if (detailTarget?.backend_id === deleteTarget.backend_id) {
        closeDetail()
      }
      setDeleteTarget(null)
      load()
    } catch (e) {
      setNotice(`删除失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSaving(false)
    }
  }

  const openMigratePreview = async (b: McpBackend) => {
    setMigrateTarget(b)
    setNewBackendId(`${b.backend_id}-v2`)
    try {
      const p = await adminApi.previewBackendImpact(b.backend_id, `${b.backend_id}-v2`)
      setImpactPreview(p)
    } catch {
      setImpactPreview(null)
    }
  }

  const refreshMigratePreview = async (nextId: string) => {
    setNewBackendId(nextId)
    if (!migrateTarget || !nextId.trim()) return
    try {
      const p = await adminApi.previewBackendImpact(migrateTarget.backend_id, nextId.trim())
      setImpactPreview(p)
    } catch {
      // ignore validation error while typing
    }
  }

  const confirmMigrateId = async () => {
    if (!migrateTarget) return
    setSaving(true)
    try {
      await adminApi.migrateBackendId(migrateTarget.backend_id, newBackendId.trim())
      setNotice(`后端 ID 已更新为 ${newBackendId.trim()}，工具与提示模板前缀已同步刷新`)
      setMigrateTarget(null)
      load()
    } catch (e) {
      setNotice(`ID 迁移失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSaving(false)
    }
  }

  const filtered = backends.filter((b) => {
    const q = search.trim().toLowerCase()
    const matchQ =
      !q ||
      b.backend_id.toLowerCase().includes(q) ||
      b.display_name.toLowerCase().includes(q) ||
      b.endpoint_url.toLowerCase().includes(q)
    const matchH =
      filterHealth === "全部" ||
      (filterHealth === "健康" && b.health_status === "healthy") ||
      (filterHealth === "异常/离线" && b.health_status !== "healthy")
    return matchQ && matchH
  })

  const totalPromptsAndSkills = backends.reduce(
    (acc, b) =>
      acc +
      (b.prompt_count || 0) +
      (b.remote_skill_count || 0) +
      (b.server_instructions ? 1 : 0),
    0
  )

  const previewHeaders: Record<string, string> = {}
  if (form.transport_type === "http" || form.transport_type === "sse") {
    for (const row of headerRows) {
      const k = row.key.trim()
      if (!k) continue
      if (isEmptyPresetValue(row.value)) {
        if (editing?.custom_header_keys?.some((ek) => ek.toLowerCase() === k.toLowerCase())) {
          previewHeaders[k] = "<已加密保留>"
        }
      } else {
        const trimmed = row.value.trim()
        if (trimmed.startsWith("Bearer ")) {
          previewHeaders[k] = "Bearer ••••••••"
        } else if (trimmed.startsWith("Basic ")) {
          previewHeaders[k] = "Basic ••••••••"
        } else {
          previewHeaders[k] = "••••••••"
        }
      }
    }
  }

  const activeDetailBackend = detailData?.backend || detailTarget
  const filteredDetailTools = (detailData?.tools || []).filter((t) => {
    const q = toolSearch.trim().toLowerCase()
    if (!q) return true
    return (
      t.gateway_name.toLowerCase().includes(q) ||
      t.original_name.toLowerCase().includes(q) ||
      (t.custom_description || t.description).toLowerCase().includes(q)
    )
  })

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 mt-6">
        <PageLayout
          stats={[
            {
              title: "已注册后端",
              value: backends.length,
              subtitle: "点击任意行查看工具与技能提示详情",
              icon: Server,
            },
            {
              title: "健康在线",
              value: backends.filter((b) => b.health_status === "healthy").length,
              subtitle: "协议握手正常",
              icon: CheckCircle2,
            },
            {
              title: "已同步工具数",
              value: backends.reduce((acc, b) => acc + b.tool_count, 0),
              subtitle: "前缀无冲突聚合",
              icon: Wrench,
            },
            {
              title: "附带指令与技能提示",
              value: totalPromptsAndSkills,
              subtitle: "自动透传前端客户端",
              icon: Sparkles,
            },
          ]}
          searchPlaceholder="搜索 backend_id、显示名称或连接地址..."
          searchValue={search}
          onSearchChange={setSearch}
          filterGroups={[{ label: "健康状态", options: ["全部", "健康", "异常/离线"] }]}
          selectedFilter={filterHealth}
          onFilterSelect={setFilterHealth}
          extraActions={
            <GlassButton size="sm" onClick={load} disabled={loading}>
              <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} /> 刷新
            </GlassButton>
          }
          addButtonLabel="新增 MCP 后端"
          onAddClick={openCreate}
        >
          <DataTable
            loading={loading}
            loadingText="正在同步下游 MCP 后端列表..."
            emptyText="尚未接入任何下游 MCP Server，点击右上角「新增 MCP 后端」开始聚合"
            data={filtered.map((b) => ({ ...b, id: b.backend_id }))}
            onRowClick={(b) => openDetail(b)}
            columns={[
              {
                key: "backend_id",
                header: "后端标识 / 显示名称",
                className: "w-[24%]",
                render: (b) => (
                  <div className="space-y-0.5 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-mono font-semibold text-white">{b.backend_id}</span>
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/10 text-sky-300 uppercase font-mono">
                        {b.transport_type}
                      </span>
                      {b.server_info && (
                        <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/[0.06] text-[var(--text-tertiary)] font-mono truncate max-w-[140px]">
                          {b.server_info}
                        </span>
                      )}
                    </div>
                    <p className="text-xs text-[var(--text-tertiary)] truncate">{b.display_name}</p>
                    {b.description && (
                      <p className="text-[11px] text-[var(--text-muted)] truncate">
                        {b.description}
                      </p>
                    )}
                  </div>
                ),
              },
              {
                key: "endpoint",
                header: "连接入口与协议",
                className: "w-[25%]",
                render: (b) => (
                  <div className="space-y-0.5 min-w-0">
                    <p className="font-mono text-xs text-[var(--text-secondary)] truncate">
                      {b.transport_type === "stdio"
                        ? `${b.command} ${b.args.join(" ")}`
                        : b.endpoint_url}
                    </p>
                    <p className="text-[11px] text-[var(--text-muted)] tabular-nums truncate">
                      MCP{" "}
                      {b.protocol_version === "auto"
                        ? b.negotiated_protocol
                          ? `自动 (${b.negotiated_protocol})`
                          : "自动协商"
                        : b.protocol_version}{" "}
                      · 超时 {b.timeout_ms}ms · 并发 {b.concurrency_limit}
                      {b.custom_header_keys && b.custom_header_keys.length > 0
                        ? ` · ${b.custom_header_keys.length} 个鉴权头`
                        : b.has_auth_header
                          ? " · 已绑鉴权头"
                          : ""}
                    </p>
                  </div>
                ),
              },
              {
                key: "health",
                header: "健康、工具与附带技能提示",
                className: "w-[26%]",
                render: (b) => {
                  const health = formatHealthStatus(b.health_status)
                  const hasAttachedHints =
                    Boolean(b.server_instructions) ||
                    Boolean(b.usage_hint) ||
                    (b.prompt_count || 0) > 0 ||
                    (b.remote_skill_count || 0) > 0
                  return (
                    <div className="space-y-1.5 min-w-0">
                      <div className="flex items-center gap-1.5 flex-wrap">
                        <span
                          className={`inline-flex items-center px-2 py-0.5 rounded-full text-[11px] font-medium ${health.cls}`}
                        >
                          {health.label}
                        </span>
                        <span className="text-xs font-medium tabular-nums text-white">
                          {b.tool_count} 个工具
                        </span>
                        {(b.prompt_count || 0) > 0 && (
                          <span className="inline-flex items-center px-1.5 py-0.5 rounded bg-purple-500/20 text-purple-200 text-[11px] tabular-nums">
                            {b.prompt_count} 个提示模板
                          </span>
                        )}
                        {(b.remote_skill_count || 0) > 0 && (
                          <span className="inline-flex items-center px-1.5 py-0.5 rounded bg-teal-500/20 text-teal-200 text-[11px] tabular-nums">
                            {b.remote_skill_count} 个附带技能
                          </span>
                        )}
                        {b.server_instructions && (
                          <span className="inline-flex items-center px-1.5 py-0.5 rounded bg-sky-500/20 text-sky-200 text-[11px]">
                            含原生指令
                          </span>
                        )}
                        {(b.resource_count || 0) > 0 && (
                          <span className="inline-flex items-center px-1.5 py-0.5 rounded bg-white/10 text-[var(--text-secondary)] text-[11px] tabular-nums">
                            {b.resource_count} 个资源
                          </span>
                        )}
                      </div>
                      {b.last_error ? (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation()
                            setErrorDetailTarget(b)
                          }}
                          title="点击查看完整错误详情"
                          className="group flex items-center gap-1.5 max-w-full text-left cursor-pointer"
                        >
                          <span className="text-[11px] text-red-300/90 group-hover:text-red-200 truncate">
                            {b.last_error}
                          </span>
                          <span className="shrink-0 text-[10px] px-1.5 py-0.5 rounded bg-red-500/20 text-red-200 group-hover:bg-red-500/35 transition-colors">
                            查看报错
                          </span>
                        </button>
                      ) : (
                        <div className="flex items-center gap-2 text-[11px] text-[var(--text-muted)] truncate">
                          <span>
                            前缀: <span className="font-mono text-white/75">{b.backend_id}_*</span>
                          </span>
                          {hasAttachedHints && (
                            <span
                              className={
                                b.passthrough_instructions !== false
                                  ? "text-emerald-300/90"
                                  : "text-amber-300/80"
                              }
                            >
                              ·{" "}
                              {b.passthrough_instructions !== false
                                ? "已透传前端"
                                : "透传已暂停"}
                            </span>
                          )}
                        </div>
                      )}
                    </div>
                  )
                },
              },
              {
                key: "enabled",
                header: "启用",
                className: "w-[7%]",
                render: (b) => (
                  <div onClick={(e) => e.stopPropagation()} className="inline-flex">
                    <GlassSwitch
                      compact
                      checked={b.enabled}
                      onCheckedChange={async (checked) => {
                        await adminApi.toggleBackend(b.backend_id, checked)
                        setNotice(`${checked ? "已启用" : "已停用"}后端 ${b.backend_id}`)
                        load()
                      }}
                    />
                  </div>
                ),
              },
              {
                key: "actions",
                header: "操作",
                className: "w-[18%] text-right",
                render: (b) => {
                  const isSyncing = Boolean(syncingIds[b.backend_id])
                  return (
                    <div className="inline-flex items-center justify-end gap-1">
                      <button
                        type="button"
                        onClick={() => openDetail(b)}
                        title="查看后端详情（工具清单、原生指令与附带技能提示）"
                        className="inline-flex items-center gap-1 px-2 py-1 rounded-lg bg-sky-500/15 hover:bg-sky-500/25 text-sky-200 text-xs transition-colors cursor-pointer"
                      >
                        <Eye className="w-3.5 h-3.5" />
                        <span>详情</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => handleSync(b)}
                        disabled={isSyncing}
                        title={
                          isSyncing
                            ? "正在同步..."
                            : "测试连接并同步工具、原生指令与附带技能提示"
                        }
                        className={`p-1.5 rounded-lg transition-all duration-150 cursor-pointer active:scale-90 ${
                          isSyncing
                            ? "bg-emerald-500/25 text-emerald-200 cursor-wait"
                            : "hover:bg-emerald-500/20 text-emerald-300"
                        }`}
                      >
                        <RefreshCw className={`w-4 h-4 ${isSyncing ? "animate-spin" : ""}`} />
                      </button>
                      <button
                        type="button"
                        onClick={() => openEdit(b)}
                        title="编辑后端配置"
                        className="p-1.5 rounded-lg hover:bg-white/10 text-white/80 active:scale-90 transition-all duration-150 cursor-pointer"
                      >
                        <Edit className="w-4 h-4" />
                      </button>
                      <button
                        type="button"
                        onClick={() => openMigratePreview(b)}
                        title="变更 backend_id 工具命名空间前缀"
                        className="p-1.5 rounded-lg hover:bg-amber-500/20 text-amber-300 active:scale-90 transition-all duration-150 cursor-pointer"
                      >
                        <ArrowRightLeft className="w-4 h-4" />
                      </button>
                      <button
                        type="button"
                        onClick={() => openDeletePreview(b)}
                        title="查看影响并删除后端"
                        className="p-1.5 rounded-lg hover:bg-red-500/20 text-red-400 active:scale-90 transition-all duration-150 cursor-pointer"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  )
                },
              },
            ]}
          />
        </PageLayout>
      </div>

      {/* 下游 MCP 后端全量详情抽屉：查看工具数、原生指令、附带 Prompt / 远端技能及前端透传预览 */}
      <GlassDrawer
        isOpen={Boolean(detailTarget)}
        onClose={closeDetail}
        size="xl"
        title={
          activeDetailBackend
            ? `${activeDetailBackend.display_name}`
            : "MCP 后端详情"
        }
        badge={
          activeDetailBackend ? (
            <div className="inline-flex items-center gap-1.5 flex-wrap">
              <span className="px-2 py-0.5 rounded bg-white/10 text-white text-xs font-mono">
                {activeDetailBackend.backend_id}
              </span>
              <span className="px-1.5 py-0.5 rounded bg-sky-500/20 text-sky-300 text-[11px] uppercase font-mono">
                {activeDetailBackend.transport_type}
              </span>
              <span
                className={`px-2 py-0.5 rounded-full text-[11px] font-medium ${
                  formatHealthStatus(activeDetailBackend.health_status).cls
                }`}
              >
                {formatHealthStatus(activeDetailBackend.health_status).label}
              </span>
            </div>
          ) : null
        }
        subtitle={
          activeDetailBackend
            ? `${
                activeDetailBackend.transport_type === "stdio"
                  ? `${activeDetailBackend.command} ${activeDetailBackend.args.join(" ")}`
                  : activeDetailBackend.endpoint_url
              }${
                activeDetailBackend.server_info
                  ? ` · 服务端 ${activeDetailBackend.server_info}`
                  : ""
              }${
                activeDetailBackend.negotiated_protocol
                  ? ` · 协商协议 ${activeDetailBackend.negotiated_protocol}`
                  : ""
              }`
            : undefined
        }
        footer={
          activeDetailBackend ? (
            <div className="flex flex-wrap items-center justify-between gap-2.5 w-full">
              <div className="text-xs text-[var(--text-muted)]">
                {activeDetailBackend.last_synced_at
                  ? `最近同步：${new Date(activeDetailBackend.last_synced_at).toLocaleString("zh-CN")}`
                  : "尚未执行同步，点击右侧「重新同步能力」拉取最新详情"}
              </div>
              <div className="flex items-center gap-2">
                <GlassButton
                  size="sm"
                  onClick={() => handleSync(activeDetailBackend, false)}
                  disabled={Boolean(syncingIds[activeDetailBackend.backend_id])}
                >
                  <RefreshCw
                    className={`w-3.5 h-3.5 ${
                      syncingIds[activeDetailBackend.backend_id] ? "animate-spin" : ""
                    }`}
                  />
                  {syncingIds[activeDetailBackend.backend_id]
                    ? "正在探测同步..."
                    : "重新同步能力"}
                </GlassButton>
                <GlassButton
                  size="sm"
                  onClick={() => {
                    const target = activeDetailBackend
                    openEdit(target)
                  }}
                >
                  <Edit className="w-3.5 h-3.5" /> 编辑配置
                </GlassButton>
                <GlassButton size="sm" variant="primary" onClick={closeDetail}>
                  关闭
                </GlassButton>
              </div>
            </div>
          ) : undefined
        }
      >
        {detailLoading && !detailData ? (
          <div className="py-20 flex flex-col items-center justify-center gap-3">
            <Loader2 className="w-6 h-6 text-theme animate-spin" />
            <span className="text-xs text-[var(--text-tertiary)]">
              正在加载后端工具清单、原生指令与附带技能提示...
            </span>
          </div>
        ) : detailData ? (
          <div className="space-y-5">
            {/* 顶部 4 维核心能力与透传开关概览卡片 */}
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3">
              <div className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-1">
                <span className="text-xs text-[var(--text-muted)] block">聚合工具总数</span>
                <div className="flex items-baseline gap-2">
                  <span className="text-xl font-semibold text-white tabular-nums">
                    {detailData.tools.length}
                  </span>
                  <span className="text-xs text-emerald-300 tabular-nums">
                    {detailData.tools.filter((t) => t.enabled).length} 个已启用
                  </span>
                </div>
                <span className="text-[11px] text-[var(--text-tertiary)] block">
                  前缀 <span className="font-mono text-white/80">{detailData.backend.backend_id}_*</span>
                </span>
              </div>

              <div className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-1">
                <span className="text-xs text-[var(--text-muted)] block">附带技能提示 / 模板</span>
                <div className="flex items-baseline gap-2">
                  <span className="text-xl font-semibold text-purple-200 tabular-nums">
                    {detailData.prompts.length + detailData.remote_skills.length}
                  </span>
                  <span className="text-xs text-[var(--text-tertiary)] tabular-nums">
                    {detailData.prompts.length} 模板 · {detailData.remote_skills.length} 技能
                  </span>
                </div>
                <span className="text-[11px] text-[var(--text-tertiary)] block">
                  支持 <span className="font-mono">prompts/get</span> 实时调用
                </span>
              </div>

              <div className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-1">
                <span className="text-xs text-[var(--text-muted)] block">下游原生介绍指令</span>
                <div className="flex items-baseline gap-2">
                  <span className="text-xl font-semibold text-sky-200 tabular-nums">
                    {detailData.backend.server_instructions
                      ? `${detailData.backend.server_instructions.length}`
                      : "0"}
                  </span>
                  <span className="text-xs text-[var(--text-tertiary)]">
                    {detailData.backend.server_instructions ? "字符已捕获" : "下游未提供"}
                  </span>
                </div>
                <span className="text-[11px] text-[var(--text-tertiary)] block">
                  工具引用自动重写为前缀名
                </span>
              </div>

              <div className="p-3.5 rounded-xl bg-emerald-500/[0.07] border border-emerald-500/25 space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-emerald-200">透传至前端客户端</span>
                  <GlassSwitch
                    compact
                    checked={detailData.backend.passthrough_instructions !== false}
                    onCheckedChange={(checked) =>
                      handleTogglePassthrough(detailData.backend, checked)
                    }
                  />
                </div>
                <p className="text-[11px] text-emerald-100/75 leading-snug">
                  {detailData.backend.passthrough_instructions !== false
                    ? "已开启：原生指令、Prompt 模板与资源自动透传至前端 AI"
                    : "已关闭：仅暴露聚合工具，不透传附带指令与 Prompt"}
                </p>
              </div>
            </div>

            {/* 详情分栏标签页 */}
            <div className="flex flex-wrap items-center gap-1.5 border-b border-white/[0.08] pb-2.5">
              {(
                [
                  {
                    key: "prompts",
                    label: `附带技能提示与前端透传 (${
                      detailData.prompts.length +
                      detailData.remote_skills.length +
                      (detailData.backend.server_instructions ? 1 : 0)
                    })`,
                    icon: Sparkles,
                  },
                  {
                    key: "tools",
                    label: `聚合工具清单 (${detailData.tools.length})`,
                    icon: Wrench,
                  },
                  {
                    key: "resources",
                    label: `附带资源与模板 (${detailData.resources.length})`,
                    icon: Layers,
                  },
                  {
                    key: "protocol",
                    label: "协议握手与能力声明",
                    icon: FileText,
                  },
                ] as const
              ).map((tab) => {
                const Icon = tab.icon
                const active = detailTab === tab.key
                return (
                  <button
                    key={tab.key}
                    type="button"
                    onClick={() => setDetailTab(tab.key)}
                    className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors cursor-pointer ${
                      active
                        ? "bg-[rgba(var(--theme-primary-rgb),0.22)] text-white border border-[rgba(var(--theme-primary-rgb),0.45)]"
                        : "bg-white/[0.03] hover:bg-white/[0.07] text-[var(--text-tertiary)] hover:text-white border border-transparent"
                    }`}
                  >
                    <Icon className="w-3.5 h-3.5" />
                    <span className="tabular-nums">{tab.label}</span>
                  </button>
                )
              })}
            </div>

            {/* Tab 1: 附带技能提示与前端透传 */}
            {detailTab === "prompts" && (
              <div className="space-y-5">
                {/* 1. 下游 MCP 原生指令 (initialize.result.instructions) */}
                <div className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <Sparkles className="w-4 h-4 text-sky-300 shrink-0" />
                      <h3 className="text-sm font-semibold text-white">
                        下游 MCP 后端原生指令与介绍（<span className="font-mono text-xs">initialize.instructions</span>）
                      </h3>
                    </div>
                    {detailData.backend.server_instructions ? (
                      <span className="text-[11px] px-2 py-0.5 rounded-full bg-sky-500/20 text-sky-200">
                        已自动重写工具前缀并透传
                      </span>
                    ) : (
                      <span className="text-[11px] px-2 py-0.5 rounded-full bg-white/10 text-[var(--text-muted)]">
                        该后端握手未返回 instructions
                      </span>
                    )}
                  </div>

                  {detailData.backend.server_instructions ? (
                    <div className="space-y-3">
                      <div className="space-y-1.5">
                        <span className="text-xs text-emerald-300 font-medium block">
                          网关透传给前端的版本（已自动将裸工具名对齐为{" "}
                          <span className="font-mono">{detailData.backend.backend_id}_*</span> 前缀，防止与网关其他工具混淆）：
                        </span>
                        <div className="p-3 rounded-lg bg-emerald-500/[0.06] border border-emerald-500/20 text-xs text-white/90 whitespace-pre-wrap break-words leading-relaxed">
                          {detailData.rewritten_server_instructions}
                        </div>
                      </div>

                      {detailData.rewritten_server_instructions !==
                        detailData.backend.server_instructions && (
                        <div className="space-y-1">
                          <span className="text-[11px] text-[var(--text-muted)] block">
                            下游服务端原始返回原文：
                          </span>
                          <div className="p-2.5 rounded-lg bg-black/30 border border-white/[0.06] text-xs text-[var(--text-tertiary)] whitespace-pre-wrap break-words">
                            {detailData.backend.server_instructions}
                          </div>
                        </div>
                      )}
                    </div>
                  ) : (
                    <p className="text-xs text-[var(--text-muted)]">
                      该下游 MCP 服务在 <span className="font-mono">initialize</span> 握手中未附带服务端级{" "}
                      <span className="font-mono">instructions</span> 字段；你可通过下方的「网关补充路由提示」为其补充调用指引。
                    </p>
                  )}
                </div>

                {/* 2. 网关管理员补充路由提示 (usage_hint) */}
                <div className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <h3 className="text-sm font-semibold text-white">
                      网关补充路由提示（管理员自定义）
                    </h3>
                    <button
                      type="button"
                      onClick={() => openEdit(detailData.backend)}
                      className="inline-flex items-center gap-1 text-xs text-theme hover:underline cursor-pointer"
                    >
                      <Edit className="w-3.5 h-3.5" /> 编辑提示词
                    </button>
                  </div>
                  {detailData.backend.usage_hint ? (
                    <div className="p-3 rounded-lg bg-black/30 border border-white/[0.06] text-xs text-white/90 whitespace-pre-wrap break-words">
                      {detailData.backend.usage_hint}
                    </div>
                  ) : (
                    <p className="text-xs text-[var(--text-muted)]">
                      暂未配置网关补充路由提示，可点击右上角「编辑提示词」添加。
                    </p>
                  )}
                </div>

                {/* 3. 下游附带 Prompt 技能模板 (prompts/list + prompts/get) */}
                <div className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <Send className="w-4 h-4 text-purple-300 shrink-0" />
                      <h3 className="text-sm font-semibold text-white tabular-nums">
                        下游附带 Prompt 技能模板（{detailData.prompts.length} 个）
                      </h3>
                    </div>
                    <span className="text-[11px] text-[var(--text-muted)]">
                      同时通过 <span className="font-mono">prompts/list</span>、<span className="font-mono">prompts/get</span> 与内置 <span className="font-mono">prompts_get</span> 工具透传前端
                    </span>
                  </div>

                  {detailData.prompts.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">
                      该下游 MCP 服务未声明任何附带 <span className="font-mono">prompts/list</span> 模板。
                    </p>
                  ) : (
                    <div className="space-y-2.5">
                      {detailData.prompts.map((p) => {
                        const isExpanded = expandedPromptId === p.id
                        const previewRes = promptPreviewResults[p.id]
                        const previewErr = promptPreviewErrors[p.id]
                        const isRendering = promptPreviewLoading === p.id
                        const curArgs = promptArgsMap[p.id] || {}

                        return (
                          <div
                            key={p.id}
                            className="rounded-xl border border-white/[0.08] bg-black/25 p-3.5 space-y-2.5"
                          >
                            <div className="flex flex-wrap items-start justify-between gap-3">
                              <div className="space-y-1 min-w-0 flex-1">
                                <div className="flex items-center gap-2 flex-wrap">
                                  <span className="font-mono text-xs font-semibold text-purple-200">
                                    {p.gateway_name}
                                  </span>
                                  {p.title && (
                                    <span className="text-xs font-medium text-white">
                                      {p.title}
                                    </span>
                                  )}
                                  <span className="text-[11px] px-1.5 py-0.5 rounded bg-white/[0.07] text-[var(--text-muted)]">
                                    原名: <span className="font-mono">{p.original_name}</span>
                                  </span>
                                </div>
                                {p.description && (
                                  <p className="text-xs text-[var(--text-secondary)] leading-relaxed">
                                    {p.description}
                                  </p>
                                )}
                                {p.arguments.length > 0 && (
                                  <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                                    <span className="text-[11px] text-[var(--text-muted)]">
                                      参数：
                                    </span>
                                    {p.arguments.map((arg) => (
                                      <span
                                        key={arg.name}
                                        title={arg.description}
                                        className={`inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] ${
                                          arg.required
                                            ? "bg-amber-500/15 text-amber-200 border border-amber-500/25"
                                            : "bg-white/[0.06] text-[var(--text-tertiary)]"
                                        }`}
                                      >
                                        <span className="font-mono">{arg.name}</span>
                                        <span>{arg.required ? "(必填)" : "(可选)"}</span>
                                      </span>
                                    ))}
                                  </div>
                                )}
                              </div>

                              <div className="flex items-center gap-2.5 shrink-0">
                                <button
                                  type="button"
                                  onClick={() => toggleExpandPrompt(p)}
                                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-purple-500/15 hover:bg-purple-500/25 text-purple-200 text-xs transition-colors cursor-pointer"
                                >
                                  {isExpanded ? (
                                    <ChevronDown className="w-3.5 h-3.5" />
                                  ) : (
                                    <ChevronRight className="w-3.5 h-3.5" />
                                  )}
                                  <span>查看提示词内容</span>
                                </button>
                                <GlassSwitch
                                  compact
                                  checked={p.enabled}
                                  onCheckedChange={async (checked) => {
                                    await adminApi.toggleBackendPrompt(
                                      detailData.backend.backend_id,
                                      p.id,
                                      checked
                                    )
                                    setNotice(
                                      `${checked ? "已启用" : "已停用"}提示模板 ${p.gateway_name}`
                                    )
                                    fetchBackendDetail(detailData.backend.backend_id, true)
                                  }}
                                />
                              </div>
                            </div>

                            {isExpanded && (
                              <div className="pt-2.5 border-t border-white/[0.08] space-y-3">
                                {p.arguments.length > 0 && (
                                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                                    {p.arguments.map((arg) => (
                                      <div key={arg.name} className="space-y-1">
                                        <label className="block text-[11px] text-[var(--text-tertiary)]">
                                          <span className="font-mono text-white/90">{arg.name}</span>{" "}
                                          {arg.required ? (
                                            <span className="text-amber-300">(必填)</span>
                                          ) : (
                                            <span>(可选)</span>
                                          )}
                                          {arg.description ? ` — ${arg.description}` : ""}
                                        </label>
                                        <GlassInput
                                          value={curArgs[arg.name] ?? ""}
                                          placeholder={
                                            guessSampleArgValue(arg.name) || `输入 ${arg.name}`
                                          }
                                          onChange={(e) =>
                                            setPromptArgsMap((prev) => ({
                                              ...prev,
                                              [p.id]: {
                                                ...(prev[p.id] || {}),
                                                [arg.name]: e.target.value,
                                              },
                                            }))
                                          }
                                          className="h-8 text-xs font-mono"
                                        />
                                      </div>
                                    ))}
                                  </div>
                                )}

                                <div className="flex items-center justify-between gap-2">
                                  <span className="text-[11px] text-[var(--text-muted)]">
                                    向后端实时发送 <span className="font-mono">prompts/get</span> 请求以预览其生成的完整提示消息：
                                  </span>
                                  <GlassButton
                                    size="sm"
                                    variant="primary"
                                    disabled={isRendering}
                                    onClick={() =>
                                      runPromptPreview(detailData.backend.backend_id, p)
                                    }
                                  >
                                    {isRendering ? (
                                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                                    ) : (
                                      <Play className="w-3.5 h-3.5" />
                                    )}
                                    {isRendering ? "正在获取..." : "实时渲染提示词"}
                                  </GlassButton>
                                </div>

                                {previewErr && (
                                  <div className="p-2.5 rounded-lg bg-red-500/15 border border-red-500/30 text-xs text-red-200 break-words">
                                    {previewErr}
                                  </div>
                                )}

                                {previewRes && (
                                  <div className="space-y-2">
                                    <span className="text-[11px] text-emerald-300 font-medium block">
                                      前端收到的完整透传消息内容（{previewRes.rewritten_result.messages?.length || 0} 条消息）：
                                    </span>
                                    {(previewRes.rewritten_result.messages || []).map(
                                      (msg, mIdx) => (
                                        <div
                                          key={mIdx}
                                          className="rounded-lg bg-black/40 border border-white/[0.08] p-3 space-y-1.5"
                                        >
                                          <span className="inline-block text-[10px] px-1.5 py-0.5 rounded bg-sky-500/20 text-sky-200 uppercase font-mono">
                                            {msg.role || "user"}
                                          </span>
                                          <pre className="text-xs text-white/90 whitespace-pre-wrap break-words leading-relaxed">
                                            {typeof msg.content?.text === "string"
                                              ? msg.content.text
                                              : JSON.stringify(msg.content, null, 2)}
                                          </pre>
                                        </div>
                                      )
                                    )}
                                  </div>
                                )}
                              </div>
                            )}
                          </div>
                        )
                      })}
                    </div>
                  )}
                </div>

                {/* 4. 下游附带 SEP-2640 远端技能 (skills/list) */}
                {detailData.remote_skills.length > 0 && (
                  <div className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-3">
                    <div className="flex items-center justify-between gap-2">
                      <h3 className="text-sm font-semibold text-white tabular-nums">
                        下游附带 SEP-2640 远端技能（{detailData.remote_skills.length} 个）
                      </h3>
                      <span className="text-[11px] text-teal-300">
                        已透传至 <span className="font-mono">skills/list</span>、<span className="font-mono">skills/get</span> 与 <span className="font-mono">resources/read</span>
                      </span>
                    </div>
                    <div className="space-y-2.5">
                      {detailData.remote_skills.map((sk) => {
                        const loadedContent = resourcePreviewMap[sk.uri]
                        const isReading = resourcePreviewLoading === sk.uri
                        return (
                          <div
                            key={sk.id}
                            className="rounded-xl border border-white/[0.08] bg-black/25 p-3.5 space-y-2"
                          >
                            <div className="flex flex-wrap items-start justify-between gap-2">
                              <div className="space-y-1 min-w-0 flex-1">
                                <div className="flex items-center gap-2 flex-wrap">
                                  <span className="font-mono text-xs font-semibold text-teal-200">
                                    {sk.name}
                                  </span>
                                  {sk.version && (
                                    <span className="text-[11px] px-1.5 py-0.5 rounded bg-teal-500/20 text-teal-200 font-mono">
                                      v{sk.version}
                                    </span>
                                  )}
                                  <span className="text-[11px] text-[var(--text-muted)] tabular-nums">
                                    包含 {sk.resources.length} 个附属资源文件
                                  </span>
                                </div>
                                <p className="text-[11px] font-mono text-[var(--text-muted)] break-all">
                                  {sk.uri}
                                </p>
                                {sk.description && (
                                  <p className="text-xs text-[var(--text-secondary)] leading-relaxed">
                                    {sk.description}
                                  </p>
                                )}
                              </div>
                              <GlassButton
                                size="sm"
                                disabled={isReading}
                                onClick={() =>
                                  runResourcePreview(detailData.backend.backend_id, sk.uri)
                                }
                              >
                                {isReading ? (
                                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                                ) : (
                                  <FileText className="w-3.5 h-3.5" />
                                )}
                                {loadedContent ? "收起 SKILL.md" : "读取远端 SKILL.md"}
                              </GlassButton>
                            </div>
                            {loadedContent && (
                              <CodeViewer
                                language="text"
                                filename={`${sk.name}-SKILL.md`}
                                maxHeight="360px"
                                defaultWrap
                                code={loadedContent}
                              />
                            )}
                          </div>
                        )
                      })}
                    </div>
                  </div>
                )}

                {/* 5. 前端实际接收的握手透传指令片段预览 */}
                <div className="rounded-xl border border-emerald-500/25 bg-emerald-500/[0.04] p-4 space-y-2.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h3 className="text-sm font-semibold text-emerald-200">
                      前端客户端实际接收透传片段预览
                    </h3>
                    <span className="text-[11px] text-emerald-200/80">
                      自动汇总进网关 <span className="font-mono">initialize.result.instructions</span>
                    </span>
                  </div>
                  {detailData.effective_passthrough_block ? (
                    <CodeViewer
                      language="text"
                      filename={`${detailData.backend.backend_id}-passthrough.md`}
                      maxHeight="260px"
                      defaultWrap
                      code={detailData.effective_passthrough_block}
                    />
                  ) : (
                    <p className="text-xs text-[var(--text-muted)]">
                      {detailData.backend.passthrough_instructions === false
                        ? "当前后端已关闭前端透传开关。"
                        : "当前后端暂无原生指令、路由提示或附带 Prompt 模板。"}
                    </p>
                  )}
                </div>
              </div>
            )}

            {/* Tab 2: 聚合工具清单 */}
            {detailTab === "tools" && (
              <div className="space-y-3.5">
                <div className="relative">
                  <Search className="w-4 h-4 text-[var(--text-muted)] absolute left-3.5 top-1/2 -translate-y-1/2 pointer-events-none" />
                  <GlassInput
                    value={toolSearch}
                    onChange={(e) => setToolSearch(e.target.value)}
                    placeholder={`在 ${detailData.tools.length} 个工具中搜索名称或功能介绍...`}
                    className="pl-9 text-xs"
                  />
                </div>

                {filteredDetailTools.length === 0 ? (
                  <div className="py-12 text-center text-xs text-[var(--text-muted)]">
                    未找到匹配的工具
                  </div>
                ) : (
                  <div className="space-y-2">
                    {filteredDetailTools.map((t) => {
                      const propsObj =
                        (t.input_schema?.properties as Record<string, unknown> | undefined) || {}
                      const propNames = Object.keys(propsObj)
                      const reqNames = Array.isArray(t.input_schema?.required)
                        ? (t.input_schema.required as string[])
                        : []
                      const schemaOpen = Boolean(expandedToolSchemas[t.id])
                      const effDesc = t.custom_description?.trim() || t.description

                      return (
                        <div
                          key={t.id}
                          className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-3.5 space-y-2"
                        >
                          <div className="flex flex-wrap items-start justify-between gap-3">
                            <div className="space-y-1 min-w-0 flex-1">
                              <div className="flex items-center gap-2 flex-wrap">
                                <span className="font-mono text-xs font-semibold text-sky-300">
                                  {t.gateway_name}
                                </span>
                                <span className="text-[11px] px-1.5 py-0.5 rounded bg-white/[0.06] text-[var(--text-muted)]">
                                  原名: <span className="font-mono">{t.original_name}</span>
                                </span>
                                {t.custom_description?.trim() && (
                                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-200">
                                    含自定义提示覆盖
                                  </span>
                                )}
                                <span className="text-[11px] text-[var(--text-muted)] tabular-nums">
                                  {propNames.length} 个参数
                                  {reqNames.length > 0 ? ` (${reqNames.length} 必填)` : ""}
                                </span>
                              </div>
                              <p className="text-xs text-[var(--text-secondary)] whitespace-pre-wrap break-words leading-relaxed">
                                {effDesc || "（下游未提供工具描述）"}
                              </p>
                            </div>

                            <div className="flex items-center gap-2.5 shrink-0">
                              <button
                                type="button"
                                onClick={() =>
                                  setExpandedToolSchemas((prev) => ({
                                    ...prev,
                                    [t.id]: !prev[t.id],
                                  }))
                                }
                                className="text-xs text-[var(--text-tertiary)] hover:text-white px-2 py-1 rounded bg-white/[0.05] hover:bg-white/[0.1] transition-colors cursor-pointer"
                              >
                                {schemaOpen ? "收起参数" : "参数结构"}
                              </button>
                              <GlassSwitch
                                compact
                                checked={t.enabled}
                                onCheckedChange={async (checked) => {
                                  await adminApi.toggleTool(t.id, checked)
                                  setNotice(
                                    `${checked ? "已启用" : "已停用"}工具 ${t.gateway_name}`
                                  )
                                  fetchBackendDetail(detailData.backend.backend_id, true)
                                }}
                              />
                            </div>
                          </div>

                          {schemaOpen && (
                            <CodeViewer
                              language="json"
                              filename={`${t.gateway_name}-schema.json`}
                              maxHeight="260px"
                              defaultWrap
                              code={JSON.stringify(t.input_schema, null, 2)}
                            />
                          )}
                        </div>
                      )
                    })}
                  </div>
                )}
              </div>
            )}

            {/* Tab 3: 附带资源与模板 */}
            {detailTab === "resources" && (
              <div className="space-y-2.5">
                {detailData.resources.length === 0 ? (
                  <div className="py-12 rounded-xl border border-dashed border-white/[0.1] text-center text-xs text-[var(--text-muted)]">
                    该下游 MCP 服务未声明任何 <span className="font-mono">resources/list</span> 或{" "}
                    <span className="font-mono">resources/templates/list</span> 资源。
                  </div>
                ) : (
                  detailData.resources.map((r) => {
                    const isTemplate = r.kind === "template"
                    const loaded = resourcePreviewMap[r.uri]
                    const isReading = resourcePreviewLoading === r.uri
                    return (
                      <div
                        key={r.id}
                        className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-3.5 space-y-2"
                      >
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="space-y-1 min-w-0 flex-1">
                            <div className="flex items-center gap-2 flex-wrap">
                              <span
                                className={`text-[11px] px-2 py-0.5 rounded font-medium ${
                                  isTemplate
                                    ? "bg-amber-500/20 text-amber-200"
                                    : "bg-sky-500/20 text-sky-200"
                                }`}
                              >
                                {isTemplate ? "URI 模板" : "静态资源"}
                              </span>
                              <span className="text-xs font-medium text-white">
                                {r.title || r.name || r.uri}
                              </span>
                              {r.mime_type && (
                                <span className="text-[11px] px-1.5 py-0.5 rounded bg-white/[0.06] text-[var(--text-muted)] font-mono">
                                  {r.mime_type}
                                </span>
                              )}
                            </div>
                            <p className="text-xs font-mono text-sky-300/90 break-all">{r.uri}</p>
                            {r.description && (
                              <p className="text-xs text-[var(--text-secondary)]">
                                {r.description}
                              </p>
                            )}
                          </div>
                          {!isTemplate && (
                            <GlassButton
                              size="sm"
                              disabled={isReading}
                              onClick={() =>
                                runResourcePreview(detailData.backend.backend_id, r.uri)
                              }
                            >
                              {isReading ? (
                                <Loader2 className="w-3.5 h-3.5 animate-spin" />
                              ) : (
                                <Eye className="w-3.5 h-3.5" />
                              )}
                              {loaded ? "收起内容" : "读取内容"}
                            </GlassButton>
                          )}
                        </div>
                        {loaded && (
                          <CodeViewer
                            language={r.mime_type.includes("json") ? "json" : "text"}
                            filename={r.name || "resource"}
                            maxHeight="300px"
                            defaultWrap
                            code={loaded}
                          />
                        )}
                      </div>
                    )
                  })
                )}
              </div>
            )}

            {/* Tab 4: 协议握手与能力声明 */}
            {detailTab === "protocol" && (
              <div className="space-y-4">
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 text-xs">
                  <div className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-1">
                    <span className="text-[var(--text-muted)] block">下游服务标识 (serverInfo)</span>
                    <span className="font-mono text-white block">
                      {detailData.backend.server_info || "未上报"}
                    </span>
                  </div>
                  <div className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-1">
                    <span className="text-[var(--text-muted)] block">配置策略 / 实际协商版本</span>
                    <span className="text-white block">
                      <span className="font-mono">{detailData.backend.protocol_version}</span> →{" "}
                      <span className="font-mono text-emerald-300">
                        {detailData.backend.negotiated_protocol || "待握手"}
                      </span>
                    </span>
                  </div>
                  <div className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-1">
                    <span className="text-[var(--text-muted)] block">超时 / 并发隔离上限</span>
                    <span className="text-white tabular-nums block">
                      {detailData.backend.timeout_ms} ms · 并发 {detailData.backend.concurrency_limit} · 重试 {detailData.backend.max_retries}
                    </span>
                  </div>
                </div>

                <div className="space-y-1.5">
                  <span className="text-xs font-medium text-[var(--text-secondary)] block">
                    下游服务端握手声明 Capabilities 原始结构
                  </span>
                  <CodeViewer
                    language="json"
                    filename={`${detailData.backend.backend_id}-capabilities.json`}
                    maxHeight="360px"
                    defaultWrap
                    code={JSON.stringify(detailData.backend.capabilities || {}, null, 2)}
                  />
                </div>
              </div>
            )}
          </div>
        ) : null}
      </GlassDrawer>

      {/* 新增 / 编辑后端侧边抽屉：复杂多分区配置采用宽幅侧滑抽屉，舒展分组、禁止点击遮罩误关 */}
      <GlassDrawer
        isOpen={modalOpen}
        onClose={() => setModalOpen(false)}
        closeOnBackdrop={false}
        zIndexClass="z-[100]"
        size="xl"
        title={editing ? `编辑 MCP 后端 · ${editing.backend_id}` : "新增下游 MCP 后端"}
        subtitle="自动发现下游工具、服务端原有 instructions 与附带 Prompt 模板，并按前缀无损透传给前端客户端"
        badge={
          <span className="px-2 py-0.5 rounded bg-sky-500/15 border border-sky-500/30 text-sky-200 text-xs">
            前缀预览: <span className="font-mono">{form.backend_id.trim() || "example"}_*</span>
          </span>
        }
        footer={
          <div className="flex flex-wrap items-center justify-between gap-3 w-full">
            <GlassButton
              variant="default"
              onClick={handleTestConnection}
              disabled={testing || saving}
            >
              {testing ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" /> 正在握手探测...
                </>
              ) : (
                <>
                  <PlugZap className="w-4 h-4 text-emerald-300" /> 测试连接与能力发现
                </>
              )}
            </GlassButton>
            <div className="flex items-center gap-2.5">
              <GlassButton variant="ghost" onClick={() => setModalOpen(false)}>
                取消
              </GlassButton>
              <GlassButton variant="primary" onClick={handleSave} disabled={saving}>
                {saving ? "保存中..." : "保存后端配置"}
              </GlassButton>
            </div>
          </div>
        }
      >
        <div className="space-y-5">
          {/* 实时连接测试结果反馈区（触发测试后直接置顶展示） */}
          {testResult && (
            <div
              className={`rounded-2xl border p-4 space-y-2.5 ${
                testResult.ok
                  ? "bg-emerald-500/10 border-emerald-500/30"
                  : "bg-red-500/10 border-red-500/35"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-medium flex-wrap">
                  {testResult.ok ? (
                    <>
                      <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
                      <span className="text-emerald-200 tabular-nums">
                        握手成功 · {testResult.latency_ms}ms · 发现 {testResult.tool_count} 个工具
                        {(testResult.prompt_count || 0) > 0
                          ? ` · ${testResult.prompt_count} 个附带提示模板`
                          : ""}
                        {(testResult.remote_skill_count || 0) > 0
                          ? ` · ${testResult.remote_skill_count} 个附带技能`
                          : ""}
                        {(testResult.resource_count || 0) > 0
                          ? ` · ${testResult.resource_count} 个资源`
                          : ""}
                      </span>
                    </>
                  ) : (
                    <>
                      <AlertCircle className="w-4 h-4 text-red-400 shrink-0" />
                      <span className="text-red-200 tabular-nums">
                        连接测试失败{testResult.latency_ms > 0 ? ` (${testResult.latency_ms}ms)` : ""}
                      </span>
                    </>
                  )}
                </div>
                {!testResult.ok && testResult.error && (
                  <button
                    type="button"
                    onClick={() => {
                      navigator.clipboard.writeText(testResult.error || "")
                      setCopiedTestError(true)
                      setTimeout(() => setCopiedTestError(false), 1800)
                    }}
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-xs bg-white/10 hover:bg-white/20 text-white/90 transition-colors cursor-pointer"
                  >
                    {copiedTestError ? (
                      <>
                        <Check className="w-3.5 h-3.5 text-emerald-300" /> 已复制
                      </>
                    ) : (
                      <>
                        <Copy className="w-3.5 h-3.5" /> 复制完整报错
                      </>
                    )}
                  </button>
                )}
              </div>

              {testResult.ok ? (
                <div className="space-y-2 text-xs text-emerald-100/85">
                  {testResult.server_info && (
                    <p className="text-xs text-emerald-200/85">
                      服务端标识：<span className="font-mono">{testResult.server_info}</span>（协商协议{" "}
                      <span className="font-mono">
                        {testResult.negotiated_protocol || testResult.protocol_version}
                      </span>
                      ）
                    </p>
                  )}
                  {testResult.server_instructions && (
                    <div className="p-2.5 rounded-xl bg-black/25 border border-emerald-500/20 text-xs text-emerald-100/90 whitespace-pre-wrap break-words leading-relaxed">
                      检测到下游原有指令：{testResult.server_instructions}
                    </div>
                  )}
                  {testResult.sample_prompts && testResult.sample_prompts.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="text-xs text-purple-200">检测到附带 Prompt 模板：</span>
                      {testResult.sample_prompts.map((pName) => (
                        <span
                          key={pName}
                          className="px-2 py-0.5 rounded bg-purple-500/25 text-purple-100 font-mono text-xs"
                        >
                          {pName}
                        </span>
                      ))}
                    </div>
                  )}
                  {testResult.sample_tools.length > 0 && (
                    <div className="flex flex-wrap gap-1.5 pt-0.5">
                      {testResult.sample_tools.map((toolName) => (
                        <span
                          key={toolName}
                          className="px-2 py-0.5 rounded bg-emerald-500/20 text-emerald-200 font-mono text-xs"
                        >
                          {toolName}
                        </span>
                      ))}
                      {testResult.tool_count > testResult.sample_tools.length && (
                        <span className="px-2 py-0.5 text-xs text-emerald-200/70 tabular-nums">
                          +{testResult.tool_count - testResult.sample_tools.length} 更多
                        </span>
                      )}
                    </div>
                  )}
                </div>
              ) : (
                <pre className="text-xs font-mono text-red-200 whitespace-pre-wrap break-all bg-black/30 rounded-xl p-3 max-h-48 overflow-y-auto select-text">
                  {testResult.error || "未知连接错误"}
                </pre>
              )}
            </div>
          )}

          {/* 分区一：基础标识与协议连接 */}
          <div className="rounded-2xl border border-white/[0.08] bg-white/[0.025] p-5 space-y-4">
            <div className="flex items-center justify-between gap-2">
              <h3 className="text-sm font-semibold text-white">1. 基础标识与连接入口</h3>
              <span className="text-xs text-[var(--text-muted)]">
                对外工具命名：<span className="font-mono text-white/80">{form.backend_id.trim() || "backend"}_{"{tool_name}"}</span>
              </span>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <div>
                <label className="block text-xs text-theme mb-1.5">
                  后端唯一标识 / 工具前缀 (<span className="font-mono">backend_id</span>)
                </label>
                <GlassInput
                  placeholder="如：github / har / cloud-harness"
                  value={form.backend_id}
                  onChange={(e) => setForm({ ...form, backend_id: e.target.value.toLowerCase() })}
                />
                {editing && form.backend_id.trim() !== editing.backend_id && (
                  <p className="mt-1.5 text-xs text-amber-300/90">
                    保存后将把前缀由 <code className="font-mono">{editing.backend_id}_</code> 迁移为{" "}
                    <code className="font-mono">{form.backend_id.trim() || "?"}_</code>
                  </p>
                )}
              </div>
              <div>
                <label className="block text-xs text-theme mb-1.5">显示名称</label>
                <GlassInput
                  placeholder="如：隔离研发工作区 (Cloud Harness)"
                  value={form.display_name}
                  onChange={(e) => setForm({ ...form, display_name: e.target.value })}
                />
              </div>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <div>
                <label className="block text-xs text-theme mb-1.5">接入协议类型</label>
                <GlassSelect
                  value={form.transport_type}
                  onValueChange={(v) =>
                    setForm({ ...form, transport_type: v as "http" | "sse" | "stdio" })
                  }
                  options={[
                    {
                      value: "http",
                      label: "远程 Streamable HTTP MCP",
                      description: "支持 2025-03-26 ~ 2026-07-28（自动模式下可自适应探测 HTTP+SSE）",
                    },
                    {
                      value: "sse",
                      label: "远程 Classic HTTP+SSE MCP",
                      description: "经典 2024-11-05 GET /sse + POST endpoint 双通道传输",
                    },
                    {
                      value: "stdio",
                      label: "本地进程 stdio MCP",
                      description: "受控启动本地命令行子进程并通过 stdin/stdout 握手通信",
                    },
                  ]}
                />
              </div>
              <div>
                <label className="block text-xs text-theme mb-1.5">协议握手协商策略</label>
                <GlassSelect
                  value={form.protocol_version}
                  onValueChange={(v) => setForm({ ...form, protocol_version: v })}
                  options={[
                    {
                      value: "auto",
                      label: "自动握手协商 (推荐 · 自适应下游版本)",
                      description: "按服务端 initialize / discover 响应自动采纳协议及附带技能扩展",
                    },
                    { value: "2026-07-28", label: "固定 2026-07-28 (Streamable HTTP)" },
                    { value: "2025-11-25", label: "固定 2025-11-25 (含 Extensions 能力)" },
                    { value: "2025-06-18", label: "固定 2025-06-18 (含结构化 _meta)" },
                    { value: "2025-03-26", label: "固定 2025-03-26 (Streamable HTTP 会话)" },
                    { value: "2024-11-05", label: "固定 2024-11-05 (HTTP+SSE / 早期标准)" },
                  ]}
                />
              </div>
            </div>

            {form.transport_type === "http" || form.transport_type === "sse" ? (
              <div>
                <label className="block text-xs text-theme mb-1.5">HTTP / SSE MCP Endpoint URL</label>
                <GlassInput
                  placeholder="https://example.com/mcp 或 http://127.0.0.1:3001/mcp"
                  value={form.endpoint_url}
                  onChange={(e) => setForm({ ...form, endpoint_url: e.target.value })}
                  className="font-mono text-xs"
                />
              </div>
            ) : (
              <div className="grid grid-cols-1 sm:grid-cols-12 gap-4">
                <div className="sm:col-span-4">
                  <label className="block text-xs text-theme mb-1.5">启动命令</label>
                  <GlassInput
                    placeholder="/usr/local/bin/har-mcp 或 npx"
                    value={form.command}
                    onChange={(e) => setForm({ ...form, command: e.target.value })}
                    className="font-mono text-xs"
                  />
                </div>
                <div className="sm:col-span-8">
                  <label className="block text-xs text-theme mb-1.5">命令参数（空格分隔）</label>
                  <GlassInput
                    placeholder="-y @modelcontextprotocol/server-memory"
                    value={argsText}
                    onChange={(e) => setArgsText(e.target.value)}
                    className="font-mono text-xs"
                  />
                </div>
              </div>
            )}
          </div>

          {/* 分区二：鉴权凭证与运行隔离参数 */}
          <div className="rounded-2xl border border-white/[0.08] bg-white/[0.025] p-5 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <KeyRound className="w-4 h-4 text-theme shrink-0" />
                <h3 className="text-sm font-semibold text-white">
                  2. {form.transport_type === "stdio" ? "加密环境变量与并发隔离" : "HTTP 请求头鉴权与并发隔离"}
                </h3>
                <span className="text-xs text-[var(--text-muted)]">（AES-256-GCM 加密落盘）</span>
              </div>

              {(form.transport_type === "http" || form.transport_type === "sse") && (
                <div className="flex flex-wrap items-center gap-1.5">
                  {AUTH_HEADER_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() => addHeaderPreset(preset.id)}
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-xs bg-white/[0.06] hover:bg-[rgba(var(--theme-primary-rgb),0.2)] text-[var(--text-secondary)] hover:text-white border border-white/[0.08] transition-colors cursor-pointer"
                    >
                      <Plus className="w-3 h-3" />
                      {preset.label}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {form.transport_type === "http" || form.transport_type === "sse" ? (
              <div className="space-y-3">
                {editing &&
                  ((editing.custom_header_keys && editing.custom_header_keys.length > 0) ||
                    editing.has_auth_header) && (
                    <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 rounded-xl bg-emerald-500/10 border border-emerald-500/20 text-xs text-emerald-200">
                      <span>
                        已加密绑定请求头：
                        <code className="font-mono ml-1">
                          {(editing.custom_header_keys && editing.custom_header_keys.length > 0
                            ? editing.custom_header_keys
                            : ["Authorization"]
                          ).join(", ")}
                        </code>
                        （留空不填新值时自动保留原凭证）
                      </span>
                      <label className="inline-flex items-center gap-1.5 cursor-pointer text-amber-200 shrink-0">
                        <input
                          type="checkbox"
                          checked={Boolean(form.clear_custom_headers)}
                          onChange={(e) =>
                            setForm({ ...form, clear_custom_headers: e.target.checked })
                          }
                          className="rounded border-white/20"
                        />
                        清空已有请求头
                      </label>
                    </div>
                  )}

                {!form.clear_custom_headers && (
                  <div className="space-y-2.5">
                    {headerRows.length === 0 ? (
                      <p className="text-xs text-[var(--text-muted)] py-3 text-center rounded-xl border border-dashed border-white/[0.08]">
                        无需鉴权可保持为空，或点击右上角预设按钮添加 Bearer / X-API-Key 请求头
                      </p>
                    ) : (
                      headerRows.map((row) => (
                        <div
                          key={row.id}
                          className="grid grid-cols-1 sm:grid-cols-12 gap-2.5 items-center"
                        >
                          <div className="sm:col-span-4">
                            <GlassInput
                              placeholder="Header 名称，如 Authorization"
                              value={row.key}
                              onChange={(e) => updateHeaderRow(row.id, { key: e.target.value })}
                              className="font-mono text-xs h-9"
                            />
                          </div>
                          <div className="sm:col-span-7 relative">
                            <GlassInput
                              type={row.secret && !row.revealed ? "password" : "text"}
                              placeholder={
                                row.key.toLowerCase() === "authorization"
                                  ? "Bearer <在此粘贴密钥，留空则不发送>"
                                  : "输入请求头值或 API Key"
                              }
                              value={row.value}
                              onChange={(e) => updateHeaderRow(row.id, { value: e.target.value })}
                              className="font-mono text-xs h-9 pr-9"
                            />
                            <button
                              type="button"
                              onClick={() => updateHeaderRow(row.id, { revealed: !row.revealed })}
                              title={row.revealed ? "隐藏密钥" : "显示明文"}
                              className="absolute right-2.5 top-1/2 -translate-y-1/2 p-1 rounded text-[var(--text-muted)] hover:text-white transition-colors"
                            >
                              {row.secret && !row.revealed ? (
                                <Eye className="w-3.5 h-3.5" />
                              ) : (
                                <EyeOff className="w-3.5 h-3.5" />
                              )}
                            </button>
                          </div>
                          <div className="sm:col-span-1 flex justify-end">
                            <button
                              type="button"
                              onClick={() => removeHeaderRow(row.id)}
                              title="移除此请求头"
                              className="p-1.5 rounded-lg text-[var(--text-muted)] hover:text-red-300 hover:bg-red-500/15 transition-colors cursor-pointer"
                            >
                              <X className="w-4 h-4" />
                            </button>
                          </div>
                        </div>
                      ))
                    )}
                  </div>
                )}
              </div>
            ) : (
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  进程加密环境变量（每行一个 <span className="font-mono">KEY=VALUE</span>，可选）
                </label>
                <textarea
                  rows={3}
                  value={envText}
                  onChange={(e) => setEnvText(e.target.value)}
                  placeholder="API_KEY=xxx"
                  className="w-full px-3.5 py-2.5 rounded-xl glass-input text-xs font-mono text-white"
                />
              </div>
            )}

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-4 pt-2 border-t border-white/[0.06]">
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  请求超时 (ms)
                </label>
                <GlassInput
                  type="number"
                  value={form.timeout_ms}
                  onChange={(e) =>
                    setForm({ ...form, timeout_ms: Number(e.target.value) || 30000 })
                  }
                />
              </div>
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  最大并发上限
                </label>
                <GlassInput
                  type="number"
                  value={form.concurrency_limit}
                  onChange={(e) =>
                    setForm({ ...form, concurrency_limit: Number(e.target.value) || 16 })
                  }
                />
              </div>
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  失败重试次数
                </label>
                <GlassInput
                  type="number"
                  value={form.max_retries}
                  onChange={(e) => setForm({ ...form, max_retries: Number(e.target.value) || 0 })}
                />
              </div>
            </div>
          </div>

          {/* 分区三：原有技能提示无损透传与可选描述 */}
          <div className="rounded-2xl border border-white/[0.08] bg-white/[0.025] p-5 space-y-4">
            <h3 className="text-sm font-semibold text-white">3. 下游原有技能提示透传与备注（可选）</h3>

            <div className="flex items-center justify-between gap-4 px-4 py-3 rounded-xl bg-emerald-500/[0.06] border border-emerald-500/20">
              <div className="space-y-0.5 min-w-0">
                <span className="text-xs font-medium text-white block">
                  自动透传该后端原有的原生指令与多个附带 Prompt 模板（默认开启）
                </span>
                <span className="text-xs text-[var(--text-muted)] block leading-relaxed">
                  开启后无需手动填写提示词，网关自动将下游服务端自带的 <span className="font-mono">initialize.instructions</span>、多个 <span className="font-mono">prompts/list</span> 模板及远端技能原样透传给前端客户端
                </span>
              </div>
              <GlassSwitch
                compact
                checked={form.passthrough_instructions !== false}
                onCheckedChange={(checked) =>
                  setForm({ ...form, passthrough_instructions: checked })
                }
              />
            </div>

            <div className="grid grid-cols-1 gap-4">
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  后端服务简介（仅用于管理台列表展示，可选）
                </label>
                <GlassInput
                  placeholder="如：HAR 抓包流量逆向分析服务"
                  value={form.description}
                  onChange={(e) => setForm({ ...form, description: e.target.value })}
                />
              </div>
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  网关额外补充路由提示（可选，仅在需要额外约定多后端分工时填写；留空不影响下游原有提示词透传）
                </label>
                <GlassTextarea
                  rows={2}
                  placeholder="可选：例如提醒 AI 何时优先使用此后端、何时改用其他技能..."
                  value={form.usage_hint || ""}
                  onChange={(e) => setForm({ ...form, usage_hint: e.target.value })}
                />
              </div>
            </div>
          </div>

          {/* 底部按需折叠的路由配置 JSON 预览，默认收起保持界面清爽 */}
          <div className="rounded-xl border border-white/[0.06] bg-white/[0.015]">
            <button
              type="button"
              onClick={() => setShowJsonPreview((v) => !v)}
              className="w-full px-4 py-2.5 flex items-center justify-between text-xs text-[var(--text-tertiary)] hover:text-white transition-colors cursor-pointer"
            >
              <span>查看底层命名空间与路由配置 JSON 预览</span>
              {showJsonPreview ? (
                <ChevronDown className="w-4 h-4" />
              ) : (
                <ChevronRight className="w-4 h-4" />
              )}
            </button>
            {showJsonPreview && (
              <div className="px-4 pb-4">
                <CodeViewer
                  language="json"
                  filename="namespace-preview.json"
                  maxHeight="280px"
                  defaultWrap={false}
                  code={JSON.stringify(
                    {
                      backend_id: form.backend_id || "example",
                      transport: form.transport_type,
                      protocol_negotiation: form.protocol_version,
                      passthrough_instructions: form.passthrough_instructions !== false,
                      endpoint:
                        form.transport_type === "http" || form.transport_type === "sse"
                          ? form.endpoint_url || "http://127.0.0.1:3001/mcp"
                          : `${form.command || "npx"} ${argsText}`.trim(),
                      ...(form.transport_type === "http" || form.transport_type === "sse"
                        ? { request_headers: previewHeaders }
                        : {}),
                      namespace_rule: {
                        tools: `${form.backend_id || "example"}_{original_tool_name}`,
                        prompts: `${form.backend_id || "example"}_{original_prompt_name}`,
                        native_instructions:
                          form.passthrough_instructions !== false
                            ? "原样透传下游原生 instructions 并自动对齐裸工具前缀"
                            : "已关闭透传",
                      },
                    },
                    null,
                    2
                  )}
                />
              </div>
            )}
          </div>
        </div>
      </GlassDrawer>

      {/* 删除前客户端影响预览弹窗 */}
      <GlassModal
        isOpen={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        title={`删除前影响确认 · ${deleteTarget?.backend_id || ""}`}
        size="lg"
        footer={
          <div className="flex justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setDeleteTarget(null)}>
              取消
            </GlassButton>
            <GlassButton variant="danger" onClick={confirmDelete} disabled={saving}>
              {saving ? "正在删除..." : "确认删除后端与工具"}
            </GlassButton>
          </div>
        }
      >
        <div className="space-y-3 text-xs">
          <div className="p-3.5 rounded-xl bg-red-500/15 border border-red-500/35 text-red-200 leading-relaxed">
            {impactPreview?.warning || "正在计算客户端受影响工具清单..."}
          </div>
          {impactPreview && impactPreview.affected_gateway_tools.length > 0 && (
            <CodeViewer
              language="json"
              filename="affected_tools.json"
              maxHeight="200px"
              defaultWrap
              code={JSON.stringify(impactPreview.affected_gateway_tools, null, 2)}
            />
          )}
        </div>
      </GlassModal>

      {/* backend_id 命名空间重命名弹窗 */}
      <GlassModal
        isOpen={Boolean(migrateTarget)}
        onClose={() => setMigrateTarget(null)}
        closeOnBackdrop={false}
        title={`变更后端 ID · ${migrateTarget?.backend_id || ""}`}
        subtitle="直接重命名工具与附带提示模板前缀，并向在线 MCP 会话广播变更通知"
        size="xl"
        footer={
          <div className="flex justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setMigrateTarget(null)}>
              取消
            </GlassButton>
            <GlassButton variant="primary" onClick={confirmMigrateId} disabled={saving}>
              {saving ? "更新中..." : "确认变更 ID"}
            </GlassButton>
          </div>
        }
      >
        <div className="space-y-4">
          <div>
            <label className="block text-xs text-theme mb-1.5">
              新 <span className="font-mono">backend_id</span>
            </label>
            <GlassInput
              value={newBackendId}
              onChange={(e) => refreshMigratePreview(e.target.value.toLowerCase())}
            />
          </div>
          {impactPreview && (
            <CodeViewer
              language="json"
              filename="rename_mapping_preview.json"
              maxHeight="220px"
              defaultWrap
              code={JSON.stringify(impactPreview.renamed_preview, null, 2)}
            />
          )}
        </div>
      </GlassModal>

      {/* 完整错误详情弹窗 */}
      <GlassModal
        isOpen={Boolean(errorDetailTarget)}
        onClose={() => setErrorDetailTarget(null)}
        closeOnBackdrop
        closeOnEscape
        title={`错误详情 · ${errorDetailTarget?.backend_id || ""}`}
        subtitle={
          errorDetailTarget
            ? `${errorDetailTarget.transport_type.toUpperCase()} · ${
                errorDetailTarget.transport_type === "stdio"
                  ? `${errorDetailTarget.command} ${errorDetailTarget.args.join(" ")}`
                  : errorDetailTarget.endpoint_url
              }`
            : undefined
        }
        size="2xl"
        footer={
          <div className="flex justify-end gap-2.5">
            {errorDetailTarget && (
              <GlassButton
                variant="default"
                onClick={() => {
                  const target = errorDetailTarget
                  setErrorDetailTarget(null)
                  openEdit(target)
                }}
              >
                <Edit className="w-3.5 h-3.5" /> 编辑并测试连接
              </GlassButton>
            )}
            <GlassButton variant="primary" onClick={() => setErrorDetailTarget(null)}>
              关闭
            </GlassButton>
          </div>
        }
      >
        {errorDetailTarget && (
          <div className="space-y-3">
            <div className="flex flex-wrap items-center gap-3 text-xs text-[var(--text-secondary)]">
              <span>协议版本：{errorDetailTarget.protocol_version}</span>
              <span>超时：{errorDetailTarget.timeout_ms}ms</span>
              <span>
                最近更新：{new Date(errorDetailTarget.updated_at).toLocaleString("zh-CN")}
              </span>
            </div>
            <CodeViewer
              language="text"
              filename={`${errorDetailTarget.backend_id}-error.log`}
              maxHeight="400px"
              defaultWrap
              code={errorDetailTarget.last_error}
            />
          </div>
        )}
      </GlassModal>

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}