"use client"

import { useEffect, useRef, useState } from "react"
import Link from "next/link"
import { useRouter } from "next/navigation"
import { StatsRow } from "@/components/shared"
import { DonutChart } from "@/components/charts"
import { CodeViewer, GlassButton, GlassCard, GlassDrawer, GlassToast } from "@/components/glass"
import { adminApi, DashboardData, ToolCallLog } from "@/lib/api"
import {
  Server,
  Wrench,
  Package,
  Activity,
  RefreshCw,
  AlertTriangle,
  Copy,
  Check,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Loader2,
  Plus,
  Play,
  RotateCcw,
} from "lucide-react"

function formatShanghaiTime(iso?: string | null): string {
  if (!iso) return "-"
  const parsed = new Date(iso)
  if (Number.isNaN(parsed.getTime())) return iso.slice(11, 19) || iso
  return parsed.toLocaleTimeString("zh-CN", {
    timeZone: "Asia/Shanghai",
    hour12: false,
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  })
}

function formatShanghaiDateTime(iso?: string | null): string {
  if (!iso) return "-"
  const parsed = new Date(iso)
  if (Number.isNaN(parsed.getTime())) return iso
  return parsed.toLocaleString("zh-CN", {
    timeZone: "Asia/Shanghai",
    hour12: false,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  })
}

