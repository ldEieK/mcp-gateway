"use client"

import { useEffect, useRef, useState } from "react"
import Link from "next/link"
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
  Terminal,
  ArrowRight,
} from "lucide-react"

export default function DashboardPage() {
  const [data, setData] = useState<DashboardData | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [copiedKey, setCopiedKey] = useState<string | null>(null)
  const [viewingCall, setViewingCall] = useState<ToolCallLog | null>(null)
  const loadingRef = useRef(false)

  const load = async (manual = false) => {
    if (loadingRef.current) return
    loadingRef.current = true
    if (!data) setLoading(true)
    try {
      const res = await adminApi.getDashboard()
      setData(res)
      setError(null)
      if (manual) setNotice("网关与技能中心状态已刷新")
    } catch (e) {
      const msg = e instanceof Error ? e.message : "无法连接到 Rust 网关后端 (127.0.0.1:8080)"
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

  const okRate =
    st && st.total_24h_calls > 0
      ? Math.round((st.ok_24h_calls / st.total_24h_calls) * 100)
      : 100

  const backendDistribution = [
    { name: "健康 (healthy)", value: backends.filter((b) => b.health_status === "healthy").length },
    { name: "降级 (degraded)", value: backends.filter((b) => b.health_status === "degraded").length },
    { name: "离线 (offline)", value: backends.filter((b) => b.health_status === "offline").length },
    { name: "待探测 (unknown)", value: backends.filter((b) => b.health_status === "unknown").length },
  ].filter((d) => d.value > 0)

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 space-y-5 mt-6">
        {error && (
          <GlassCard className="p-4 border border-red-500/40 bg-red-500/10 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-red-300 text-sm min-w-0">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span className="break-words">
                网关后端未连接：{error}（请确认已启动 `cd server && cargo run`）
              </span>
            </div>
            <GlassButton size="sm" onClick={() => load(true)}>
              <RefreshCw className="w-3.5 h-3.5" /> 重新连接
            </GlassButton>
          </GlassCard>
        )}

        {/* 纯 HTTP 部署安全边界提示（规划第 7 节要求） */}
        {gw?.is_plain_http && (
          <GlassCard className="p-4 border border-amber-500/35 bg-amber-500/[0.08] flex flex-col lg:flex-row lg:items-center justify-between gap-3">
            <div className="flex items-start gap-2.5 text-amber-200 text-xs sm:text-sm">
              <ShieldAlert className="w-4 h-4 mt-0.5 shrink-0 text-amber-400" />
              <div>
                <span className="font-semibold text-amber-100">纯 HTTP 部署模式运行中：</span>
                网关不强制要求 HTTPS，内网与受保护容器网络可直接使用；若跨公网暴露，明文 HTTP 下的 Bearer Token 与请求载荷可能被窃听或篡改，建议在前端 Nginx / Cloudflare 终止 TLS 并开启访问凭证。
              </div>
            </div>
            <Link href="/access" className="shrink-0">
              <GlassButton size="sm">
                配置访问凭证 <ArrowRight className="w-3.5 h-3.5" />
              </GlassButton>
            </Link>
          </GlassCard>
        )}

        {/* 对外统一协议入口速览条 */}
        <GlassCard className="p-5">
          <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4">
            <div className="space-y-1">
              <div className="flex items-center gap-2 flex-wrap">
                <h2 className="text-base font-semibold text-white">统一对外协议入口</h2>
                <span className="text-[11px] px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-300 font-mono">
                  MCP {gw?.protocol_version || "2026-07-28"} Streamable HTTP
                </span>
                {gw?.legacy_compat && (
                  <span className="text-[11px] px-2 py-0.5 rounded-full bg-white/10 text-[var(--text-tertiary)]">
                    旧版协议兼容层已启用
                  </span>
                )}
              </div>
              <p className="text-xs text-[var(--text-muted)]">
                管理 API 与 MCP 协议入口严格隔离；工具自动按 `&#123;backend_id&#125;__&#123;original_tool_name&#125;` 聚合分发
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5">
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-black/30 border border-white/10 text-xs font-mono">
                <span className="text-[var(--text-muted)]">MCP:</span>
                <span className="text-sky-300">{gw?.mcp_endpoint || "http://127.0.0.1:8080/mcp"}</span>
                <button
                  type="button"
                  onClick={() =>
                    copyEndpoint("mcp", gw?.mcp_endpoint || "http://127.0.0.1:8080/mcp")
                  }
                  className="p-1 rounded hover:bg-white/10 text-white/70 hover:text-white"
                  title="复制 MCP 入口"
                >
                  {copiedKey === "mcp" ? (
                    <Check className="w-3.5 h-3.5 text-emerald-400" />
                  ) : (
                    <Copy className="w-3.5 h-3.5" />
                  )}
                </button>
              </div>

              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-black/30 border border-white/10 text-xs font-mono">
                <span className="text-[var(--text-muted)]">Skills 索引:</span>
                <span className="text-emerald-300">
                  {gw?.skills_discovery_endpoint || "http://127.0.0.1:8080/api/public/skills"}
                </span>
                <button
                  type="button"
                  onClick={() =>
                    copyEndpoint(
                      "skills",
                      gw?.skills_discovery_endpoint || "http://127.0.0.1:8080/api/public/skills"
                    )
                  }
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
              value: st ? `${st.healthy_backends} / ${st.total_backends}` : "0 / 0",
              change: st ? `${st.enabled_backends} 个已启用` : "加载中",
              changeType: "positive",
              icon: Server,
            },
            {
              title: "聚合工具总数",
              value: String(st?.total_tools ?? 0),
              change: "自动命名空间隔离",
              changeType: "positive",
              icon: Wrench,
            },
            {
              title: "Agent Skills 技能库",
              value: String(st?.total_skills ?? 0),
              change: `${st?.public_skills ?? 0} 个公开 · ${st?.python_skills ?? 0} 个含 Python 脚本`,
              changeType: "positive",
              icon: Package,
            },
            {
              title: "24h 工具调用成功率",
              value: `${okRate}%`,
              change: `${st?.total_24h_calls ?? 0} 次调用 · 均耗时 ${st?.avg_latency_ms ?? 0}ms`,
              changeType: okRate >= 95 ? "positive" : "negative",
              icon: Activity,
            },
          ]}
        />

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-5">
          {/* 后端健康状态分布 */}
          <GlassCard className="p-5 flex flex-col justify-between">
            <div className="flex items-center justify-between mb-3">
              <div>
                <h3 className="text-base font-semibold text-white">MCP 后端健康矩阵</h3>
                <p className="text-xs text-[var(--text-muted)]">单后端离线自动隔离，不拖垮网关</p>
              </div>
              <Link href="/backends" className="text-xs text-theme hover:underline">
                管理后端 →
              </Link>
            </div>

            {backendDistribution.length > 0 ? (
              <div className="my-2">
                <DonutChart
                  data={backendDistribution}
                  centerValue={String(backends.length)}
                  centerLabel="后端实例"
                />
              </div>
            ) : (
              <div className="py-10 text-center space-y-3">
                <p className="text-xs text-[var(--text-muted)]">尚未注册下游 MCP 后端服务</p>
                <Link href="/backends">
                  <GlassButton size="sm" variant="primary" className="mx-auto">
                    添加首个 MCP 后端
                  </GlassButton>
                </Link>
              </div>
            )}

            <div className="space-y-2 pt-3 border-t border-white/[0.07]">
              {backends.slice(0, 4).map((b) => (
                <div key={b.backend_id} className="flex items-center justify-between text-xs">
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      className={`w-2 h-2 rounded-full shrink-0 ${
                        b.health_status === "healthy"
                          ? "bg-emerald-400"
                          : b.health_status === "offline"
                            ? "bg-red-400"
                            : "bg-amber-400"
                      }`}
                    />
                    <span className="font-mono text-white truncate">{b.backend_id}</span>
                    <span className="text-[var(--text-muted)] truncate">({b.display_name})</span>
                  </div>
                  <span className="text-[var(--text-tertiary)] shrink-0">{b.tool_count} 工具</span>
                </div>
              ))}
            </div>
          </GlassCard>

          {/* 近期工具路由调用追踪（参数已自动脱敏） */}
          <GlassCard className="p-5 lg:col-span-2 flex flex-col">
            <div className="flex items-center justify-between mb-4">
              <div>
                <h3 className="text-base font-semibold text-white">近期 MCP 工具调用追踪</h3>
                <p className="text-xs text-[var(--text-muted)]">
                  按请求追踪来源客户端、目标后端与耗时（敏感凭证字段默认脱敏）
                </p>
              </div>
              <Link href="/tools" className="text-xs text-theme hover:underline">
                工具调试台 →
              </Link>
            </div>

            {recentCalls.length === 0 ? (
              <div className="flex-1 py-12 text-center text-xs text-[var(--text-muted)]">
                暂无 MCP 工具调用记录，可通过 `/mcp` 客户端或「工具总览」发起调用测试
              </div>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full table-fixed text-xs">
                  <thead>
                    <tr className="text-[var(--text-tertiary)] border-b border-white/[0.08]">
                      <th className="text-left py-2.5 pr-3 w-[34%]">网关工具名</th>
                      <th className="text-left py-2.5 px-3 w-[18%]">目标后端</th>
                      <th className="text-left py-2.5 px-3 w-[18%]">客户端</th>
                      <th className="text-right py-2.5 px-3 w-[14%]">状态 / 延迟</th>
                      <th className="text-right py-2.5 pl-3 w-[16%]">时间</th>
                    </tr>
                  </thead>
                  <tbody>
                    {recentCalls.slice(0, 8).map((c) => (
                      <tr
                        key={c.id}
                        onClick={() => setViewingCall(c)}
                        className="border-b border-white/[0.05] hover:bg-white/[0.04] cursor-pointer transition-colors"
                      >
                        <td className="py-2.5 pr-3 font-mono text-sky-300 truncate">
                          {c.gateway_tool_name}
                        </td>
                        <td className="py-2.5 px-3 font-mono text-white/80 truncate">
                          {c.backend_id}
                        </td>
                        <td className="py-2.5 px-3 text-[var(--text-tertiary)] truncate">
                          {c.client_name}
                        </td>
                        <td className="py-2.5 px-3 text-right whitespace-nowrap">
                          <span
                            className={`px-1.5 py-0.5 rounded text-[11px] ${
                              c.status === "ok"
                                ? "bg-emerald-500/20 text-emerald-300"
                                : "bg-red-500/20 text-red-300"
                            }`}
                          >
                            {c.status}
                          </span>{" "}
                          <span className="text-[var(--text-muted)] font-mono">
                            {c.latency_ms}ms
                          </span>
                        </td>
                        <td className="py-2.5 pl-3 text-right text-[var(--text-muted)] font-mono truncate">
                          {c.created_at.slice(11, 19)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </GlassCard>
        </div>

        {/* 近期后台任务动态 */}
        <GlassCard className="p-5">
          <div className="flex items-center justify-between mb-3">
            <div className="flex items-center gap-2">
              <Terminal className="w-4 h-4 text-theme" />
              <h3 className="text-base font-semibold text-white">近期后台任务状态</h3>
            </div>
            <Link href="/tasks" className="text-xs text-theme hover:underline">
              查看全部任务记录 →
            </Link>
          </div>
          {recentTasks.length === 0 ? (
            <p className="text-xs text-[var(--text-muted)] py-4">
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
                    <span className="text-[10px] px-2 py-0.5 rounded-full bg-white/10 text-sky-300">
                      {t.status}
                    </span>
                  </div>
                  <p className="text-xs text-[var(--text-muted)] truncate">{t.stage_message}</p>
                </Link>
              ))}
            </div>
          )}
        </GlassCard>
      </div>

      <GlassDrawer
        isOpen={Boolean(viewingCall)}
        onClose={() => setViewingCall(null)}
        title={viewingCall?.gateway_tool_name || "调用详情"}
        subtitle={
          viewingCall
            ? `后端: ${viewingCall.backend_id} · 原工具: ${viewingCall.original_tool_name} · 协议: ${viewingCall.protocol_version}`
            : ""
        }
        footer={
          <GlassButton size="sm" onClick={() => setViewingCall(null)}>
            关闭
          </GlassButton>
        }
      >
        {viewingCall && (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div className="p-3 rounded-xl bg-white/[0.03] border border-white/[0.08]">
                <span className="text-[var(--text-muted)] block">来源客户端</span>
                <span className="text-white font-mono mt-1 block">{viewingCall.client_name}</span>
              </div>
              <div className="p-3 rounded-xl bg-white/[0.03] border border-white/[0.08]">
                <span className="text-[var(--text-muted)] block">执行耗时与状态</span>
                <span className="text-white font-mono mt-1 block">
                  {viewingCall.status} · {viewingCall.latency_ms} ms
                </span>
              </div>
            </div>
            {viewingCall.error_message && (
              <div className="p-3.5 rounded-xl bg-red-500/15 border border-red-500/35 text-xs text-red-200">
                {viewingCall.error_message}
              </div>
            )}
            <div>
              <p className="text-xs text-[var(--text-tertiary)] mb-2">脱敏请求参数 (Redacted Arguments)</p>
              <CodeViewer
                code={JSON.stringify(viewingCall.params_redacted, null, 2)}
                language="json"
                filename="params_redacted.json"
              />
            </div>
          </div>
        )}
      </GlassDrawer>

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
