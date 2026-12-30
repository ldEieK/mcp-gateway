"use client"

import { useEffect, useState } from "react"
import { PageLayout, DataTable } from "@/components/shared"
import {
  CodeViewer,
  GlassButton,
  GlassDrawer,
  GlassToast,
} from "@/components/glass"
import { adminApi, BackgroundTask, getSavedAdminToken } from "@/lib/api"
import {
  Activity,
  Archive,
  ArchiveRestore,
  CheckCircle2,
  XCircle,
  Loader2,
  RotateCcw,
  Ban,
  Eye,
  RefreshCw,
} from "lucide-react"

export default function TasksPage() {
  const [tasks, setTasks] = useState<BackgroundTask[]>([])
  const [initialLoading, setInitialLoading] = useState(true)
  const [refreshing, setRefreshing] = useState(false)
  const [archivingAll, setArchivingAll] = useState(false)
  const [search, setSearch] = useState("")
  const [statusFilter, setStatusFilter] = useState("全部活跃")
  const [selectedTask, setSelectedTask] = useState<BackgroundTask | null>(null)
  const [notice, setNotice] = useState<string | null>(null)

  const load = async (manual = false) => {
    if (manual) setRefreshing(true)
    try {
      const list = await adminApi.listTasks()
      setTasks(list)
      if (selectedTask) {
        const fresh = list.find((t) => t.id === selectedTask.id)
        if (fresh) setSelectedTask(fresh)
      }
    } catch (e) {
      setNotice(`读取任务列表失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setInitialLoading(false)
      if (manual) setRefreshing(false)
    }
  }

  useEffect(() => {
    load(false)
    const timer = setInterval(() => load(false), 3000)
    let es: EventSource | null = null
    try {
      const tok = getSavedAdminToken()
      const qs = tok ? `?token=${encodeURIComponent(tok)}` : ""
      es = new EventSource(`/api/admin/tasks/stream${qs}`)
      es.addEventListener("task_update", () => load(false))
    } catch {
      // fallback polling active
    }
    return () => {
      clearInterval(timer)
      es?.close()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const activeTasks = tasks.filter((t) => !t.archived)
  const archivedTasks = tasks.filter((t) => t.archived)
  const archivableCount = activeTasks.filter(
    (t) => t.status !== "running" && t.status !== "queued"
  ).length

  const handleToggleArchive = async (t: BackgroundTask, nextArchived: boolean) => {
    try {
      const updated = await adminApi.archiveTask(t.id, nextArchived)
      setNotice(nextArchived ? `已归档任务 ${t.id}` : `已将任务 ${t.id} 恢复至活跃列表`)
      if (selectedTask?.id === t.id) {
        setSelectedTask(updated)
      }
      load(false)
    } catch (e) {
      setNotice(`操作失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const handleArchiveCompleted = async () => {
    if (archivableCount === 0 || archivingAll) return
    setArchivingAll(true)
    try {
      const res = await adminApi.archiveCompletedTasks()
      setNotice(
        res.archived_count > 0
          ? `已一键归档 ${res.archived_count} 条已结束的历史任务`
          : "当前没有可归档的已结束任务"
      )
      load(false)
    } catch (e) {
      setNotice(`批量归档失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setArchivingAll(false)
    }
  }

  const filtered = tasks.filter((t) => {
    const q = search.trim().toLowerCase()
    const matchQ =
      !q ||
      t.id.toLowerCase().includes(q) ||
      t.target_name.toLowerCase().includes(q) ||
      t.task_type.toLowerCase().includes(q)

    if (!matchQ) return false

    if (statusFilter === "已归档") {
      return t.archived
    }
    if (t.archived) return false

    return (
      statusFilter === "全部活跃" ||
      (statusFilter === "执行中" && (t.status === "running" || t.status === "queued")) ||
      (statusFilter === "已完成" && t.status === "succeeded") ||
      (statusFilter === "失败/中断" &&
        (t.status === "failed" || t.status === "cancelled" || t.status === "unknown"))
    )
  })

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 mt-6">
        <PageLayout
          stats={[
            {
              title: "活跃任务",
              value: activeTasks.length,
              subtitle: `另有 ${archivedTasks.length} 条已归档`,
              icon: Activity,
            },
            {
              title: "排队 / 运行中",
              value: activeTasks.filter((t) => t.status === "queued" || t.status === "running").length,
              subtitle: "刷新或离开页面不丢失",
              icon: Loader2,
            },
            {
              title: "成功完成",
              value: activeTasks.filter((t) => t.status === "succeeded").length,
              subtitle: "含安装后二次校验",
              icon: CheckCircle2,
            },
            {
              title: "失败 / 取消 / 未知",
              value: activeTasks.filter(
                (t) => t.status === "failed" || t.status === "cancelled" || t.status === "unknown"
              ).length,
              subtitle: "保留完整错误日志与重试",
              icon: XCircle,
            },
          ]}
          searchPlaceholder="搜索任务 ID、关联技能/后端或任务类型..."
          searchValue={search}
          onSearchChange={setSearch}
          filterGroups={[
            {
              label: "任务视图",
              options: ["全部活跃", "执行中", "已完成", "失败/中断", "已归档"],
            },
          ]}
          selectedFilter={statusFilter}
          onFilterSelect={setStatusFilter}
          extraActions={
            <>
              <GlassButton
                size="sm"
                onClick={handleArchiveCompleted}
                disabled={archivableCount === 0 || archivingAll}
              >
                <Archive className="w-3.5 h-3.5" />
                {archivingAll ? "归档中..." : `归档已完成 (${archivableCount})`}
              </GlassButton>
              <GlassButton size="sm" onClick={() => load(true)} disabled={refreshing || initialLoading}>
                <RefreshCw className={`w-3.5 h-3.5 ${refreshing || initialLoading ? "animate-spin" : ""}`} /> 刷新
              </GlassButton>
            </>
          }
        >
          <DataTable
            loading={initialLoading || refreshing}
            loadingText="正在加载持续性后台任务列表..."
            emptyText={
              statusFilter === "已归档"
                ? "暂无已归档的历史任务"
                : "暂无活跃的持续性后台任务记录"
            }
            data={filtered}
            onRowClick={setSelectedTask}
            columns={[
              {
                key: "target",
                header: "关联对象 / 任务类型",
                className: "w-[28%]",
                render: (t) => (
                  <div className="space-y-0.5 min-w-0">
                    <div className="flex items-center gap-2 min-w-0">
                      <span className="font-medium text-white truncate">
                        {t.target_name || t.target_id}
                      </span>
                      {t.archived && (
                        <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/10 text-[var(--text-muted)] shrink-0">
                          已归档
                        </span>
                      )}
                    </div>
                    <span className="text-[11px] font-mono text-[var(--text-muted)] block truncate">
                      {t.task_type} · {t.id}
                    </span>
                  </div>
                ),
              },
              {
                key: "stage",
                header: "当前阶段与说明",
                className: "w-[32%]",
                render: (t) => (
                  <div className="space-y-1">
                    <p className="text-xs text-[var(--text-secondary)] truncate">
                      {t.stage_message}
                    </p>
                    {typeof t.progress_percent === "number" ? (
                      <div className="w-44 h-1.5 rounded-full bg-white/10 overflow-hidden">
                        <div
                          className="h-full bg-theme-gradient"
                          style={{ width: `${Math.min(100, Math.max(0, t.progress_percent))}%` }}
                        />
                      </div>
                    ) : (
                      <p className="text-[11px] text-[var(--text-muted)] truncate">
                        阶段: {t.stage} {t.current_item ? `· ${t.current_item}` : ""}
                      </p>
                    )}
                  </div>
                ),
              },
              {
                key: "status",
                header: "状态",
                className: "w-[13%]",
                render: (t) => (
                  <span
                    className={`inline-flex px-2.5 py-0.5 rounded-full text-[11px] font-medium ${
                      t.status === "succeeded"
                        ? "bg-emerald-500/20 text-emerald-300"
                        : t.status === "running" || t.status === "queued"
                          ? "bg-sky-500/20 text-sky-300"
                          : t.status === "failed"
                            ? "bg-red-500/20 text-red-300"
                            : "bg-amber-500/20 text-amber-300"
                    }`}
                  >
                    {t.status}
                  </span>
                ),
              },
              {
                key: "time",
                header: "更新时间",
                className: "w-[12%]",
                render: (t) => (
                  <span className="text-xs font-mono tabular-nums text-[var(--text-muted)]">
                    {(() => {
                      const d = new Date(t.updated_at)
                      return Number.isNaN(d.getTime())
                        ? t.updated_at.slice(11, 19)
                        : d.toLocaleTimeString("zh-CN", {
                            timeZone: "Asia/Shanghai",
                            hour12: false,
                            hour: "2-digit",
                            minute: "2-digit",
                            second: "2-digit",
                          })
                    })()}
                  </span>
                ),
              },
              {
                key: "actions",
                header: "操作",
                className: "w-[15%] text-right",
                render: (t) => {
                  const isRunning = t.status === "running" || t.status === "queued"
                  return (
                    <div
                      className="inline-flex items-center justify-end gap-1"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {isRunning && t.cancellable && (
                        <button
                          type="button"
                          onClick={async () => {
                            await adminApi.cancelTask(t.id)
                            setNotice(`已请求取消任务 ${t.id}`)
                            load()
                          }}
                          title="取消任务"
                          className="p-1.5 rounded-lg hover:bg-red-500/20 text-red-400"
                        >
                          <Ban className="w-4 h-4" />
                        </button>
                      )}
                      {(t.status === "failed" ||
                        t.status === "cancelled" ||
                        t.status === "unknown") &&
                        t.retryable && (
                          <button
                            type="button"
                            onClick={async () => {
                              const nt = await adminApi.retryTask(t.id)
                              setNotice(`已创建重试任务 ${nt.id}`)
                              setSelectedTask(nt)
                              load()
                            }}
                            title="重试任务"
                            className="p-1.5 rounded-lg hover:bg-emerald-500/20 text-emerald-300"
                          >
                            <RotateCcw className="w-4 h-4" />
                          </button>
                        )}
                      {!isRunning && (
                        <button
                          type="button"
                          onClick={() => handleToggleArchive(t, !t.archived)}
                          title={t.archived ? "恢复至活跃列表" : "归档此任务"}
                          className="p-1.5 rounded-lg hover:bg-white/10 text-[var(--text-secondary)] hover:text-white"
                        >
                          {t.archived ? (
                            <ArchiveRestore className="w-4 h-4" />
                          ) : (
                            <Archive className="w-4 h-4" />
                          )}
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => setSelectedTask(t)}
                        title="查看完整实时日志"
                        className="p-1.5 rounded-lg hover:bg-white/10 text-white/80"
                      >
                        <Eye className="w-4 h-4" />
                      </button>
                    </div>
                  )
                },
              },
            ]}
          />
        </PageLayout>
      </div>

      <GlassDrawer
        isOpen={Boolean(selectedTask)}
        onClose={() => setSelectedTask(null)}
        size="xl"
        title={selectedTask?.target_name || "任务执行详情"}
        subtitle={
          selectedTask
            ? `${selectedTask.id} · 状态: ${selectedTask.status} · 阶段: ${selectedTask.stage}${
                selectedTask.archived ? " · 已归档" : ""
              }`
            : ""
        }
        footer={
          selectedTask && (
            <div className="flex items-center justify-end gap-2">
              {(selectedTask.status === "running" || selectedTask.status === "queued") &&
                selectedTask.cancellable && (
                  <GlassButton
                    size="sm"
                    variant="danger"
                    onClick={async () => {
                      await adminApi.cancelTask(selectedTask.id)
                      load()
                    }}
                  >
                    取消任务
                  </GlassButton>
                )}
              {(selectedTask.status === "failed" ||
                selectedTask.status === "cancelled" ||
                selectedTask.status === "unknown") &&
                selectedTask.retryable && (
                  <GlassButton
                    size="sm"
                    variant="primary"
                    onClick={async () => {
                      const nt = await adminApi.retryTask(selectedTask.id)
                      setSelectedTask(nt)
                      load()
                    }}
                  >
                    立即重试
                  </GlassButton>
                )}
              {selectedTask.status !== "running" && selectedTask.status !== "queued" && (
                <GlassButton
                  size="sm"
                  onClick={() => handleToggleArchive(selectedTask, !selectedTask.archived)}
                >
                  {selectedTask.archived ? (
                    <>
                      <ArchiveRestore className="w-3.5 h-3.5" /> 取消归档
                    </>
                  ) : (
                    <>
                      <Archive className="w-3.5 h-3.5" /> 归档任务
                    </>
                  )}
                </GlassButton>
              )}
              <GlassButton size="sm" variant="ghost" onClick={() => setSelectedTask(null)}>
                关闭
              </GlassButton>
            </div>
          )
        }
      >
        {selectedTask && (
          <div className="space-y-4">
            {selectedTask.error_detail && (
              <div className="p-3.5 rounded-xl bg-red-500/15 border border-red-500/35 text-xs text-red-200 whitespace-pre-wrap font-mono">
                {selectedTask.error_detail}
              </div>
            )}
            <CodeViewer
              code={selectedTask.logs_text || "暂无输出日志"}
              language="text"
              filename={`${selectedTask.id}.log`}
              maxHeight="460px"
              defaultWrap
            />
          </div>
        )}
      </GlassDrawer>

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
