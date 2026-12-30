"use client"

import { useEffect, useState } from "react"
import { PageLayout, DataTable } from "@/components/shared"
import {
  CodeEditor,
  CodeViewer,
  GlassButton,
  GlassDrawer,
  GlassSwitch,
  GlassTextarea,
  GlassToast,
} from "@/components/glass"
import { adminApi, AggregatedTool } from "@/lib/api"
import { Wrench, Play, Server, CheckCircle2, Copy, Check, RefreshCw, Save, RotateCcw } from "lucide-react"

export default function ToolsPage() {
  const [tools, setTools] = useState<AggregatedTool[]>([])
  const [loading, setLoading] = useState(true)
  const [search, setSearch] = useState("")
  const [backendFilter, setBackendFilter] = useState("全部后端")
  const [notice, setNotice] = useState<string | null>(null)
  const [copiedId, setCopiedId] = useState<string | null>(null)

  // Detail & live invocation drawer
  const [selectedTool, setSelectedTool] = useState<AggregatedTool | null>(null)
  const [customDescDraft, setCustomDescDraft] = useState("")
  const [savingDesc, setSavingDesc] = useState(false)
  const [argsJson, setArgsJson] = useState("{}")
  const [calling, setCalling] = useState(false)
  const [callOutput, setCallOutput] = useState<string | null>(null)

  const load = async () => {
    setLoading(true)
    try {
      const list = await adminApi.listTools()
      setTools(list)
    } catch (e) {
      setNotice(`加载工具总览失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
  }, [])

  const backendNames = Array.from(new Set(tools.map((t) => t.backend_id)))

  const filtered = tools.filter((t) => {
    const q = search.trim().toLowerCase()
    const matchQ =
      !q ||
      t.gateway_name.toLowerCase().includes(q) ||
      t.original_name.toLowerCase().includes(q) ||
      t.description.toLowerCase().includes(q) ||
      (t.custom_description || "").toLowerCase().includes(q)
    const matchB = backendFilter === "全部后端" || t.backend_id === backendFilter
    return matchQ && matchB
  })

  const openDebugger = (tool: AggregatedTool) => {
    setSelectedTool(tool)
    setCustomDescDraft(tool.custom_description || "")
    const props = (tool.input_schema?.properties || {}) as Record<string, unknown>
    const sample: Record<string, unknown> = {}
    Object.keys(props).forEach((k) => {
      sample[k] = ""
    })
    setArgsJson(JSON.stringify(sample, null, 2))
    setCallOutput(null)
  }

  const handleSaveToolDesc = async (nextDesc: string) => {
    if (!selectedTool) return
    setSavingDesc(true)
    try {
      const res = await adminApi.updateToolDescription(selectedTool.id, nextDesc)
      setCustomDescDraft(res.custom_description)
      setSelectedTool({ ...selectedTool, custom_description: res.custom_description })
      setTools((prev) =>
        prev.map((item) =>
          item.id === selectedTool.id
            ? { ...item, custom_description: res.custom_description }
            : item
        )
      )
      setNotice(
        res.custom_description
          ? `已保存工具 ${selectedTool.gateway_name} 的自定义提示词`
          : `已恢复工具 ${selectedTool.gateway_name} 的原始描述`
      )
    } catch (e) {
      setNotice(`保存工具提示失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSavingDesc(false)
    }
  }

  const handleInvoke = async () => {
    if (!selectedTool) return
    setCalling(true)
    setCallOutput(null)
    try {
      const parsed = JSON.parse(argsJson || "{}")
      const res = await adminApi.testCallTool(selectedTool.gateway_name, parsed)
      setCallOutput(JSON.stringify(res, null, 2))
      setNotice(`工具 \`${selectedTool.gateway_name}\` 调用成功`)
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e)
      setCallOutput(JSON.stringify({ error: msg }, null, 2))
      setNotice(`调用失败：${msg}`)
    } finally {
      setCalling(false)
    }
  }

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 mt-6">
        <PageLayout
          stats={[
            {
              title: "对外聚合工具总数",
              value: tools.length,
              subtitle: "统一 /mcp 暴露",
              icon: Wrench,
            },
            {
              title: "已启用工具",
              value: tools.filter((t) => t.enabled).length,
              subtitle: "客户端可即时调用",
              icon: CheckCircle2,
            },
            {
              title: "来源后端数量",
              value: backendNames.length,
              subtitle: "前缀自动隔离重名",
              icon: Server,
            },
          ]}
          searchPlaceholder="搜索网关工具名 (如 github_search_repositories)、原工具名或描述..."
          searchValue={search}
          onSearchChange={setSearch}
          filterGroups={[{ label: "按来源后端筛选", options: ["全部后端", ...backendNames] }]}
          selectedFilter={backendFilter}
          onFilterSelect={setBackendFilter}
          extraActions={
            <GlassButton size="sm" onClick={load} disabled={loading}>
              <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} /> 刷新
            </GlassButton>
          }
        >
          <DataTable
            loading={loading}
            loadingText="正在加载聚合工具列表..."
            emptyText="当前暂无已同步的聚合工具。请先在「MCP 后端」页面注册后端并点击同步按钮。"
            data={filtered}
            onRowClick={openDebugger}
            columns={[
              {
                key: "gateway_name",
                header: "网关对外工具名",
                className: "w-[30%]",
                render: (t) => (
                  <div className="flex items-center gap-2 min-w-0">
                    <span className="font-mono text-sky-300 font-medium truncate">
                      {t.gateway_name}
                    </span>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation()
                        navigator.clipboard.writeText(t.gateway_name)
                        setCopiedId(t.id)
                        setNotice(`已复制工具名 ${t.gateway_name}`)
                        setTimeout(() => setCopiedId(null), 1500)
                      }}
                      className="p-1 rounded hover:bg-white/10 text-white/50 hover:text-white shrink-0"
                    >
                      {copiedId === t.id ? (
                        <Check className="w-3.5 h-3.5 text-emerald-400" />
                      ) : (
                        <Copy className="w-3.5 h-3.5" />
                      )}
                    </button>
                  </div>
                ),
              },
              {
                key: "backend_id",
                header: "来源后端 / 原工具名",
                className: "w-[24%]",
                render: (t) => (
                  <div className="space-y-0.5 min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="px-2 py-0.5 rounded bg-white/10 text-white text-[11px] font-mono">
                        {t.backend_id}
                      </span>
                      <span className="text-xs text-[var(--text-muted)] truncate">
                        {t.backend_display_name}
                      </span>
                    </div>
                    <p className="text-[11px] text-[var(--text-tertiary)] truncate">
                      原名: <span className="font-mono">{t.original_name}</span>
                    </p>
                  </div>
                ),
              },
              {
                key: "description",
                header: "功能描述 / 提示词",
                className: "w-[28%]",
                render: (t) => (
                  <div className="space-y-0.5 min-w-0">
                    {t.custom_description ? (
                      <div className="flex items-center gap-1.5 min-w-0">
                        <span className="shrink-0 text-[10px] px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300">
                          定制提示
                        </span>
                        <span className="text-xs text-white/90 truncate">
                          {t.custom_description}
                        </span>
                      </div>
                    ) : (
                      <span className="text-xs text-[var(--text-secondary)] truncate block">
                        {t.description || "—"}
                      </span>
                    )}
                  </div>
                ),
              },
              {
                key: "enabled",
                header: "暴露",
                className: "w-[8%]",
                render: (t) => (
                  <div onClick={(e) => e.stopPropagation()}>
                    <GlassSwitch
                      compact
                      checked={t.enabled}
                      onCheckedChange={async (checked) => {
                        await adminApi.toggleTool(t.id, checked)
                        setNotice(`${checked ? "已启用" : "已隐藏"}工具 ${t.gateway_name}`)
                        load()
                      }}
                    />
                  </div>
                ),
              },
              {
                key: "actions",
                header: "操作",
                className: "w-[10%] text-right",
                render: (t) => (
                  <GlassButton size="sm" onClick={() => openDebugger(t)}>
                    <Play className="w-3.5 h-3.5" /> 调试
                  </GlassButton>
                ),
              },
            ]}
          />
        </PageLayout>
      </div>

      {/* 工具 Schema 预览与在线转发调试抽屉 */}
      <GlassDrawer
        isOpen={Boolean(selectedTool)}
        onClose={() => setSelectedTool(null)}
        size="xl"
        title={selectedTool?.gateway_name || "工具详情"}
        subtitle={
          selectedTool
            ? `来源后端: ${selectedTool.backend_id} (${selectedTool.backend_display_name}) → 转发原名: ${selectedTool.original_name}`
            : ""
        }
        footer={
          <div className="flex items-center justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setSelectedTool(null)}>
              关闭
            </GlassButton>
            <GlassButton variant="primary" onClick={handleInvoke} disabled={calling}>
              <Play className="w-4 h-4" />
              {calling ? "正在路由转发..." : "发送 tools/call 测试请求"}
            </GlassButton>
          </div>
        }
      >
        {selectedTool && (
          <div className="space-y-5">
            <div className="rounded-xl bg-white/[0.03] border border-white/[0.08] p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <p className="text-xs font-medium text-white">
                    对外工具提示词覆盖（<span className="font-mono">tools/list description</span>）
                  </p>
                  <p className="text-[11px] text-[var(--text-muted)] mt-0.5">
                    填写后将替代原始工具描述下发给 AI 客户端，且重新同步后端工具时自动保留
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  {selectedTool.custom_description && (
                    <GlassButton
                      size="sm"
                      variant="ghost"
                      disabled={savingDesc}
                      onClick={() => handleSaveToolDesc("")}
                    >
                      <RotateCcw className="w-3.5 h-3.5" /> 恢复原描述
                    </GlassButton>
                  )}
                  <GlassButton
                    size="sm"
                    variant="primary"
                    disabled={savingDesc}
                    onClick={() => handleSaveToolDesc(customDescDraft)}
                  >
                    <Save className="w-3.5 h-3.5" />
                    {savingDesc ? "保存中..." : "保存工具提示"}
                  </GlassButton>
                </div>
              </div>
              <GlassTextarea
                rows={3}
                value={customDescDraft}
                onChange={(e) => setCustomDescDraft(e.target.value)}
                placeholder={selectedTool.description || "输入给 AI 的工具用途说明与调用约束提示..."}
              />
              <p className="text-[11px] text-[var(--text-muted)] leading-relaxed">
                下游原始描述：{selectedTool.description || "该工具未提供原始文本说明"}
              </p>
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              <div className="space-y-2">
                <p className="text-xs font-medium text-white">调用参数 JSON (arguments)</p>
                <CodeEditor
                  language="json"
                  value={argsJson}
                  onChange={setArgsJson}
                  minHeight="240px"
                  filename="arguments.json"
                />
              </div>
              <div className="space-y-2">
                <p className="text-xs font-medium text-white">原始 Input JSON Schema</p>
                <CodeViewer
                  language="json"
                  code={JSON.stringify(selectedTool.input_schema, null, 2)}
                  maxHeight="276px"
                  filename="input_schema.json"
                />
              </div>
            </div>

            {callOutput && (
              <div className="space-y-2">
                <p className="text-xs font-medium text-emerald-300">网关转发返回结果</p>
                <CodeViewer
                  language="json"
                  code={callOutput}
                  maxHeight="260px"
                  filename="response.json"
                />
              </div>
            )}
          </div>
        )}
      </GlassDrawer>

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
