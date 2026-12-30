"use client"

import { useEffect, useState } from "react"
import { PageLayout, DataTable } from "@/components/shared"
import {
  CodeViewer,
  GlassButton,
  GlassInput,
  GlassModal,
  GlassSelect,
  GlassSwitch,
  GlassTextarea,
  GlassToast,
} from "@/components/glass"
import {
  adminApi,
  BackendImpactPreview,
  McpBackend,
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
} from "lucide-react"

interface HeaderRow {
  id: string
  key: string
  value: string
  secret: boolean
  revealed?: boolean
}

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

const EMPTY_FORM: UpsertBackendInput = {
  backend_id: "",
  display_name: "",
  description: "",
  usage_hint: "",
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
  const [syncingIds, setSyncingIds] = useState<Record<string, boolean>>({})
  const [errorDetailTarget, setErrorDetailTarget] = useState<McpBackend | null>(null)

  // Delete & ID migration impact preview modals (Planning §4.2 & §4.3)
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

  const openCreate = () => {
    setEditing(null)
    setForm({ ...EMPTY_FORM })
    setHeaderRows(createDefaultBearerRows())
    setArgsText("")
    setEnvText("")
    setTestResult(null)
    setModalOpen(true)
  }

  const openEdit = (b: McpBackend) => {
    setEditing(b)
    setForm({
      backend_id: b.backend_id,
      display_name: b.display_name,
      description: b.description,
      usage_hint: b.usage_hint || "",
      tags: b.tags,
      transport_type: b.transport_type === "stdio" ? "stdio" : b.transport_type === "sse" ? "sse" : "http",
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
    // 编辑模式下默认预置 Bearer 模板，留空则保持服务端已加密的请求头不变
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
    if ((form.transport_type === "http" || form.transport_type === "sse") && !form.clear_custom_headers) {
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
        await adminApi.updateBackend(editing.backend_id, payload)
        setNotice(`已更新后端「${payload.display_name}」`)
      } else {
        await adminApi.createBackend(payload)
        setNotice(`已注册后端「${payload.backend_id}」，可点击同步按钮发现远端工具`)
      }
      setModalOpen(false)
      load()
    } catch (e) {
      setNotice(`保存失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSaving(false)
    }
  }

  const handleSync = async (b: McpBackend) => {
    if (syncingIds[b.backend_id]) return
    setSyncingIds((prev) => ({ ...prev, [b.backend_id]: true }))
    try {
      const task = await adminApi.syncBackendTools(b.backend_id)
      setNotice(`已创建连接测试与工具发现任务 (${task.id})`)
      window.dispatchEvent(new CustomEvent("mcp-gateway:open-tasks"))
      setTimeout(() => {
        load()
        setSyncingIds((prev) => ({ ...prev, [b.backend_id]: false }))
      }, 1500)
    } catch (e) {
      setNotice(`触发同步失败：${e instanceof Error ? e.message : String(e)}`)
      setSyncingIds((prev) => ({ ...prev, [b.backend_id]: false }))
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
      setNotice(`后端 ID 已更新为 \`${newBackendId.trim()}\`，工具前缀已同步刷新`)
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

  // Build live masked header preview for the right-hand JSON panel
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

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 mt-6">
        <PageLayout
          stats={[
            {
              title: "已注册后端",
              value: backends.length,
              subtitle: "稳定 backend_id 命名空间",
              icon: Server,
            },
            {
              title: "健康在线",
              value: backends.filter((b) => b.health_status === "healthy").length,
              subtitle: "协议握手正常",
              icon: CheckCircle2,
            },
            {
              title: "离线 / 降级",
              value: backends.filter((b) => b.health_status === "offline" || b.health_status === "degraded").length,
              subtitle: "故障自动隔离",
              icon: AlertTriangle,
            },
            {
              title: "已同步工具数",
              value: backends.reduce((acc, b) => acc + b.tool_count, 0),
              subtitle: "前缀无冲突聚合",
              icon: RefreshCw,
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
            columns={[
              {
                key: "backend_id",
                header: "后端标识 / 显示名称",
                className: "w-[25%]",
                render: (b) => (
                  <div className="space-y-0.5 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-mono font-semibold text-white">{b.backend_id}</span>
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/10 text-sky-300 uppercase font-mono">
                        {b.transport_type}
                      </span>
                    </div>
                    <p className="text-xs text-[var(--text-tertiary)] truncate">{b.display_name}</p>
                    {b.description && (
                      <p className="text-[11px] text-[var(--text-muted)] truncate">{b.description}</p>
                    )}

                  </div>
                ),
              },
              {
                key: "endpoint",
                header: "连接入口与协议",
                className: "w-[28%]",
                render: (b) => (
                  <div className="space-y-0.5 min-w-0">
                    <p className="font-mono text-xs text-[var(--text-secondary)] truncate">
                      {b.transport_type === "stdio"
                        ? `${b.command} ${b.args.join(" ")}`
                        : b.endpoint_url}
                    </p>
                    <p className="text-[11px] text-[var(--text-muted)]">
                      MCP {b.protocol_version === "auto" ? (b.negotiated_protocol ? `自动 (${b.negotiated_protocol})` : "自动协商") : b.protocol_version} · 超时 {b.timeout_ms}ms · 并发上限 {b.concurrency_limit}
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
                header: "健康与工具同步",
                className: "w-[23%]",
                render: (b) => {
                  const health = formatHealthStatus(b.health_status)
                  return (
                    <div className="space-y-1 min-w-0">
                      <div className="flex items-center gap-2">
                        <span
                          className={`inline-flex items-center px-2 py-0.5 rounded-full text-[11px] font-medium ${health.cls}`}
                        >
                          {health.label}
                        </span>
                        <span className="text-xs font-medium tabular-nums text-white">
                          {b.tool_count} 个工具
                        </span>
                      </div>
                      {b.last_error ? (
                        <button
                          type="button"
                          onClick={() => setErrorDetailTarget(b)}
                          title="点击查看完整错误详情"
                          className="group flex items-center gap-1.5 max-w-full text-left cursor-pointer"
                        >
                          <span className="text-[11px] text-red-300/90 group-hover:text-red-200 truncate">
                            {b.last_error}
                          </span>
                          <span className="shrink-0 text-[10px] px-1.5 py-0.5 rounded bg-red-500/20 text-red-200 group-hover:bg-red-500/35 transition-colors">
                            查看详情
                          </span>
                        </button>
                      ) : (
                        <p className="text-[11px] text-[var(--text-muted)] truncate">
                          前缀: {b.backend_id}_*
                        </p>
                      )}
                    </div>
                  )
                },
              },
              {
                key: "enabled",
                header: "启用",
                className: "w-[8%]",
                render: (b) => (
                  <GlassSwitch
                    compact
                    checked={b.enabled}
                    onCheckedChange={async (checked) => {
                      await adminApi.toggleBackend(b.backend_id, checked)
                      setNotice(`${checked ? "已启用" : "已停用"}后端 ${b.backend_id}`)
                      load()
                    }}
                  />
                ),
              },
              {
                key: "actions",
                header: "操作",
                className: "w-[16%] text-right",
                render: (b) => {
                  const isSyncing = Boolean(syncingIds[b.backend_id])
                  return (
                    <div className="inline-flex items-center justify-end gap-1">
                      <button
                        type="button"
                        onClick={() => handleSync(b)}
                        disabled={isSyncing}
                        title={isSyncing ? "正在同步..." : "测试连接并同步工具列表"}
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

      {/* 新增 / 编辑后端弹窗：加宽 7xl 左右均衡结构，内置实时连接测试与完整报错回显 */}
      <GlassModal
        isOpen={modalOpen}
        onClose={() => setModalOpen(false)}
        title={editing ? `编辑 MCP 后端 · ${editing.backend_id}` : "新增下游 MCP 后端"}
        subtitle="网关将自动按 `{backend_id}_{original_tool_name}` 生成稳定工具名，避免多后端工具重名冲突"
        size="7xl"
        height="xl"
        footer={
          <div className="flex flex-wrap items-center justify-end gap-2.5">
            <GlassButton
              variant="default"
              onClick={handleTestConnection}
              disabled={testing || saving}
            >
              {testing ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" /> 正在握手测试...
                </>
              ) : (
                <>
                  <PlugZap className="w-4 h-4 text-emerald-300" /> 测试连接
                </>
              )}
            </GlassButton>
            <GlassButton variant="ghost" onClick={() => setModalOpen(false)}>
              取消
            </GlassButton>
            <GlassButton variant="primary" onClick={handleSave} disabled={saving}>
              {saving ? "保存中..." : "保存后端配置"}
            </GlassButton>
          </div>
        }
      >
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
          <div className="lg:col-span-6 space-y-4">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
              <div>
                <label className="block text-xs text-theme mb-1.5">
                  后端 ID / 工具前缀 (`backend_id`)
                </label>
                <GlassInput
                  placeholder="如：github / filesystem / fetch"
                  value={form.backend_id}
                  onChange={(e) => setForm({ ...form, backend_id: e.target.value.toLowerCase() })}
                />
                {editing && form.backend_id.trim() !== editing.backend_id && (
                  <p className="mt-1 text-[11px] text-amber-300/90">
                    保存后将把前缀由 <code className="font-mono">{editing.backend_id}_</code> 迁移为{" "}
                    <code className="font-mono">{form.backend_id.trim() || "?"}_</code>，并同步更新该后端的工具前缀
                  </p>
                )}
              </div>
              <div>
                <label className="block text-xs text-theme mb-1.5">显示名称</label>
                <GlassInput
                  placeholder="如：GitHub 官方 MCP 服务"
                  value={form.display_name}
                  onChange={(e) => setForm({ ...form, display_name: e.target.value })}
                />
              </div>
            </div>

            <div className="space-y-3">
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  后端服务简介（管理台列表展示）
                </label>
                <GlassInput
                  placeholder="如：HAR 抓包流量逆向分析服务（SQLite 缓存 · 17 个逆向工具）"
                  value={form.description}
                  onChange={(e) => setForm({ ...form, description: e.target.value })}
                />
              </div>
              <div>
                <label className="block text-xs text-theme mb-1.5">
                  AI 路由调用提示词（自动汇总进网关 <span className="font-mono">initialize.instructions</span>）
                </label>
                <GlassTextarea
                  rows={2}
                  placeholder="告诉 AI 何时应优先使用此后端的工具集，或何时应改用其他技能/工具..."
                  value={form.usage_hint || ""}
                  onChange={(e) => setForm({ ...form, usage_hint: e.target.value })}
                />
              </div>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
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
                      description: "按服务端 initialize / discover 响应自动采纳匹配的协议版本与会话",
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
              <div className="space-y-3.5">
                <div>
                  <label className="block text-xs text-theme mb-1.5">HTTP MCP Endpoint URL</label>
                  <GlassInput
                    placeholder="http://127.0.0.1:3001/mcp"
                    value={form.endpoint_url}
                    onChange={(e) => setForm({ ...form, endpoint_url: e.target.value })}
                  />
                </div>

                {/* HTTP 鉴权与自定义请求头 */}
                <div className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-3.5 space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5">
                      <KeyRound className="w-3.5 h-3.5 text-theme shrink-0" />
                      <span className="text-xs font-medium text-white">
                        HTTP 请求头与鉴权预设
                      </span>
                      <span className="text-[11px] text-[var(--text-muted)]">
                        （AES-256-GCM 加密存储）
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      {AUTH_HEADER_PRESETS.map((preset) => (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => addHeaderPreset(preset.id)}
                          className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] bg-white/[0.06] hover:bg-[rgba(var(--theme-primary-rgb),0.2)] text-[var(--text-secondary)] hover:text-white border border-white/[0.08] transition-colors"
                        >
                          <Plus className="w-3 h-3" />
                          {preset.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  {editing &&
                    ((editing.custom_header_keys && editing.custom_header_keys.length > 0) ||
                      editing.has_auth_header) && (
                      <div className="flex flex-wrap items-center justify-between gap-2 px-2.5 py-2 rounded-lg bg-emerald-500/10 border border-emerald-500/20 text-[11px] text-emerald-200">
                        <span>
                          当前已加密绑定：
                          <code className="font-mono ml-1">
                            {(editing.custom_header_keys && editing.custom_header_keys.length > 0
                              ? editing.custom_header_keys
                              : ["Authorization"]
                            ).join(", ")}
                          </code>
                          （未填写新密钥时自动保留原值）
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
                    <div className="space-y-2">
                      {headerRows.length === 0 ? (
                        <p className="text-xs text-[var(--text-muted)] py-2 text-center">
                          未配置自定义请求头，可点击上方预设按钮添加 Bearer / X-API-Key 等鉴权头
                        </p>
                      ) : (
                        headerRows.map((row) => (
                          <div
                            key={row.id}
                            className="grid grid-cols-1 sm:grid-cols-12 gap-2 items-center"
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
                                    ? "Bearer <在此输入密钥>"
                                    : "输入请求头值或 API Key"
                                }
                                value={row.value}
                                onChange={(e) => updateHeaderRow(row.id, { value: e.target.value })}
                                className="font-mono text-xs h-9 pr-9"
                              />
                              <button
                                type="button"
                                onClick={() =>
                                  updateHeaderRow(row.id, { revealed: !row.revealed })
                                }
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
                                className="p-1.5 rounded-lg text-[var(--text-muted)] hover:text-red-300 hover:bg-red-500/15 transition-colors"
                              >
                                <X className="w-4 h-4" />
                              </button>
                            </div>
                          </div>
                        ))
                      )}
                      <p className="text-[11px] text-[var(--text-muted)]">
                        提示：默认已预填 <code className="font-mono text-white/80">Bearer </code>（含尾部空格），直接在其后粘贴密钥即可；若不需要鉴权可留空或点击右侧 × 移除。
                      </p>
                    </div>
                  )}
                </div>
              </div>
            ) : (
              <div className="space-y-3.5">
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                  <div>
                    <label className="block text-xs text-theme mb-1.5">启动命令</label>
                    <GlassInput
                      placeholder="npx 或 python3"
                      value={form.command}
                      onChange={(e) => setForm({ ...form, command: e.target.value })}
                    />
                  </div>
                  <div className="sm:col-span-2">
                    <label className="block text-xs text-theme mb-1.5">命令参数（空格分隔）</label>
                    <GlassInput
                      placeholder="-y @modelcontextprotocol/server-memory"
                      value={argsText}
                      onChange={(e) => setArgsText(e.target.value)}
                    />
                  </div>
                </div>
                <div>
                  <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                    加密环境变量（每行一个 `KEY=VALUE`，不明文落盘或进入导出包）
                  </label>
                  <textarea
                    rows={3}
                    value={envText}
                    onChange={(e) => setEnvText(e.target.value)}
                    placeholder="API_KEY=xxx"
                    className="w-full px-3.5 py-2 rounded-xl glass-input text-xs font-mono text-white"
                  />
                </div>
              </div>
            )}

            <div className="grid grid-cols-3 gap-3">
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">超时 (ms)</label>
                <GlassInput
                  type="number"
                  value={form.timeout_ms}
                  onChange={(e) =>
                    setForm({ ...form, timeout_ms: Number(e.target.value) || 30000 })
                  }
                />
              </div>
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">最大并发</label>
                <GlassInput
                  type="number"
                  value={form.concurrency_limit}
                  onChange={(e) =>
                    setForm({ ...form, concurrency_limit: Number(e.target.value) || 16 })
                  }
                />
              </div>
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">重试次数</label>
                <GlassInput
                  type="number"
                  value={form.max_retries}
                  onChange={(e) => setForm({ ...form, max_retries: Number(e.target.value) || 0 })}
                />
              </div>
            </div>
          </div>

          <div className="lg:col-span-6 space-y-3.5 min-w-0">
            {testResult && (
              <div
                className={`rounded-xl border p-3.5 space-y-2 ${
                  testResult.ok
                    ? "bg-emerald-500/10 border-emerald-500/30"
                    : "bg-red-500/10 border-red-500/35"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-xs font-medium">
                    {testResult.ok ? (
                      <>
                        <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
                        <span className="text-emerald-200">
                          连接测试成功 · {testResult.latency_ms}ms · 发现 {testResult.tool_count} 个工具
                        </span>
                      </>
                    ) : (
                      <>
                        <AlertCircle className="w-4 h-4 text-red-400 shrink-0" />
                        <span className="text-red-200">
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
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] bg-white/10 hover:bg-white/20 text-white/90 transition-colors cursor-pointer"
                    >
                      {copiedTestError ? (
                        <>
                          <Check className="w-3 h-3 text-emerald-300" /> 已复制
                        </>
                      ) : (
                        <>
                          <Copy className="w-3 h-3" /> 复制完整报错
                        </>
                      )}
                    </button>
                  )}
                </div>
                {testResult.ok ? (
                  <div className="space-y-1.5 text-xs text-emerald-100/85">
                    {testResult.server_info && (
                      <p className="text-[11px] text-emerald-200/80">
                        服务端信息：{testResult.server_info}（协商协议 {testResult.negotiated_protocol || testResult.protocol_version}）
                      </p>
                    )}
                    {testResult.sample_tools.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pt-0.5">
                        {testResult.sample_tools.map((toolName) => (
                          <span
                            key={toolName}
                            className="px-2 py-0.5 rounded bg-emerald-500/20 text-emerald-200 font-mono text-[11px]"
                          >
                            {toolName}
                          </span>
                        ))}
                        {testResult.tool_count > testResult.sample_tools.length && (
                          <span className="px-2 py-0.5 text-[11px] text-emerald-200/70">
                            +{testResult.tool_count - testResult.sample_tools.length} 更多
                          </span>
                        )}
                      </div>
                    )}
                  </div>
                ) : (
                  <pre className="text-xs font-mono text-red-200 whitespace-pre-wrap break-all bg-black/30 rounded-lg p-2.5 max-h-48 overflow-y-auto select-text">
                    {testResult.error || "未知连接错误"}
                  </pre>
                )}
              </div>
            )}

            <p className="text-xs font-medium text-[var(--text-secondary)]">
              实时工具命名空间与路由映射预览
            </p>
            <CodeViewer
              language="json"
              filename="namespace-preview.json"
              maxHeight="480px"
              defaultWrap={false}
              code={JSON.stringify(
                {
                  backend_id: form.backend_id || "example",
                  transport: form.transport_type,
                  protocol_negotiation: form.protocol_version,
                  endpoint:
                    form.transport_type === "http" || form.transport_type === "sse"
                      ? form.endpoint_url || "http://127.0.0.1:3001/mcp"
                      : `${form.command || "npx"} ${argsText}`.trim(),
                  ...(form.transport_type === "http" || form.transport_type === "sse"
                    ? { request_headers: previewHeaders }
                    : {}),
                  namespace_rule: `${form.backend_id || "example"}_{original_tool_name}`,
                  example_mapping: {
                    downstream_tool: "search_repositories",
                    gateway_exposed_tool: `${form.backend_id || "example"}_search_repositories`,
                  },
                  fault_isolation: {
                    timeout_ms: form.timeout_ms,
                    max_concurrency: form.concurrency_limit,
                    secrets_encrypted: "AES-256-GCM (enc:v1)",
                  },
                },
                null,
                2
              )}
            />
          </div>
        </div>
      </GlassModal>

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
        title={`变更后端 ID · ${migrateTarget?.backend_id || ""}`}
        subtitle="直接重命名工具命名空间前缀并向所有在线 MCP 会话广播 tools/list_changed"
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
            <label className="block text-xs text-theme mb-1.5">新 `backend_id`</label>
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
