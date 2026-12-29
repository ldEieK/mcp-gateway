"use client"

import { useEffect, useState } from "react"
import { DataTable, StatsRow } from "@/components/shared"
import {
  CodeViewer,
  GlassButton,
  GlassCard,
  GlassConfirmModal,
  GlassInput,
  GlassModal,
  GlassSwitch,
  GlassToast,
} from "@/components/glass"
import {
  adminApi,
  ApiTokenView,
  AuditLogEntry,
  CreatedTokenResult,
} from "@/lib/api"
import {
  ShieldCheck,
  KeyRound,
  Plus,
  Trash2,
  ScrollText,
  Lock,
  RefreshCw,
} from "lucide-react"

export default function AccessControlPage() {
  const [tokens, setTokens] = useState<ApiTokenView[]>([])
  const [audits, setAudits] = useState<AuditLogEntry[]>([])
  const [loading, setLoading] = useState(true)
  const [notice, setNotice] = useState<string | null>(null)

  const [createOpen, setCreateOpen] = useState(false)
  const [name, setName] = useState("")
  const [scopeMcp, setScopeMcp] = useState(true)
  const [scopeSkills, setScopeSkills] = useState(true)
  const [scopeAdmin, setScopeAdmin] = useState(false)
  const [allowedSkillsText, setAllowedSkillsText] = useState("*")
  const [note, setNote] = useState("")
  const [revealedToken, setRevealedToken] = useState<CreatedTokenResult | null>(null)
  const [deletingToken, setDeletingToken] = useState<ApiTokenView | null>(null)

  const load = async () => {
    setLoading(true)
    try {
      const [tList, aList] = await Promise.all([
        adminApi.listTokens(),
        adminApi.listAuditLogs(),
      ])
      setTokens(tList)
      setAudits(aList)
    } catch (e) {
      setNotice(`加载访问控制数据失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
  }, [])

  const handleCreateToken = async () => {
    if (!name.trim()) {
      setNotice("请填写客户端凭证名称")
      return
    }
    const scopes: string[] = []
    if (scopeMcp) scopes.push("mcp:call")
    if (scopeSkills) scopes.push("skills:read")
    if (scopeAdmin) scopes.push("admin:*")
    if (scopes.length === 0) {
      setNotice("请至少勾选一项权限范围")
      return
    }

    try {
      const res = await adminApi.createToken({
        name: name.trim(),
        scopes,
        allowed_skills: allowedSkillsText
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        note: note.trim(),
      })
      setCreateOpen(false)
      setRevealedToken(res)
      setName("")
      setNote("")
      load()
    } catch (e) {
      setNotice(`签发 Token 失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 space-y-6 mt-6">
        <StatsRow
          stats={[
            {
              title: "已签发客户端凭证",
              value: String(tokens.length),
              change: `${tokens.filter((t) => t.enabled).length} 个生效中`,
              changeType: "positive",
              icon: KeyRound,
            },
            {
              title: "权限分域隔离",
              value: "3 级 Scope",
              change: "mcp:call / skills:read / admin:*",
              changeType: "positive",
              icon: ShieldCheck,
            },
            {
              title: "传输与认证解耦",
              value: "HTTP / TLS",
              change: "纯 HTTP 下仍可强制启用 Token 鉴权",
              changeType: "positive",
              icon: Lock,
            },
            {
              title: "安全审计记录",
              value: String(audits.length),
              change: "敏感字段默认 SHA-256 / 脱敏落库",
              changeType: "positive",
              icon: ScrollText,
            },
          ]}
        />

        <GlassCard className="p-6 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h3 className="text-base font-semibold text-white">客户端 API Token 与权限范围</h3>
              <p className="text-xs text-[var(--text-muted)] mt-0.5">
                普通 MCP 客户端仅授予 `mcp:call` 与 `skills:read`，严格隔离管理端操作权限
              </p>
            </div>
            <div className="flex items-center gap-2">
              <GlassButton size="sm" onClick={load} disabled={loading}>
                <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} /> 刷新
              </GlassButton>
              <GlassButton variant="primary" size="sm" onClick={() => setCreateOpen(true)}>
                <Plus className="w-4 h-4" /> 签发新客户端 Token
              </GlassButton>
            </div>
          </div>

          <DataTable
            loading={loading}
            loadingText="正在加载已签发客户端 API Token..."
            emptyText="尚未签发客户端 API Token"
            data={tokens}
            columns={[
              {
                key: "name",
                header: "凭证名称 / 前缀",
                className: "w-[26%]",
                render: (t) => (
                  <div>
                    <span className="font-medium text-white">{t.name}</span>
                    <p className="text-[11px] font-mono text-sky-300">{t.token_prefix}...</p>
                  </div>
                ),
              },
              {
                key: "scopes",
                header: "授权范围 (Scopes)",
                className: "w-[30%]",
                render: (t) => (
                  <div className="flex flex-wrap gap-1.5">
                    {t.scopes.map((sc) => (
                      <span
                        key={sc}
                        className="text-[11px] font-mono px-2 py-0.5 rounded bg-white/10 text-emerald-300"
                      >
                        {sc}
                      </span>
                    ))}
                  </div>
                ),
              },
              {
                key: "skills",
                header: "可读授权技能",
                className: "w-[22%]",
                render: (t) => (
                  <span className="text-xs font-mono text-[var(--text-tertiary)]">
                    {t.allowed_skills.join(", ")}
                  </span>
                ),
              },
              {
                key: "enabled",
                header: "状态",
                className: "w-[10%]",
                render: (t) => (
                  <GlassSwitch
                    compact
                    checked={t.enabled}
                    onCheckedChange={async (checked) => {
                      await adminApi.toggleToken(t.id, checked)
                      load()
                    }}
                  />
                ),
              },
              {
                key: "actions",
                header: "操作",
                className: "w-[12%] text-right",
                render: (t) => (
                  <button
                    type="button"
                    onClick={() => setDeletingToken(t)}
                    className="p-1.5 rounded-lg hover:bg-red-500/20 text-red-400"
                    title="吊销并删除凭证"
                  >
                    <Trash2 className="w-4 h-4" />
                  </button>
                ),
              },
            ]}
          />
        </GlassCard>

        <GlassCard className="p-6 space-y-4">
          <div>
            <h3 className="text-base font-semibold text-white">管理与执行审计日志</h3>
            <p className="text-xs text-[var(--text-muted)]">
              记录后端变更、技能导入、凭证签发、脚本执行与备份恢复操作
            </p>
          </div>
          <DataTable
            loading={loading}
            loadingText="正在加载管理与执行审计日志..."
            emptyText="暂无审计记录"
            data={audits.slice(0, 30)}
            columns={[
              {
                key: "action",
                header: "事件动作",
                className: "w-[22%]",
                render: (a) => <span className="font-mono text-xs text-sky-300">{a.action}</span>,
              },
              {
                key: "target",
                header: "目标对象",
                className: "w-[24%]",
                render: (a) => (
                  <span className="font-mono text-xs text-white">
                    {a.target_type}:{a.target_id}
                  </span>
                ),
              },
              {
                key: "detail",
                header: "脱敏摘要",
                className: "w-[36%]",
                render: (a) => (
                  <span className="font-mono text-xs text-[var(--text-tertiary)] truncate block">
                    {JSON.stringify(a.detail)}
                  </span>
                ),
              },
              {
                key: "time",
                header: "时间",
                className: "w-[18%]",
                render: (a) => (
                  <span className="font-mono text-xs text-[var(--text-muted)]">
                    {a.created_at.slice(0, 19).replace("T", " ")}
                  </span>
                ),
              },
            ]}
          />
        </GlassCard>
      </div>

      {/* 签发新 Token 弹窗 */}
      <GlassModal
        isOpen={createOpen}
        onClose={() => setCreateOpen(false)}
        closeOnBackdrop
        title="签发客户端 API Token"
        subtitle="数据库仅存储 SHA-256 哈希，明文 Token 仅在创建成功后展示一次"
        size="lg"
        footer={
          <div className="flex justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setCreateOpen(false)}>
              取消
            </GlassButton>
            <GlassButton variant="primary" onClick={handleCreateToken}>
              立即生成凭证
            </GlassButton>
          </div>
        }
      >
        <div className="space-y-4">
          <div>
            <label className="block text-xs text-theme mb-1.5">客户端名称</label>
            <GlassInput
              placeholder="如：Claude Desktop / Codex CLI / 研发团队只读"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </div>
          <div className="space-y-2">
            <GlassSwitch
              checked={scopeMcp}
              onCheckedChange={setScopeMcp}
              label="允许调用 MCP 网关 (`mcp:call`)"
              description="可访问 /mcp 获取聚合工具清单并发起工具路由调用"
            />
            <GlassSwitch
              checked={scopeSkills}
              onCheckedChange={setScopeSkills}
              label="允许获取受限技能包 (`skills:read`)"
              description="可读取可见性设为 `authorized` 的 Agent Skills 索引与压缩包"
            />
            <GlassSwitch
              checked={scopeAdmin}
              onCheckedChange={setScopeAdmin}
              label="授予管理端完全权限 (`admin:*`)"
              description="谨慎开启：允许修改后端配置、导入技能与导出备份"
            />
          </div>
          <div>
            <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
              允许读取的授权技能 ID（`*` 表示全部，多个用英文逗号分隔）
            </label>
            <GlassInput
              value={allowedSkillsText}
              onChange={(e) => setAllowedSkillsText(e.target.value)}
            />
          </div>
        </div>
      </GlassModal>

      {/* 一次性明文展示弹窗 */}
      <GlassModal
        isOpen={Boolean(revealedToken)}
        onClose={() => setRevealedToken(null)}
        title="客户端 API Token 已签发（请立即复制保存）"
        size="lg"
        footer={
          <GlassButton variant="primary" onClick={() => setRevealedToken(null)}>
            我已安全保存
          </GlassButton>
        }
      >
        {revealedToken && (
          <div className="space-y-3">
            <p className="text-xs text-amber-300">
              出于安全保护，网关仅保存该凭证的 SHA-256 摘要，关闭此窗口后将无法再次查看完整明文。
            </p>
            <CodeViewer
              language="text"
              filename="bearer_token.txt"
              code={`Authorization: Bearer ${revealedToken.raw_token}`}
            />
          </div>
        )}
      </GlassModal>

      <GlassConfirmModal
        isOpen={Boolean(deletingToken)}
        onClose={() => setDeletingToken(null)}
        onConfirm={async () => {
          if (!deletingToken) return
          await adminApi.deleteToken(deletingToken.id)
          setNotice(`已吊销凭证 ${deletingToken.name}`)
          setDeletingToken(null)
          load()
        }}
        title="确认吊销客户端凭证"
        description={`确定吊销并永久删除凭证「${deletingToken?.name || ""}」吗？使用该 Token 的客户端将立即失去访问权限。`}
        confirmLabel="确认吊销"
      />

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
