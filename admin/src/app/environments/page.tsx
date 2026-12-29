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
  GlassToast,
} from "@/components/glass"
import {
  adminApi,
  PythonRuntimeOverview,
  ScriptExecutionResult,
  SkillRecord,
} from "@/lib/api"
import {
  Terminal,
  Play,
  DownloadCloud,
  AlertTriangle,
  CheckCircle2,
  Trash2,
  Layers,
  RefreshCw,
  Loader2,
} from "lucide-react"

function needsDepsInstall(s: SkillRecord): boolean {
  if (!s.has_python_scripts) return false
  if (s.deps_status === "installing" || s.deps_status === "not_applicable") return false
  if (
    s.deps_status === "missing" ||
    s.deps_status === "conflict" ||
    s.deps_status === "failed" ||
    s.deps_report.missing_count > 0 ||
    s.deps_report.conflict_count > 0
  ) {
    return true
  }
  return false
}

export default function EnvironmentsPage() {
  const [overview, setOverview] = useState<PythonRuntimeOverview | null>(null)
  const [skills, setSkills] = useState<SkillRecord[]>([])
  const [loading, setLoading] = useState(true)
  const [installingId, setInstallingId] = useState<string | null>(null)
  const [search, setSearch] = useState("")
  const [statusFilter, setStatusFilter] = useState("全部技能")
  const [notice, setNotice] = useState<string | null>(null)

  // Dependency report & script runner drawer
  const [activeSkill, setActiveSkill] = useState<SkillRecord | null>(null)
  const [selectedScript, setSelectedScript] = useState("")
  const [argsInput, setArgsInput] = useState("")
  const [runningScript, setRunningScript] = useState(false)
  const [runResult, setRunResult] = useState<ScriptExecutionResult | null>(null)

  // Orphan venv cleanup preview modal
  const [cleanupPreview, setCleanupPreview] = useState<{
    orphan_count: number
    estimated_freed_bytes: number
    environments: { dir_name: string; skill_id?: string; size_bytes: number }[]
  } | null>(null)

  const load = async () => {
    setLoading(true)
    try {
      const [ov, skList] = await Promise.all([
        adminApi.getPythonOverview(),
        adminApi.listSkills(),
      ])
      setOverview(ov)
      setSkills(skList)
      setActiveSkill((prev) =>
        prev ? skList.find((item) => item.skill_id === prev.skill_id) || prev : null
      )
    } catch (e) {
      setNotice(`加载 Python 环境失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
  }, [])

  const openSkillEnvDrawer = (sk: SkillRecord) => {
    setActiveSkill(sk)
    setSelectedScript(sk.deps_report.script_files[0] || "")
    setArgsInput("")
    setRunResult(null)
  }

  const handleInstallDeps = async (sk: SkillRecord, strategy?: string) => {
    if (!needsDepsInstall(sk) || installingId === sk.skill_id) return
    setInstallingId(sk.skill_id)
    try {
      const task = await adminApi.installSkillDeps(sk.skill_id, strategy)
      setNotice(`已启动可见依赖安装任务 (${task.id})`)
      window.dispatchEvent(new CustomEvent("mcp-gateway:open-tasks"))
      await load()
      setTimeout(load, 2400)
    } catch (e) {
      setNotice(`创建安装任务失败：${e instanceof Error ? e.message : String(e)}`)
      await load()
    } finally {
      setInstallingId(null)
    }
  }

  const handleExecuteScript = async () => {
    if (!activeSkill || !selectedScript) return
    setRunningScript(true)
    setRunResult(null)
    try {
      const args = argsInput
        .split(/\s+/)
        .map((s) => s.trim())
        .filter(Boolean)
      const res = await adminApi.executeSkillScript(activeSkill.skill_id, {
        script_path: selectedScript,
        args,
      })
      setRunResult(res)
      setNotice(
        res.exit_code === 0
          ? `脚本执行完成 (${res.duration_ms}ms)`
          : `脚本返回非零退出码 (${res.exit_code})`
      )
    } catch (e) {
      setNotice(`执行失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setRunningScript(false)
    }
  }

  const openCleanupModal = async () => {
    try {
      const preview = await adminApi.cleanupPythonVenvs(true)
      setCleanupPreview(preview)
    } catch (e) {
      setNotice(`检查可清理环境失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const filtered = skills.filter((s) => {
    const q = search.trim().toLowerCase()
    const matchQ = !q || s.skill_id.toLowerCase().includes(q)
    const matchF =
      statusFilter === "全部技能" ||
      (statusFilter === "含 Python 脚本" && s.has_python_scripts) ||
      (statusFilter === "缺失/冲突依赖" && needsDepsInstall(s))
    return matchQ && matchF
  })

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 mt-6">
        <PageLayout
          stats={[
            {
              title: "Python 3 解释器",
              value: overview?.python_version || "检测中",
              subtitle: `默认策略: ${overview?.default_env_strategy || "shared"}`,
              icon: Terminal,
            },
            {
              title: "共享环境已装包",
              value: overview?.shared_packages.length ?? 0,
              subtitle: overview?.shared_env_initialized ? "共享 venv 已就绪" : "按需首次初始化",
              icon: Layers,
            },
            {
              title: "独立虚拟环境数",
              value: overview?.isolated_envs.length ?? 0,
              subtitle: "冲突或高耦合技能按需隔离",
              icon: CheckCircle2,
            },
            {
              title: "待安装依赖技能",
              value: skills.filter(needsDepsInstall).length,
              subtitle: "已就绪技能自动锁定防重",
              icon: AlertTriangle,
            },
          ]}
          searchPlaceholder="搜索技能 ID 查看依赖报告或运行测试..."
          searchValue={search}
          onSearchChange={setSearch}
          filterGroups={[
            {
              label: "环境筛选",
              options: ["全部技能", "含 Python 脚本", "缺失/冲突依赖"],
            },
          ]}
          selectedFilter={statusFilter}
          onFilterSelect={setStatusFilter}
          extraActions={
            <div className="flex items-center gap-2">
              <GlassButton size="sm" onClick={load} disabled={loading}>
                <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} /> 刷新
              </GlassButton>
              <GlassButton size="sm" onClick={openCleanupModal}>
                <Trash2 className="w-3.5 h-3.5" /> 环境空间清理预检
              </GlassButton>
            </div>
          }
        >
          <DataTable
            loading={loading}
            loadingText="正在同步 Python 3 运行环境与技能依赖..."
            emptyText="暂无技能记录"
            data={filtered.map((s) => ({ ...s, id: s.skill_id }))}
            onRowClick={openSkillEnvDrawer}
            columns={[
              {
                key: "skill_id",
                header: "技能标识",
                className: "w-[22%]",
                render: (s) => (
                  <div>
                    <span className="font-mono font-semibold text-white">{s.skill_id}</span>
                    <p className="text-[11px] text-[var(--text-muted)]">
                      {s.has_python_scripts
                        ? `${s.deps_report.script_files.length} 个 .py 脚本`
                        : "纯文档资源（不分配 venv）"}
                    </p>
                  </div>
                ),
              },
              {
                key: "strategy",
                header: "环境隔离策略",
                className: "w-[20%]",
                render: (s) =>
                  s.has_python_scripts ? (
                    <div onClick={(e) => e.stopPropagation()} className="w-40">
                      <GlassSelect
                        value={s.env_strategy}
                        onValueChange={async (val) => {
                          await adminApi.updateSkillMeta(s.skill_id, { env_strategy: val })
                          setNotice(`已更新 ${s.skill_id} 环境策略为 ${val}`)
                          load()
                        }}
                        options={[
                          { value: "inherit", label: "跟随全局默认" },
                          { value: "shared", label: "共享基础环境" },
                          { value: "isolated", label: "独立虚拟环境" },
                        ]}
                      />
                    </div>
                  ) : (
                    <span className="text-xs text-[var(--text-muted)]">无需运行环境</span>
                  ),
              },
              {
                key: "summary",
                header: "静态依赖检测摘要",
                className: "w-[34%]",
                render: (s) => {
                  const rep = s.deps_report
                  if (!s.has_python_scripts) {
                    return <span className="text-xs text-[var(--text-muted)]">—</span>
                  }
                  return (
                    <div className="space-y-0.5 text-xs">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="text-[var(--text-tertiary)]">
                          标准库:{rep.stdlib_modules.length}
                        </span>
                        <span className="text-emerald-300">已就绪:{rep.satisfied_count}</span>
                        <span
                          className={
                            rep.missing_count > 0 ? "text-amber-300 font-medium" : "text-[var(--text-muted)]"
                          }
                        >
                          缺失:{rep.missing_count}
                        </span>
                        {rep.conflict_count > 0 && (
                          <span className="text-red-300 font-medium">
                            冲突:{rep.conflict_count}
                          </span>
                        )}
                      </div>
                      <p className="text-[11px] text-[var(--text-muted)] truncate">
                        {rep.recommendation_reason}
                      </p>
                    </div>
                  )
                },
              },
              {
                key: "actions",
                header: "操作",
                className: "w-[24%] text-right",
                render: (s) => {
                  if (!s.has_python_scripts) {
                    return (
                      <span className="text-xs text-[var(--text-muted)] select-none">无需依赖</span>
                    )
                  }
                  const isInstalling =
                    s.deps_status === "installing" || installingId === s.skill_id
                  const canInstall = needsDepsInstall(s)
                  return (
                    <div className="inline-flex items-center justify-end gap-1.5">
                      {isInstalling ? (
                        <span className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg bg-sky-500/15 border border-sky-500/30 text-sky-300 text-xs font-medium select-none">
                          <Loader2 className="w-3.5 h-3.5 animate-spin" />
                          安装中...
                        </span>
                      ) : canInstall ? (
                        <GlassButton
                          size="sm"
                          onClick={() =>
                            handleInstallDeps(
                              s,
                              s.deps_report.recommend_isolated ? "isolated" : undefined
                            )
                          }
                        >
                          <DownloadCloud className="w-3.5 h-3.5" />
                          {s.deps_status === "failed"
                            ? "重试安装"
                            : s.deps_report.recommend_isolated
                              ? "隔离安装依赖"
                              : `安装缺失 (${s.deps_report.missing_count || 1})`}
                        </GlassButton>
                      ) : (
                        <span
                          className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-emerald-500/12 border border-emerald-500/25 text-emerald-300 text-xs font-medium select-none"
                          title="所有 Python 依赖均已安装并校验通过，无需重复执行"
                        >
                          <CheckCircle2 className="w-3.5 h-3.5" />
                          依赖已就绪
                        </span>
                      )}
                      <GlassButton
                        size="sm"
                        variant="primary"
                        onClick={() => openSkillEnvDrawer(s)}
                      >
                        <Play className="w-3.5 h-3.5" /> 运行
                      </GlassButton>
                    </div>
                  )
                },
              },
            ]}
          />
        </PageLayout>
      </div>

      {/* 依赖明细与受控脚本执行抽屉 */}
      <GlassDrawer
        isOpen={Boolean(activeSkill)}
        onClose={() => setActiveSkill(null)}
        size="xl"
        title={activeSkill ? `Python 3 环境与受控运行 · ${activeSkill.skill_id}` : "Python 运行环境"}
        subtitle="虚拟环境不等同于强安全沙箱；脚本以受控超时、输出限额与目录规范化边界运行"
        footer={
          <GlassButton variant="ghost" onClick={() => setActiveSkill(null)}>
            关闭
          </GlassButton>
        }
      >
        {activeSkill && (
          <div className="space-y-5">
            {activeSkill.deps_report.dynamic_import_warnings.length > 0 && (
              <div className="p-3.5 rounded-xl bg-amber-500/15 border border-amber-500/35 text-xs text-amber-200 space-y-1">
                <p className="font-semibold">静态分析局限性提示（可能存在未识别动态依赖）：</p>
                {activeSkill.deps_report.dynamic_import_warnings.map((w, i) => (
                  <p key={i} className="font-mono">
                    · {w}
                  </p>
                ))}
              </div>
            )}

            <div className="space-y-2.5">
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <p className="text-xs font-semibold text-white">依赖分析清单</p>
                {activeSkill.has_python_scripts && (
                  activeSkill.deps_status === "installing" ||
                  installingId === activeSkill.skill_id ? (
                    <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-sky-500/15 border border-sky-500/30 text-sky-300 text-xs font-medium">
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                      后台正在安装依赖...
                    </span>
                  ) : needsDepsInstall(activeSkill) ? (
                    <GlassButton
                      size="sm"
                      onClick={() =>
                        handleInstallDeps(
                          activeSkill,
                          activeSkill.deps_report.recommend_isolated ? "isolated" : undefined
                        )
                      }
                    >
                      <DownloadCloud className="w-3.5 h-3.5" />
                      {activeSkill.deps_status === "failed" ? "重试安装缺失依赖" : "安装缺失依赖"}
                    </GlassButton>
                  ) : (
                    <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-emerald-500/15 border border-emerald-500/25 text-emerald-300 text-xs font-medium select-none">
                      <CheckCircle2 className="w-3.5 h-3.5" />
                      所有依赖已安装就绪
                    </span>
                  )
                )}
              </div>
              <CodeViewer
                language="json"
                filename="dependency_analysis.json"
                maxHeight="260px"
                code={JSON.stringify(activeSkill.deps_report, null, 2)}
              />
            </div>

            {activeSkill.deps_report.script_files.length > 0 && (
              <div className="p-4 rounded-2xl bg-white/[0.03] border border-white/[0.08] space-y-3.5">
                <p className="text-xs font-semibold text-white">
                  显式脚本执行入口（点击即直接受控执行，无需二次弹窗确认）
                </p>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <div>
                    <label className="block text-xs text-[var(--text-tertiary)] mb-1">
                      选择技能内 `.py` 脚本
                    </label>
                    <GlassSelect
                      value={selectedScript}
                      onValueChange={setSelectedScript}
                      options={activeSkill.deps_report.script_files.map((p) => ({
                        value: p,
                        label: p,
                      }))}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-[var(--text-tertiary)] mb-1">
                      命令行参数（可选，空格分隔）
                    </label>
                    <GlassInput
                      placeholder="例如：--help"
                      value={argsInput}
                      onChange={(e) => setArgsInput(e.target.value)}
                    />
                  </div>
                </div>
                <div className="flex justify-end">
                  <GlassButton
                    size="sm"
                    variant="primary"
                    onClick={handleExecuteScript}
                    disabled={runningScript}
                  >
                    <Play className="w-3.5 h-3.5" />
                    {runningScript ? "执行中..." : "立即运行脚本"}
                  </GlassButton>
                </div>

                {runResult && (
                  <CodeViewer
                    language="text"
                    filename={`exit_${runResult.exit_code}_${runResult.duration_ms}ms.log`}
                    maxHeight="280px"
                    code={`# 环境: ${runResult.env_used}\n# 退出码: ${runResult.exit_code} · 耗时: ${runResult.duration_ms}ms\n\n[STDOUT]\n${runResult.stdout || "(empty)"}\n\n[STDERR]\n${runResult.stderr || "(empty)"}`}
                  />
                )}
              </div>
            )}
          </div>
        )}
      </GlassDrawer>

      {/* 无主孤立虚拟环境清理预检弹窗 */}
      <GlassModal
        isOpen={Boolean(cleanupPreview)}
        onClose={() => setCleanupPreview(null)}
        title="孤立 Python 虚拟环境清理预检"
        size="lg"
        footer={
          <div className="flex justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setCleanupPreview(null)}>
              关闭
            </GlassButton>
            {cleanupPreview && cleanupPreview.orphan_count > 0 && (
              <GlassButton
                variant="danger"
                onClick={async () => {
                  const done = await adminApi.cleanupPythonVenvs(false)
                  setCleanupPreview(null)
                  setNotice(`已清理 ${done.orphan_count} 个孤立虚拟环境`)
                  load()
                }}
              >
                确认释放空间
              </GlassButton>
            )}
          </div>
        }
      >
        {cleanupPreview && (
          <div className="space-y-3 text-xs">
            <p className="text-[var(--text-secondary)]">
              检测到 <strong className="text-white">{cleanupPreview.orphan_count}</strong>{" "}
              个不再关联任何在册技能的独立虚拟环境，预计可释放{" "}
              <strong className="text-emerald-300">
                {(cleanupPreview.estimated_freed_bytes / 1024 / 1024).toFixed(2)} MB
              </strong>{" "}
              空间（不会影响当前在用技能与共享基础环境）。
            </p>
            {cleanupPreview.environments.length > 0 && (
              <CodeViewer
                language="json"
                code={JSON.stringify(cleanupPreview.environments, null, 2)}
                maxHeight="200px"
              />
            )}
          </div>
        )}
      </GlassModal>

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