export default function DashboardPage() {
  const router = useRouter()
  const [data, setData] = useState<DashboardData | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [copiedKey, setCopiedKey] = useState<string | null>(null)
  const [viewingCall, setViewingCall] = useState<ToolCallLog | null>(null)
  const [replayArgsText, setReplayArgsText] = useState("{}")
  const [replaying, setReplaying] = useState(false)
  const [replayError, setReplayError] = useState<string | null>(null)
  const [replayResult, setReplayResult] = useState<{
    ok: boolean
    latencyMs: number
    requestId?: string
    payload?: unknown
    error?: string
  } | null>(null)
  const loadingRef = useRef(false)

  const openCallDetail = (call: ToolCallLog) => {
    setViewingCall(call)
    setReplayArgsText(JSON.stringify(call.params_redacted ?? {}, null, 2))
    setReplayError(null)
    setReplayResult(null)
    setReplaying(false)
  }

  const closeCallDetail = () => {
    setViewingCall(null)
    setReplayError(null)
    setReplayResult(null)
    setReplaying(false)
  }

  const runReplay = async () => {
    if (!viewingCall || replaying) return
    let parsed: unknown
    try {
      parsed = replayArgsText.trim() ? JSON.parse(replayArgsText) : {}
    } catch {
      setReplayError("请求参数不是合法的 JSON 格式，请检查后再重放")
      return
    }
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      setReplayError('请求参数必须是 JSON 对象（例如 {"key": "value"}）')
      return
    }
    setReplayError(null)
    setReplaying(true)
    const startedAt = performance.now()
    try {
      const res = await adminApi.testCallTool(
        viewingCall.gateway_tool_name,
        parsed as Record<string, unknown>
      )
      const latencyMs = Math.max(1, Math.round(performance.now() - startedAt))
      setReplayResult({
        ok: true,
        latencyMs,
        requestId: res.request_id,
        payload: res.result,
      })
      setNotice("重放调用已完成")
      load(false)
    } catch (e) {
      const latencyMs = Math.max(1, Math.round(performance.now() - startedAt))
      const msg = e instanceof Error ? e.message : "重放调用失败"
      setReplayResult({
        ok: false,
        latencyMs,
        error: msg,
      })
      setNotice(`重放失败：${msg}`)
      load(false)
    } finally {
      setReplaying(false)
    }
  }

  const load = async (manual = false) => {
    if (loadingRef.current) return
    loadingRef.current = true
    if (!data || manual) setLoading(true)
    try {
      const res = await adminApi.getDashboard()
      setData(res)
      setError(null)
      if (manual) setNotice("网关与技能中心状态已刷新")
    } catch (e) {
      const msg = e instanceof Error ? e.message : "无法连接到 Rust 网关后端"
      setError(msg)
      if (manual) setNotice(`刷新失败：${msg}`)
    } finally {
      loadingRef.current = false
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
    const timer = setInterval(() => load(false), 8000)
    return () => clearInterval(timer)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const copyEndpoint = async (key: string, val: string) => {
    try {
      await navigator.clipboard.writeText(val)
      setCopiedKey(key)
      setNotice("入口地址已复制到剪贴板")
      setTimeout(() => setCopiedKey(null), 1600)
    } catch {
      setNotice("复制失败，请手动选中复制")
    }
  }

  const st = data?.stats
  const gw = data?.gateway
  const backends = data?.backends || []
  const recentCalls = data?.recent_calls || []
  const recentTasks = data?.recent_tasks || []
  const initialLoading = loading && !data

  const okRate =
    st && st.total_24h_calls > 0
      ? Math.round((st.ok_24h_calls / st.total_24h_calls) * 100)
      : 100

  const healthyCount = backends.filter((b) => b.health_status === "healthy").length
  const degradedCount = backends.filter((b) => b.health_status === "degraded").length
  const offlineCount = backends.filter((b) => b.health_status === "offline").length
  const unknownCount = backends.filter(
    (b) =>
      b.health_status !== "healthy" &&
      b.health_status !== "degraded" &&
      b.health_status !== "offline"
  ).length

  const backendDistribution = [
    { name: "健康在线", value: healthyCount, color: "#34d399" },
    { name: "响应降级", value: degradedCount, color: "#fbbf24" },
    { name: "离线隔离", value: offlineCount, color: "#f87171" },
    { name: "待探测", value: unknownCount, color: "#94a3b8" },
  ].filter((d) => d.value > 0)

  const defaultBaseOrigin =
    typeof window !== "undefined" ? window.location.origin : "http://127.0.0.1:8080"
  const mcpEndpointText = gw?.mcp_endpoint || `${defaultBaseOrigin}/mcp`
  const mcpSseEndpointText = gw?.mcp_sse_endpoint || `${defaultBaseOrigin}/sse`
  const skillsEndpointText = gw?.skills_discovery_endpoint || `${defaultBaseOrigin}/api/public/skills`
  const enabledProtocols = gw?.enabled_protocols || [
    "2026-07-28",
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
  ]

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 space-y-5 mt-6">
        {error && (
          <GlassCard className="p-4 border border-red-500/40 bg-red-500/10 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-red-300 text-sm min-w-0">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span className="break-words">网关后端请求异常：{error}</span>
            </div>
            <GlassButton size="sm" onClick={() => load(true)}>
              <RefreshCw className="w-3.5 h-3.5" /> 重新连接
            </GlassButton>
          </GlassCard>
        )}

        {/* 对外统一协议入口速览条（固定骨架高度，消除刷新后顶部穿插横幅引起的整页跳动） */}
        <GlassCard className="p-5">
          <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4">
            <div className="space-y-1 min-w-0">
              <div className="flex items-center gap-2 flex-wrap min-h-[24px]">
                <h2 className="text-base font-semibold text-white">多协议自适应握手入口</h2>
                <span className="text-[11px] px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-300 tabular-nums">
                  已启用 {enabledProtocols.length} 套 MCP 协议握手
                </span>
                {gw && (
                  <span className="text-[11px] px-2 py-0.5 rounded-full bg-sky-500/15 text-sky-300 tabular-nums">
                    活跃会话 {gw.active_mcp_sessions}
                  </span>
                )}
                {!gw ? (
                  <span className="text-[11px] px-2 py-0.5 rounded-full bg-white/10 text-[var(--text-muted)]">
                    安全状态同步中
                  </span>
                ) : gw.is_plain_http ? (
                  <Link
                    href="/access"
                    title="当前以纯 HTTP 模式运行（内网/容器网络可直接访问；跨公网暴露建议前置 Nginx/Cloudflare TLS 并启用客户端凭证）"
                    className="inline-flex items-center gap-1 text-[11px] px-2.5 py-0.5 rounded-full bg-amber-500/15 border border-amber-500/30 text-amber-300 hover:bg-amber-500/25 transition-colors"
                  >
                    <ShieldAlert className="w-3 h-3 shrink-0" />
                    <span>HTTP 模式 · 配置访问凭证</span>
                  </Link>
                ) : (
                  <span className="inline-flex items-center gap-1 text-[11px] px-2.5 py-0.5 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-emerald-300">
                    <ShieldCheck className="w-3 h-3 shrink-0" />
                    <span>HTTPS / TLS 已启用</span>
                  </span>
                )}
              </div>
              <p className="text-xs text-[var(--text-muted)]">
                支持客户端按协议版本（{enabledProtocols.join(" / ")}）动态握手协商；同时提供 Streamable HTTP (`/mcp`) 与 HTTP+SSE (`/sse`) 双传输入口
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5 shrink-0">
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-black/30 border border-white/10 text-xs">
                <span className="text-[var(--text-muted)]">HTTP:</span>
                <span className="text-sky-300 font-mono">{mcpEndpointText}</span>
                <button
                  type="button"
                  onClick={() => copyEndpoint("mcp", mcpEndpointText)}
                  className="p-1 rounded hover:bg-white/10 text-white/70 hover:text-white"
                  title="复制 Streamable HTTP MCP 入口"
                >
                  {copiedKey === "mcp" ? (
                    <Check className="w-3.5 h-3.5 text-emerald-400" />
                  ) : (
                    <Copy className="w-3.5 h-3.5" />
                  )}
                </button>
              </div>

              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-black/30 border border-white/10 text-xs">
                <span className="text-[var(--text-muted)]">SSE:</span>
                <span className="text-purple-300 font-mono">{mcpSseEndpointText}</span>
                <button
                  type="button"
                  onClick={() => copyEndpoint("sse", mcpSseEndpointText)}
                  className="p-1 rounded hover:bg-white/10 text-white/70 hover:text-white"
                  title="复制 2024-11-05 HTTP+SSE 入口"
                >
                  {copiedKey === "sse" ? (
                    <Check className="w-3.5 h-3.5 text-emerald-400" />
                  ) : (
                    <Copy className="w-3.5 h-3.5" />
                  )}
                </button>
              </div>

              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-black/30 border border-white/10 text-xs">
                <span className="text-[var(--text-muted)]">Skills 索引:</span>
                <span className="text-emerald-300">{skillsEndpointText}</span>
                <button
                  type="button"
                  onClick={() => copyEndpoint("skills", skillsEndpointText)}
                  className="p-1 rounded hover:bg-white/10 text-white/70 hover:text-white"
                  title="复制 Agent Skills 开放索引地址"
                >
                  {copiedKey === "skills" ? (
                    <Check className="w-3.5 h-3.5 text-emerald-400" />
                  ) : (
                    <Copy className="w-3.5 h-3.5" />
                  )}
                </button>
              </div>

              <GlassButton size="sm" onClick={() => load(true)} disabled={loading}>
                <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} /> 刷新
              </GlassButton>
            </div>
          </div>
        </GlassCard>

        <StatsRow
          stats={[
            {
              title: "已接入 MCP 后端",
              value: st ? `${st.healthy_backends} / ${st.total_backends}` : "—",
              change: st ? `${st.enabled_backends} 个已启用` : "同步状态中",
              changeType: "positive",
              icon: Server,
            },
            {
              title: "聚合工具总数",
              value: st ? String(st.total_tools) : "—",
              change: "自动命名空间隔离",
              changeType: "positive",
              icon: Wrench,
            },
            {
              title: "Agent Skills 技能库",
              value: st ? String(st.total_skills) : "—",
              change: st
                ? `${st.public_skills} 个公开 · ${st.python_skills} 个含 Python 脚本`
                : "同步状态中",
              changeType: "positive",
              icon: Package,
            },
            {
              title: "24h 工具调用成功率",
              value: st ? `${okRate}%` : "—",
              change: st
                ? `${st.total_24h_calls} 次调用 · 均耗时 ${st.avg_latency_ms}ms`
                : "同步状态中",
              changeType: okRate >= 95 ? "positive" : "negative",
              icon: Activity,
            },
          ]}
        />

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-5 items-stretch">
          {/* MCP 后端健康矩阵卡片：固定内部内容区高度 284px，加载/空态/有数据切换零跳动 */}
          <GlassCard className="p-5 flex flex-col">
            <div className="flex items-start justify-between gap-3 mb-4 shrink-0">
              <div className="min-w-0">
                <h3 className="text-base font-semibold text-white leading-snug">
                  MCP 后端健康矩阵
                </h3>
                <p className="text-xs text-[var(--text-muted)] mt-0.5">
                  单后端离线自动隔离，不拖垮网关
                </p>
              </div>
              <Link
                href="/backends"
                className="shrink-0 inline-flex items-center gap-1 text-xs font-medium text-theme hover:underline whitespace-nowrap mt-0.5"
              >
                管理后端 →
              </Link>
            </div>

            <div className="h-[284px] flex flex-col">
              {initialLoading ? (
                <div className="h-full rounded-xl border border-white/[0.06] bg-white/[0.02] flex flex-col items-center justify-center gap-2.5">
                  <Loader2 className="w-6 h-6 text-theme animate-spin" />
                  <span className="text-xs text-[var(--text-tertiary)]">
                    正在探测后端健康状态...
                  </span>
                </div>
              ) : backends.length === 0 ? (
                <div className="h-full rounded-xl border border-dashed border-white/[0.12] bg-white/[0.025] px-5 py-6 flex flex-col items-center justify-center text-center">
                  <div className="w-11 h-11 rounded-2xl bg-[rgba(var(--theme-primary-rgb),0.14)] border border-[rgba(var(--theme-primary-rgb),0.28)] flex items-center justify-center mb-3">
                    <Server className="w-5 h-5 text-theme" />
                  </div>
                  <p className="text-sm font-medium text-white/90">尚未注册下游 MCP 后端服务</p>
                  <p className="text-xs text-[var(--text-muted)] mt-1.5 mb-4 max-w-[232px] leading-relaxed">
                    支持接入远程 Streamable HTTP 或本地 stdio 服务，自动完成工具发现与故障隔离
                  </p>
                  <GlassButton
                    size="sm"
                    variant="primary"
                    onClick={() => router.push("/backends")}
                  >
                    <Plus className="w-3.5 h-3.5" />
                    添加首个 MCP 后端
                  </GlassButton>
                </div>
              ) : (
                <div className="h-full flex flex-col justify-between overflow-hidden">
                  <div>
                    <div className="h-[154px] w-full">
                      <DonutChart
                        data={backendDistribution}
                        centerValue={String(backends.length)}
                        centerLabel="后端实例"
                        valueSuffix=" 个后端"
                      />
                    </div>
                    <div className="flex flex-wrap items-center justify-center gap-x-4 gap-y-1 mt-1 mb-2 text-[11px] text-[var(--text-tertiary)]">
                      <span className="inline-flex items-center gap-1.5">
                        <span className="w-2 h-2 rounded-full bg-emerald-400" />
                        健康 {healthyCount}
                      </span>
                      {degradedCount > 0 && (
                        <span className="inline-flex items-center gap-1.5">
                          <span className="w-2 h-2 rounded-full bg-amber-400" />
                          降级 {degradedCount}
                        </span>
                      )}
                      {offlineCount > 0 && (
                        <span className="inline-flex items-center gap-1.5">
                          <span className="w-2 h-2 rounded-full bg-red-400" />
                          离线 {offlineCount}
                        </span>
                      )}
                      {unknownCount > 0 && (
                        <span className="inline-flex items-center gap-1.5">
                          <span className="w-2 h-2 rounded-full bg-slate-400" />
                          待探测 {unknownCount}
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="space-y-1.5 pt-2.5 border-t border-white/[0.08] overflow-y-auto">
                    {backends.slice(0, 3).map((b) => (
                      <Link
                        key={b.backend_id}
                        href="/backends"
                        className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-white/[0.025] hover:bg-white/[0.05] border border-white/[0.05] transition-colors text-xs"
                      >
                        <div className="flex items-center gap-2 min-w-0">
                          <span
                            className={`w-2 h-2 rounded-full shrink-0 ${
                              b.health_status === "healthy"
                                ? "bg-emerald-400"
                                : b.health_status === "offline"
                                  ? "bg-red-400"
                                  : b.health_status === "degraded"
                                    ? "bg-amber-400"
                                    : "bg-slate-400"
                            }`}
                          />
                          <span className="font-mono text-white truncate">{b.backend_id}</span>
                          <span className="text-[var(--text-muted)] truncate">
                            ({b.display_name})
                          </span>
                        </div>
                        <span className="text-[var(--text-tertiary)] tabular-nums shrink-0">
                          {b.tool_count} 工具
                          {(b.prompt_count || 0) + (b.remote_skill_count || 0) > 0
                            ? ` · ${(b.prompt_count || 0) + (b.remote_skill_count || 0)} 提示`
                            : ""}
                        </span>
                      </Link>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </GlassCard>

          {/* 近期工具路由调用追踪：固定内部高度 284px */}
          <GlassCard className="p-5 lg:col-span-2 flex flex-col">
            <div className="flex items-start justify-between gap-3 mb-4 shrink-0">
              <div className="min-w-0">
                <h3 className="text-base font-semibold text-white leading-snug">
                  近期 MCP 工具调用追踪
                </h3>
                <p className="text-xs text-[var(--text-muted)] mt-0.5">
                  按请求追踪来源客户端、目标后端与耗时（敏感凭证字段默认脱敏）
                </p>
              </div>
              <Link
                href="/tools"
                className="shrink-0 inline-flex items-center gap-1 text-xs font-medium text-theme hover:underline whitespace-nowrap mt-0.5"
              >
                工具调试台 →
              </Link>
            </div>

            <div className="h-[284px] flex flex-col">
              {initialLoading ? (
                <div className="h-full rounded-xl border border-white/[0.06] bg-white/[0.02] flex flex-col items-center justify-center gap-2.5">
                  <Loader2 className="w-6 h-6 text-theme animate-spin" />
                  <span className="text-xs text-[var(--text-tertiary)]">
                    正在加载调用追踪记录...
                  </span>
                </div>
              ) : recentCalls.length === 0 ? (
                <div className="h-full rounded-xl border border-dashed border-white/[0.1] bg-white/[0.02] flex items-center justify-center px-6 text-center text-xs text-[var(--text-muted)]">
                  暂无 MCP 工具调用记录，可通过 `/mcp` 客户端或「工具总览」发起调用测试
                </div>
              ) : (
                <div className="h-full overflow-y-auto overflow-x-hidden pr-1">
                  <table className="w-full table-fixed text-xs">
                    <thead className="sticky top-0 z-10 bg-[#13151e]/95 backdrop-blur-sm">
                      <tr className="text-[var(--text-tertiary)] border-b border-white/[0.08]">
                        <th className="text-left py-2.5 pl-3 pr-3 w-[37%]">网关工具名</th>
                        <th className="text-left py-2.5 px-2.5 w-[15%]">目标后端</th>
                        <th className="text-left py-2.5 px-2.5 w-[20%]">客户端</th>
                        <th className="text-center py-2.5 px-2 w-[14%]">状态 / 延迟</th>
                        <th className="text-center py-2.5 px-2 w-[14%]">时间</th>
                      </tr>
                    </thead>
                    <tbody>
                      {recentCalls.map((c) => (
                        <tr
                          key={c.id}
                          onClick={() => openCallDetail(c)}
                          className="border-b border-white/[0.05] hover:bg-white/[0.04] cursor-pointer transition-colors"
                        >
                          <td className="py-2.5 pl-3 pr-3 font-mono text-sky-300 truncate">
                            {c.gateway_tool_name}
                          </td>
                          <td className="py-2.5 px-2.5 font-mono text-white/80 truncate">
                            {c.backend_id}
                          </td>
                          <td className="py-2.5 px-2.5 text-[var(--text-tertiary)] truncate">
                            {c.client_name}
                          </td>
                          <td className="py-2.5 px-2 text-center whitespace-nowrap">
                            <div className="inline-flex items-center justify-center gap-1.5">
                              <span
                                className={`inline-flex items-center justify-center min-w-[36px] px-1.5 py-0.5 rounded text-[11px] font-medium leading-none ${
                                  c.status === "ok"
                                    ? "bg-emerald-500/20 text-emerald-300"
                                    : "bg-red-500/20 text-red-300"
                                }`}
                              >
                                {c.status}
                              </span>
                              <span className="inline-block w-[48px] text-left text-[var(--text-muted)] font-mono tabular-nums">
                                {c.latency_ms}ms
                              </span>
                            </div>
                          </td>
                          <td className="py-2.5 px-2 text-center text-[var(--text-muted)] font-mono tabular-nums whitespace-nowrap">
                            {formatShanghaiTime(c.created_at)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </GlassCard>
        </div>

        {/* 近期后台任务动态：固定最小高度防止加载前后卡片伸缩 */}
        <GlassCard className="p-5">
          <div className="flex items-center justify-between gap-3 mb-3">
            <div className="flex items-center gap-2 min-w-0">
              <Terminal className="w-4 h-4 text-theme shrink-0" />
              <h3 className="text-base font-semibold text-white truncate">近期后台任务状态</h3>
            </div>
            <Link
              href="/tasks"
              className="shrink-0 text-xs font-medium text-theme hover:underline whitespace-nowrap"
            >
              查看全部任务记录 →
            </Link>
          </div>
          <div className="min-h-[76px] flex flex-col justify-center">
            {initialLoading ? (
              <div className="flex items-center justify-center gap-2.5 text-xs text-[var(--text-tertiary)]">
                <Loader2 className="w-4 h-4 text-theme animate-spin" />
                <span>正在加载后台任务动态...</span>
              </div>
            ) : recentTasks.length === 0 ? (
              <p className="text-xs text-[var(--text-muted)]">
                暂无后台任务。执行后端工具同步、GitHub 技能拉取或 Python 依赖安装时将在此实时呈现进度。
              </p>
            ) : (
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                {recentTasks.slice(0, 3).map((t) => (
                  <Link
                    key={t.id}
                    href={`/tasks?id=${encodeURIComponent(t.id)}`}
                    className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] hover:border-[rgba(var(--theme-primary-rgb),0.4)] transition-colors space-y-1.5"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-medium text-white truncate">
                        {t.target_name || t.task_type}
                      </span>
                      <span className="text-[10px] px-2 py-0.5 rounded-full bg-white/10 text-sky-300 shrink-0">
                        {t.status}
                      </span>
                    </div>
                    <p className="text-xs text-[var(--text-muted)] truncate">{t.stage_message}</p>
                  </Link>
                ))}
              </div>
            )}
          </div>
        </GlassCard>
      </div>

      <GlassDrawer
        isOpen={Boolean(viewingCall)}
        onClose={closeCallDetail}
        size="xl"
        title={viewingCall?.gateway_tool_name || "调用详情"}
        subtitle={
          viewingCall
            ? `后端: ${viewingCall.backend_id} · 原工具: ${viewingCall.original_tool_name} · 协议: ${viewingCall.protocol_version}`
            : ""
        }
        footer={
          <div className="flex items-center justify-end gap-2.5 w-full">
            <GlassButton size="sm" onClick={closeCallDetail}>
              关闭
            </GlassButton>
            <GlassButton
              size="sm"
              variant="primary"
              disabled={replaying || !viewingCall}
              onClick={runReplay}
            >
              {replaying ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Play className="w-3.5 h-3.5" />
              )}
              {replaying ? "正在重放..." : "重放调用"}
            </GlassButton>
          </div>
        }
      >
        {viewingCall && (
          <div className="space-y-4">
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 text-xs">
              <div className="p-3 rounded-xl bg-white/[0.03] border border-white/[0.08]">
                <span className="text-[var(--text-muted)] block">来源客户端</span>
                <span className="text-white font-mono mt-1 block truncate">
                  {viewingCall.client_name}
                </span>
              </div>
              <div className="p-3 rounded-xl bg-white/[0.03] border border-white/[0.08]">
                <span className="text-[var(--text-muted)] block">执行耗时与状态</span>
                <span className="text-white font-mono tabular-nums mt-1 block">
                  {viewingCall.status} · {viewingCall.latency_ms} ms
                </span>
              </div>
              <div className="p-3 rounded-xl bg-white/[0.03] border border-white/[0.08]">
                <span className="text-[var(--text-muted)] block">调用时间</span>
                <span className="text-white font-mono tabular-nums mt-1 block">
                  {formatShanghaiDateTime(viewingCall.created_at)}
                </span>
              </div>
            </div>

            {viewingCall.error_message && (
              <div className="p-3.5 rounded-xl bg-red-500/15 border border-red-500/35 text-xs text-red-200 break-words">
                {viewingCall.error_message}
              </div>
            )}

            <div className="space-y-2">
              <div className="flex items-center justify-between gap-2">
                <p className="text-xs text-[var(--text-tertiary)]">
                  请求参数（可编辑后手动重放，原记录已脱敏）
                </p>
                <button
                  type="button"
                  onClick={() => {
                    setReplayArgsText(JSON.stringify(viewingCall.params_redacted ?? {}, null, 2))
                    setReplayError(null)
                  }}
                  className="inline-flex items-center gap-1 text-xs text-[var(--text-tertiary)] hover:text-white transition-colors"
                >
                  <RotateCcw className="w-3 h-3" />
                  恢复原始参数
                </button>
              </div>
              <textarea
                value={replayArgsText}
                onChange={(e) => {
                  setReplayArgsText(e.target.value)
                  if (replayError) setReplayError(null)
                }}
                rows={8}
                spellCheck={false}
                className="w-full rounded-xl bg-black/35 border border-white/[0.1] focus:border-[rgba(var(--theme-primary-rgb),0.55)] focus:outline-none px-3.5 py-3 text-xs font-mono text-white/90 leading-relaxed resize-y"
              />
              {replayError && (
                <div className="p-2.5 rounded-lg bg-red-500/15 border border-red-500/35 text-xs text-red-200">
                  {replayError}
                </div>
              )}
            </div>

            {(replaying || replayResult) && (
              <div className="space-y-2.5 pt-1">
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <div className="flex items-center gap-2">
                    <span className="text-xs font-medium text-white">重放执行结果</span>
                    {!replaying && replayResult && (
                      <span
                        className={`px-2 py-0.5 rounded-full text-[11px] font-medium ${
                          replayResult.ok
                            ? "bg-emerald-500/20 text-emerald-300"
                            : "bg-red-500/20 text-red-300"
                        }`}
                      >
                        {replayResult.ok ? "重放成功" : "重放失败"}
                      </span>
                    )}
                  </div>
                  {!replaying && replayResult && (
                    <div className="flex items-center gap-3 text-xs text-[var(--text-muted)]">
                      <span>
                        耗时{" "}
                        <span className="font-mono tabular-nums text-white/80">
                          {replayResult.latencyMs}ms
                        </span>
                      </span>
                      {replayResult.requestId && (
                        <span>
                          请求 ID{" "}
                          <span className="font-mono text-white/80">{replayResult.requestId}</span>
                        </span>
                      )}
                    </div>
                  )}
                </div>

                {replaying ? (
                  <div className="p-4 rounded-xl bg-white/[0.03] border border-white/[0.08] flex items-center gap-2.5 text-xs text-[var(--text-tertiary)]">
                    <Loader2 className="w-4 h-4 text-theme animate-spin shrink-0" />
                    <span>正在通过网关执行工具重放调用...</span>
                  </div>
                ) : replayResult?.error ? (
                  <div className="p-3.5 rounded-xl bg-red-500/15 border border-red-500/35 text-xs text-red-200 break-words">
                    {replayResult.error}
                  </div>
                ) : replayResult ? (
                  <CodeViewer
                    code={JSON.stringify(replayResult.payload, null, 2)}
                    language="json"
                    filename="replay_result.json"
                  />
                ) : null}
              </div>
            )}
          </div>
        )}
      </GlassDrawer>

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
