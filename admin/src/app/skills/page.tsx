"use client"

import { useEffect, useRef, useState } from "react"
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
  SkillFileEntry,
  SkillRecord,
  SkillVersionEntry,
  UpstreamDiffPreview,
} from "@/lib/api"
import {
  Package,
  Upload,
  FolderOpen,
  GitBranch,
  Download,
  DownloadCloud,
  RefreshCw,
  Trash2,
  Eye,
  CheckCircle2,
  Globe,
  Terminal,
  Loader2,
  FileCode2,
  FileText,
  Edit,
  Save,
  X,
} from "lucide-react"

function needsDepsInstall(s: SkillRecord): boolean {
  if (!s.has_python_scripts) return false
  if (s.deps_status === "installing" || s.deps_status === "not_applicable") return false
  return (
    s.deps_status === "missing" ||
    s.deps_status === "conflict" ||
    s.deps_status === "failed" ||
    s.deps_report.missing_count > 0 ||
    s.deps_report.conflict_count > 0
  )
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export default function SkillsPage() {
  const [skills, setSkills] = useState<SkillRecord[]>([])
  const [loading, setLoading] = useState(true)
  const [installingId, setInstallingId] = useState<string | null>(null)
  const [search, setSearch] = useState("")
  const [sourceFilter, setSourceFilter] = useState("全部来源")
  const [notice, setNotice] = useState<string | null>(null)

  // Multi-tab Import Modal (Fixed height so switching tabs never jumps!)
  const [importOpen, setImportOpen] = useState(false)
  const [importTab, setImportTab] = useState<"folder" | "file" | "github">("folder")
  const [conflictPolicy, setConflictPolicy] = useState("reject")
  const [visibility, setVisibility] = useState("public")
  const [serverLocalPath, setServerLocalPath] = useState("")
  const [folderFiles, setFolderFiles] = useState<File[]>([])
  const [singleOrZipFile, setSingleOrZipFile] = useState<File | null>(null)
  const [ghRepoUrl, setGhRepoUrl] = useState("")
  const [ghRef, setGhRef] = useState("")
  const [ghSubdir, setGhSubdir] = useState("")
  const [ghToken, setGhToken] = useState("")
  const [importing, setImporting] = useState(false)
  const folderInputRef = useRef<HTMLInputElement>(null)

  // Skill Detail Drawer (Directory tree + file viewer + validation report + version history)
  const [activeSkill, setActiveSkill] = useState<SkillRecord | null>(null)
  const [drawerTab, setDrawerTab] = useState<"files" | "validation" | "deps" | "versions">("files")
  const [files, setFiles] = useState<SkillFileEntry[]>([])
  const [selectedFilePath, setSelectedFilePath] = useState("SKILL.md")
  const [selectedFileContent, setSelectedFileContent] = useState("")
  const [editingFile, setEditingFile] = useState(false)
  const [draftFileContent, setDraftFileContent] = useState("")
  const [savingFile, setSavingFile] = useState(false)
  const [versions, setVersions] = useState<SkillVersionEntry[]>([])

  // GitHub Upstream Diff Modal before overwriting
  const [diffPreview, setDiffPreview] = useState<UpstreamDiffPreview | null>(null)
  const [deleteTarget, setDeleteTarget] = useState<SkillRecord | null>(null)
  const [deleteAlsoVenv, setDeleteAlsoVenv] = useState(true)

  const load = async () => {
    setLoading(true)
    try {
      const list = await adminApi.listSkills()
      setSkills(list)
      setActiveSkill((prev) =>
        prev ? list.find((item) => item.skill_id === prev.skill_id) || prev : null
      )
    } catch (e) {
      setNotice(`加载技能库失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
  }, [])

  const openSkillDetail = async (sk: SkillRecord) => {
    setActiveSkill(sk)
    setDrawerTab("files")
    setSelectedFilePath("SKILL.md")
    setEditingFile(false)
    try {
      const [fList, mdRes, vList] = await Promise.all([
        adminApi.listSkillFiles(sk.skill_id),
        adminApi.readSkillFile(sk.skill_id, "SKILL.md").catch(() => ({ content: "" })),
        adminApi.listSkillVersions(sk.skill_id),
      ])
      setFiles(fList)
      setSelectedFileContent(mdRes.content)
      setDraftFileContent(mdRes.content)
      setVersions(vList)
    } catch (e) {
      setNotice(`读取技能详情失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const handleSelectFile = async (path: string) => {
    if (!activeSkill) return
    setSelectedFilePath(path)
    setEditingFile(false)
    try {
      const res = await adminApi.readSkillFile(activeSkill.skill_id, path)
      setSelectedFileContent(res.content)
      setDraftFileContent(res.content)
    } catch (e) {
      setSelectedFileContent(`读取文件失败: ${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const handleSaveSkillFile = async () => {
    if (!activeSkill) return
    setSavingFile(true)
    try {
      const updated = await adminApi.saveSkillFile(
        activeSkill.skill_id,
        selectedFilePath,
        draftFileContent
      )
      setSelectedFileContent(draftFileContent)
      setActiveSkill(updated)
      setEditingFile(false)
      const fList = await adminApi.listSkillFiles(activeSkill.skill_id)
      setFiles(fList)
      setNotice(`已保存 ${selectedFilePath} 并完成规范复检`)
      load()
    } catch (e) {
      setNotice(`保存文件失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSavingFile(false)
    }
  }

  const handleInstallDeps = async (sk: SkillRecord) => {
    if (!needsDepsInstall(sk) || installingId === sk.skill_id) return
    setInstallingId(sk.skill_id)
    try {
      const task = await adminApi.installSkillDeps(
        sk.skill_id,
        sk.deps_report.recommend_isolated ? "isolated" : undefined
      )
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

  const handleImportSubmit = async () => {
    setImporting(true)
    try {
      if (importTab === "folder") {
        if (folderFiles.length > 0) {
          const fd = new FormData()
          fd.append("source_type", "local_dir")
          fd.append("conflict_policy", conflictPolicy)
          fd.append("visibility", visibility)
          folderFiles.forEach((f) => {
            const rel = (f as File & { webkitRelativePath?: string }).webkitRelativePath || f.name
            fd.append("relative_path", rel)
            fd.append("files", f)
          })
          const res = await adminApi.importSkillUpload(fd)
          setNotice(`成功从本地文件夹导入 ${res.imported_count} 个技能包`)
        } else if (serverLocalPath.trim()) {
          const res = await adminApi.importSkillLocalDir({
            path: serverLocalPath.trim(),
            conflict_policy: conflictPolicy,
            visibility,
          })
          setNotice(`成功从服务器目录导入 ${res.imported_count} 个技能包`)
        } else {
          setNotice("请选择本地技能文件夹或填写服务器目录路径")
          setImporting(false)
          return
        }
        setImportOpen(false)
        load()
      } else if (importTab === "file") {
        if (!singleOrZipFile) {
          setNotice("请选择 `SKILL.md` 文件或 `.zip` 技能归档包")
          setImporting(false)
          return
        }
        const fd = new FormData()
        fd.append("source_type", "local_file")
        fd.append("conflict_policy", conflictPolicy)
        fd.append("visibility", visibility)
        if (singleOrZipFile.name.toLowerCase().endsWith(".zip")) {
          fd.append("archive", singleOrZipFile)
        } else {
          fd.append("relative_path", singleOrZipFile.name)
          fd.append("files", singleOrZipFile)
        }
        const res = await adminApi.importSkillUpload(fd)
        setNotice(`成功导入 ${res.imported_count} 个技能包`)
        setImportOpen(false)
        load()
      } else {
        if (!ghRepoUrl.trim()) {
          setNotice("请填写 GitHub 仓库 URL")
          setImporting(false)
          return
        }
        const task = await adminApi.importSkillGitHub({
          repo_url: ghRepoUrl.trim(),
          git_ref: ghRef.trim(),
          subdir: ghSubdir.trim(),
          github_token: ghToken.trim(),
          conflict_policy: conflictPolicy,
          visibility,
        })
        setImportOpen(false)
        setNotice(`已启动 GitHub 技能拉取任务 (${task.id})`)
        window.dispatchEvent(new CustomEvent("mcp-gateway:open-tasks"))
        setTimeout(load, 2500)
      }
    } catch (e) {
      setNotice(`导入失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setImporting(false)
    }
  }

  const handleCheckGitHubDiff = async (sk: SkillRecord) => {
    try {
      const diff = await adminApi.checkGitHubDiff(sk.skill_id)
      setDiffPreview(diff)
      load()
    } catch (e) {
      setNotice(`检查上游更新失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const filtered = skills.filter((s) => {
    const q = search.trim().toLowerCase()
    const matchQ =
      !q ||
      s.skill_id.toLowerCase().includes(q) ||
      s.description.toLowerCase().includes(q) ||
      s.source_uri.toLowerCase().includes(q)
    const matchS =
      sourceFilter === "全部来源" ||
      (sourceFilter === "本地目录" && s.source_type === "local_dir") ||
      (sourceFilter === "文件/归档" && s.source_type === "local_file") ||
      (sourceFilter === "GitHub" && s.source_type === "github") ||
      (sourceFilter === "内置示例" && s.source_type === "builtin")
    return matchQ && matchS
  })

  const viewerLanguage: "python" | "json" | "text" = selectedFilePath.endsWith(".py")
    ? "python"
    : selectedFilePath.endsWith(".json")
      ? "json"
      : "text"

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 mt-6">
        <PageLayout
          stats={[
            {
              title: "技能总数",
              value: skills.length,
              subtitle: "Agent Skills 开放规范",
              icon: Package,
            },
            {
              title: "对外公开分发",
              value: skills.filter((s) => s.enabled && s.visibility === "public").length,
              subtitle: "/api/public/skills 可发现",
              icon: Globe,
            },
            {
              title: "规范校验通过",
              value: skills.filter((s) => s.validation_status !== "invalid").length,
              subtitle: "保留原始目录与资源",
              icon: CheckCircle2,
            },
            {
              title: "含 Python 3 脚本",
              value: skills.filter((s) => s.has_python_scripts).length,
              subtitle: "导入仅静态分析不自动执行",
              icon: Terminal,
            },
          ]}
          searchPlaceholder="搜索技能名称、描述或来源仓库..."
          searchValue={search}
          onSearchChange={setSearch}
          filterGroups={[
            {
              label: "导入来源",
              options: ["全部来源", "本地目录", "文件/归档", "GitHub", "内置示例"],
            },
          ]}
          selectedFilter={sourceFilter}
          onFilterSelect={setSourceFilter}
          extraActions={
            <GlassButton size="sm" onClick={load} disabled={loading}>
              <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} /> 刷新
            </GlassButton>
          }
          addButtonLabel="导入技能包"
          onAddClick={() => setImportOpen(true)}
        >
          <DataTable
            loading={loading}
            loadingText="正在同步 Agent Skills 技能库..."
            emptyText="技能库为空，支持从本地文件夹、SKILL.md / ZIP 归档或 GitHub 仓库导入标准 Agent Skills"
            data={filtered.map((s) => ({ ...s, id: s.skill_id }))}
            onRowClick={openSkillDetail}
            columns={[
              {
                key: "name",
                header: "技能标识 / 描述",
                className: "w-[28%]",
                render: (s) => (
                  <div className="space-y-0.5 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-mono font-semibold text-white">{s.skill_id}</span>
                      <span className="text-[11px] font-mono px-1.5 py-0.5 rounded bg-white/10 text-sky-300">
                        v{s.version}
                      </span>
                      {s.has_upstream_update && (
                        <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-amber-500/20 text-amber-300">
                          有上游更新
                        </span>
                      )}
                    </div>
                    <p className="text-xs text-[var(--text-tertiary)] truncate">{s.description}</p>
                  </div>
                ),
              },
              {
                key: "source",
                header: "来源与版本追踪",
                className: "w-[22%]",
                render: (s) => (
                  <div className="space-y-0.5 min-w-0">
                    <span className="text-xs text-white/85">{s.source_type}</span>
                    <p className="text-[11px] font-mono text-[var(--text-muted)] truncate">
                      {s.source_uri || "local"}
                      {s.upstream_commit ? ` @ ${s.upstream_commit.slice(0, 7)}` : ""}
                    </p>
                  </div>
                ),
              },
              {
                key: "status",
                header: "校验 / Python 依赖 / 权限",
                className: "w-[26%]",
                render: (s) => {
                  const pyLabel = !s.has_python_scripts
                    ? "无 Py 脚本"
                    : s.deps_status === "installing"
                      ? "Py 安装中"
                      : needsDepsInstall(s)
                        ? s.deps_status === "conflict"
                          ? "Py 依赖冲突"
                          : s.deps_status === "failed"
                            ? "Py 安装失败"
                            : `Py 缺依赖 (${s.deps_report.missing_count || 1})`
                        : "Py 依赖就绪"
                  const pyClass = !s.has_python_scripts
                    ? "bg-white/10 text-white/65"
                    : s.deps_status === "installing"
                      ? "bg-sky-500/20 text-sky-300"
                      : needsDepsInstall(s)
                        ? s.deps_status === "conflict" || s.deps_status === "failed"
                          ? "bg-red-500/20 text-red-300"
                          : "bg-amber-500/20 text-amber-300"
                        : "bg-emerald-500/20 text-emerald-300"
                  return (
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span
                        className={`text-[11px] px-2 py-0.5 rounded-full ${
                          s.validation_status === "valid"
                            ? "bg-emerald-500/20 text-emerald-300"
                            : s.validation_status === "warning"
                              ? "bg-amber-500/20 text-amber-300"
                              : "bg-red-500/20 text-red-300"
                        }`}
                      >
                        校验:{s.validation_status}
                      </span>
                      <span className={`text-[11px] px-2 py-0.5 rounded-full ${pyClass}`}>
                        {pyLabel}
                      </span>
                      <span className="text-[11px] px-2 py-0.5 rounded-full bg-sky-500/15 text-sky-300">
                        {s.visibility}
                      </span>
                    </div>
                  )
                },
              },
              {
                key: "size",
                header: "资源",
                className: "w-[8%]",
                render: (s) => (
                  <span className="text-xs tabular-nums text-[var(--text-tertiary)]">
                    {s.file_count} 文件
                  </span>
                ),
              },
              {
                key: "actions",
                header: "操作",
                className: "w-[16%] text-right",
                render: (s) => (
                  <div className="inline-flex items-center justify-end gap-1">
                    {s.source_type === "github" && (
                      <button
                        type="button"
                        onClick={() => handleCheckGitHubDiff(s)}
                        title="检查 GitHub 上游变更并对比差异"
                        className="p-1.5 rounded-lg hover:bg-amber-500/20 text-amber-300"
                      >
                        <GitBranch className="w-4 h-4" />
                      </button>
                    )}
                    <a
                      href={adminApi.downloadSkillExportUrl(s.skill_id)}
                      title="导出标准 Agent Skills 压缩包"
                      className="p-1.5 rounded-lg hover:bg-white/10 text-white/80"
                    >
                      <Download className="w-4 h-4" />
                    </a>
                    <button
                      type="button"
                      onClick={() => openSkillDetail(s)}
                      title="查看目录树与校验报告"
                      className="p-1.5 rounded-lg hover:bg-white/10 text-white/80"
                    >
                      <Eye className="w-4 h-4" />
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setDeleteTarget(s)
                        setDeleteAlsoVenv(true)
                      }}
                      title="删除技能"
                      className="p-1.5 rounded-lg hover:bg-red-500/20 text-red-400"
                    >
                      <Trash2 className="w-4 h-4" />
                    </button>
                  </div>
                ),
              },
            ]}
          />
        </PageLayout>
      </div>

      {/* 多标签技能导入弹窗：禁止点击遮罩关闭防止丢失参数；固定高度 height="lg"，切换标签页不跳动 */}
      <GlassModal
        isOpen={importOpen}
        onClose={() => setImportOpen(false)}
        title="导入 Agent Skills 标准技能包"
        subtitle="保留原始 SKILL.md、scripts/、references/、assets/ 目录结构；导入时自动执行规范校验与 Python 3 静态依赖检测，绝不自动运行脚本"
        size="3xl"
        height="lg"
        subHeader={
          <div className="flex items-center gap-2">
            {[
              { id: "folder" as const, label: "本地文件夹（支持多技能）", icon: FolderOpen },
              { id: "file" as const, label: "单文件 SKILL.md / ZIP 包", icon: Upload },
              { id: "github" as const, label: "GitHub 仓库导入", icon: GitBranch },
            ].map((t) => {
              const Icon = t.icon
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setImportTab(t.id)}
                  className={`px-3.5 py-1.5 rounded-xl text-xs font-medium flex items-center gap-1.5 transition-colors ${
                    importTab === t.id
                      ? "bg-theme-gradient text-white"
                      : "bg-white/[0.05] text-[var(--text-tertiary)] hover:text-white"
                  }`}
                >
                  <Icon className="w-3.5 h-3.5" />
                  {t.label}
                </button>
              )
            })}
          </div>
        }
        footer={
          <div className="flex justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setImportOpen(false)}>
              取消
            </GlassButton>
            <GlassButton variant="primary" onClick={handleImportSubmit} disabled={importing}>
              {importing ? "正在校验并导入..." : "开始导入"}
            </GlassButton>
          </div>
        }
      >
        <div className="space-y-4">
          {importTab === "folder" && (
            <div className="space-y-4">
              <div className="p-5 rounded-2xl border border-dashed border-white/20 bg-white/[0.02] text-center space-y-2.5">
                <input
                  ref={folderInputRef}
                  type="file"
                  multiple
                  // @ts-expect-error webkitdirectory is standard in modern browsers for directory upload
                  webkitdirectory="true"
                  className="hidden"
                  onChange={(e) => setFolderFiles(Array.from(e.target.files || []))}
                />
                <p className="text-sm text-white font-medium">
                  方式一：从浏览器选择本地技能文件夹（支持一次包含多个子技能目录）
                </p>
                <p className="text-xs text-[var(--text-muted)]">
                  {folderFiles.length > 0
                    ? `已选择 ${folderFiles.length} 个文件`
                    : "自动扫描目录内的 SKILL.md 并校验目录结构"}
                </p>
                <GlassButton
                  size="sm"
                  className="mx-auto"
                  onClick={() => folderInputRef.current?.click()}
                >
                  <FolderOpen className="w-4 h-4" /> 选择本地文件夹
                </GlassButton>
              </div>

              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  方式二：或直接填写网关宿主机可读目录路径（支持批量导入）
                </label>
                <GlassInput
                  placeholder="例如：./examples/skills 或 /opt/agent-skills"
                  value={serverLocalPath}
                  onChange={(e) => setServerLocalPath(e.target.value)}
                />
              </div>
            </div>
          )}

          {importTab === "file" && (
            <div className="p-6 rounded-2xl border border-dashed border-white/20 bg-white/[0.02] text-center space-y-3">
              <p className="text-sm text-white font-medium">
                上传单个 `SKILL.md`（自动归档为独立标准技能目录）或 `.zip` 完整技能归档包
              </p>
              <p className="text-xs text-[var(--text-muted)]">
                自动执行路径穿越拦截、符号链接拒绝与危险可执行文件检查
              </p>
              <input
                type="file"
                accept=".md,.zip"
                onChange={(e) => setSingleOrZipFile(e.target.files?.[0] || null)}
                className="block mx-auto text-xs text-[var(--text-secondary)]"
              />
            </div>
          )}

          {importTab === "github" && (
            <div className="space-y-3.5">
              <div>
                <label className="block text-xs text-theme mb-1.5">GitHub 仓库 URL</label>
                <GlassInput
                  placeholder="https://github.com/agentskills/agentskills"
                  value={ghRepoUrl}
                  onChange={(e) => setGhRepoUrl(e.target.value)}
                />
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
                <div>
                  <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                    分支 / Tag / Commit（留空使用默认分支）
                  </label>
                  <GlassInput
                    placeholder="如：main / v1.0.0 / 7f3a9c1"
                    value={ghRef}
                    onChange={(e) => setGhRef(e.target.value)}
                  />
                </div>
                <div>
                  <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                    指定子目录（留空扫描全库所有技能）
                  </label>
                  <GlassInput
                    placeholder="如：skills/pdf-processing"
                    value={ghSubdir}
                    onChange={(e) => setGhSubdir(e.target.value)}
                  />
                </div>
              </div>
              <div>
                <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                  私有仓库 GitHub Token（可选，AES-256-GCM 加密保存，绝不写入导出包）
                </label>
                <GlassInput
                  type="password"
                  placeholder="ghp_... 或 github_pat_..."
                  value={ghToken}
                  onChange={(e) => setGhToken(e.target.value)}
                />
              </div>
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5 pt-2 border-t border-white/[0.08]">
            <div>
              <label className="block text-xs text-theme mb-1.5">同名技能冲突处理策略</label>
              <GlassSelect
                value={conflictPolicy}
                onValueChange={setConflictPolicy}
                options={[
                  { value: "reject", label: "拒绝覆盖并提示冲突（安全默认）" },
                  { value: "overwrite", label: "覆盖更新现有同名技能并记录新版本" },
                ]}
              />
            </div>
            <div>
              <label className="block text-xs text-theme mb-1.5">对外发布与发现范围</label>
              <GlassSelect
                value={visibility}
                onValueChange={setVisibility}
                options={[
                  { value: "public", label: "公开（所有兼容客户端可发现与获取）" },
                  { value: "authorized", label: "仅授权客户端（需 skills:read API Token）" },
                  { value: "private", label: "私有（仅网关管理台内部保留）" },
                ]}
              />
            </div>
          </div>
        </div>
      </GlassModal>

      {/* 技能详情抽屉：2/3 屏幕宽幅展开 (66vw)，文件树与源码区自适应全高展示 */}
      <GlassDrawer
        isOpen={Boolean(activeSkill)}
        onClose={() => setActiveSkill(null)}
        size="xl"
        title={activeSkill ? `${activeSkill.skill_id} (v${activeSkill.version})` : "技能详情"}
        subtitle={activeSkill?.description}
        footer={
          activeSkill && (
            <div className="flex items-center justify-between w-full gap-2">
              <div className="flex items-center gap-2">
                <GlassSwitch
                  compact
                  checked={activeSkill.enabled}
                  onCheckedChange={async (checked) => {
                    const updated = await adminApi.updateSkillMeta(activeSkill.skill_id, {
                      enabled: checked,
                    })
                    setActiveSkill(updated)
                    load()
                  }}
                />
                <span className="text-xs text-[var(--text-tertiary)]">
                  {activeSkill.enabled ? "已启用分发" : "已停用"}
                </span>
              </div>
              <div className="flex items-center gap-2">
                <GlassButton
                  size="sm"
                  onClick={async () => {
                    const updated = await adminApi.revalidateSkill(activeSkill.skill_id)
                    setActiveSkill(updated)
                    setNotice("已完成重新校验与 Python 依赖复检")
                    load()
                  }}
                >
                  <RefreshCw className="w-3.5 h-3.5" /> 重新校验
                </GlassButton>
                <a href={adminApi.downloadSkillExportUrl(activeSkill.skill_id)}>
                  <GlassButton size="sm" variant="primary">
                    <Download className="w-3.5 h-3.5" /> 导出技能包 (.zip)
                  </GlassButton>
                </a>
              </div>
            </div>
          )
        }
      >
        {activeSkill && (
          <div className="space-y-4">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div className="flex items-center gap-1.5 flex-wrap">
                {(
                  [
                    { id: "files", label: `目录树与文件 (${activeSkill.file_count})` },
                    { id: "validation", label: "规范校验报告" },
                    { id: "deps", label: "Python 依赖分析" },
                    { id: "versions", label: "版本历史" },
                  ] as const
                ).map((tab) => (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => setDrawerTab(tab.id)}
                    className={`px-3 py-1.5 rounded-xl text-xs font-medium transition-colors ${
                      drawerTab === tab.id
                        ? "bg-theme-gradient text-white"
                        : "bg-white/[0.05] text-[var(--text-tertiary)] hover:text-white"
                    }`}
                  >
                    {tab.label}
                  </button>
                ))}
              </div>

              <div className="w-48">
                <GlassSelect
                  value={activeSkill.visibility}
                  onValueChange={async (v) => {
                    const updated = await adminApi.updateSkillMeta(activeSkill.skill_id, {
                      visibility: v,
                    })
                    setActiveSkill(updated)
                    setNotice(`发布范围已更新为 ${v}`)
                    load()
                  }}
                  options={[
                    { value: "public", label: "公开分发 (public)" },
                    { value: "authorized", label: "授权读取 (authorized)" },
                    { value: "private", label: "内部私有 (private)" },
                  ]}
                />
              </div>
            </div>

            {drawerTab === "files" && (
              <div className="grid grid-cols-1 lg:grid-cols-12 gap-4 items-start">
                <div className="lg:col-span-3 p-2.5 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-1 max-h-[calc(100dvh-252px)] min-h-[420px] overflow-y-auto">
                  {files
                    .filter((f) => !f.is_dir)
                    .map((f) => {
                      const isCode = f.path.endsWith(".py") || f.path.endsWith(".json") || f.path.endsWith(".sh")
                      return (
                        <button
                          key={f.path}
                          type="button"
                          onClick={() => handleSelectFile(f.path)}
                          title={f.path}
                          className={`w-full text-left px-2.5 py-2 rounded-lg text-xs font-mono flex items-center justify-between gap-2 transition-colors ${
                            selectedFilePath === f.path
                              ? "bg-[rgba(var(--theme-primary-rgb),0.2)] border border-[rgba(var(--theme-primary-rgb),0.36)] text-white"
                              : "border border-transparent text-[var(--text-tertiary)] hover:bg-white/[0.05] hover:text-white"
                          }`}
                        >
                          <span className="flex items-center gap-1.5 min-w-0">
                            {isCode ? (
                              <FileCode2 className="w-3.5 h-3.5 text-sky-300 shrink-0" />
                            ) : (
                              <FileText className="w-3.5 h-3.5 text-white/55 shrink-0" />
                            )}
                            <span className="break-all leading-snug">{f.path}</span>
                          </span>
                          <span className="text-[10px] text-[var(--text-muted)] shrink-0">
                            {formatFileSize(f.size_bytes)}
                          </span>
                        </button>
                      )
                    })}
                </div>
                <div className="lg:col-span-9 min-w-0 space-y-2.5">
                  <div className="flex items-center justify-between gap-2 px-1">
                    <span className="text-xs text-[var(--text-tertiary)]">
                      当前查看：<span className="font-mono text-white">{selectedFilePath}</span>
                    </span>
                    <div className="flex items-center gap-2">
                      {!editingFile ? (
                        <GlassButton
                          size="sm"
                          onClick={() => {
                            setDraftFileContent(selectedFileContent)
                            setEditingFile(true)
                          }}
                        >
                          <Edit className="w-3.5 h-3.5" /> 在线编辑文件
                        </GlassButton>
                      ) : (
                        <>
                          <GlassButton
                            size="sm"
                            variant="ghost"
                            disabled={savingFile}
                            onClick={() => {
                              setDraftFileContent(selectedFileContent)
                              setEditingFile(false)
                            }}
                          >
                            <X className="w-3.5 h-3.5" /> 取消编辑
                          </GlassButton>
                          <GlassButton
                            size="sm"
                            variant="primary"
                            disabled={savingFile}
                            onClick={handleSaveSkillFile}
                          >
                            <Save className="w-3.5 h-3.5" />
                            {savingFile ? "保存校验中..." : "保存并重新校验"}
                          </GlassButton>
                        </>
                      )}
                    </div>
                  </div>
                  {editingFile ? (
                    <GlassTextarea
                      mono={!selectedFilePath.toLowerCase().endsWith(".md")}
                      value={draftFileContent}
                      onChange={(e) => setDraftFileContent(e.target.value)}
                      className="min-h-[calc(100dvh-336px)]"
                    />
                  ) : (
                    <CodeViewer
                      code={selectedFileContent}
                      language={viewerLanguage}
                      filename={selectedFilePath}
                      maxHeight="calc(100dvh - 336px)"
                    />
                  )}
                </div>
              </div>
            )}

            {drawerTab === "validation" && (
              <CodeViewer
                code={JSON.stringify(activeSkill.validation_report, null, 2)}
                language="json"
                filename="validation_report.json"
                maxHeight="calc(100dvh - 292px)"
              />
            )}

            {drawerTab === "deps" && (
              <div className="space-y-3">
                <div className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] flex flex-wrap items-center justify-between gap-3 text-xs">
                  {!activeSkill.has_python_scripts ? (
                    <span className="text-[var(--text-tertiary)]">
                      该技能不包含 Python 3 脚本，无需创建虚拟环境或安装第三方依赖。
                    </span>
                  ) : activeSkill.deps_status === "installing" ||
                    installingId === activeSkill.skill_id ? (
                    <span className="inline-flex items-center gap-2 text-sky-300 font-medium">
                      <Loader2 className="w-4 h-4 animate-spin" />
                      后台正在执行 Python 依赖安装任务...
                    </span>
                  ) : needsDepsInstall(activeSkill) ? (
                    <>
                      <span className="text-amber-200">
                        检测到 {activeSkill.deps_report.missing_count} 项缺失依赖
                        {activeSkill.deps_report.conflict_count > 0
                          ? `、${activeSkill.deps_report.conflict_count} 项冲突约束`
                          : ""}
                        ，可触发可见后台安装任务。
                      </span>
                      <GlassButton
                        size="sm"
                        variant="primary"
                        onClick={() => handleInstallDeps(activeSkill)}
                      >
                        <DownloadCloud className="w-3.5 h-3.5" />
                        {activeSkill.deps_status === "failed" ? "重试安装缺失依赖" : "安装缺失依赖"}
                      </GlassButton>
                    </>
                  ) : (
                    <span className="inline-flex items-center gap-2 text-emerald-300 font-medium">
                      <CheckCircle2 className="w-4 h-4" />
                      所有 Python 3 依赖均已安装并校验就绪，无需重复执行准备依赖。
                    </span>
                  )}
                </div>

                <CodeViewer
                  code={JSON.stringify(activeSkill.deps_report, null, 2)}
                  language="json"
                  filename="python_dependency_report.json"
                  maxHeight="calc(100dvh - 356px)"
                />
              </div>
            )}

            {drawerTab === "versions" && (
              <div className="space-y-2.5">
                {versions.map((v) => (
                  <div
                    key={v.id}
                    className="p-3.5 rounded-xl bg-white/[0.03] border border-white/[0.08] flex items-center justify-between gap-3 text-xs"
                  >
                    <div>
                      <span className="font-mono text-white font-semibold">v{v.version}</span>
                      <span className="text-[var(--text-muted)] ml-2">{v.summary}</span>
                      <p className="text-[11px] font-mono text-[var(--text-muted)] mt-0.5">
                        SHA-256: {v.content_sha256.slice(0, 16)}...
                        {v.upstream_commit ? ` · Commit: ${v.upstream_commit.slice(0, 8)}` : ""}
                      </p>
                    </div>
                    <span className="text-[11px] font-mono text-[var(--text-muted)] shrink-0">
                      {v.created_at.slice(0, 19).replace("T", " ")}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </GlassDrawer>

      {/* GitHub 上游更新对比弹窗 */}
      <GlassModal
        isOpen={Boolean(diffPreview)}
        onClose={() => setDiffPreview(null)}
        title={`GitHub 上游变更对比 · ${diffPreview?.skill_id || ""}`}
        subtitle={
          diffPreview
            ? `本地 Commit: ${diffPreview.current_commit.slice(0, 8)} → 上游最新: ${diffPreview.upstream_commit.slice(0, 8)}`
            : ""
        }
        size="4xl"
        height="lg"
        footer={
          <div className="flex justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setDiffPreview(null)}>
              暂不更新
            </GlassButton>
            {diffPreview?.has_changes && (
              <GlassButton
                variant="primary"
                onClick={async () => {
                  if (!diffPreview) return
                  const task = await adminApi.applyGitHubUpdate(diffPreview.skill_id)
                  setDiffPreview(null)
                  setNotice(`已启动上游覆盖更新任务 (${task.id})`)
                  window.dispatchEvent(new CustomEvent("mcp-gateway:open-tasks"))
                }}
              >
                确认拉取并更新版本
              </GlassButton>
            )}
          </div>
        }
      >
        {diffPreview && (
          <div className="space-y-4 text-xs">
            {!diffPreview.has_changes ? (
              <div className="p-4 rounded-xl bg-emerald-500/15 border border-emerald-500/35 text-emerald-200">
                当前本地技能已与 GitHub 上游分支最新提交保持一致，无文件差异。
              </div>
            ) : (
              <>
                <div className="flex flex-wrap gap-3">
                  <span className="px-2.5 py-1 rounded-lg bg-emerald-500/15 text-emerald-300">
                    新增文件: {diffPreview.added_files.length}
                  </span>
                  <span className="px-2.5 py-1 rounded-lg bg-amber-500/15 text-amber-300">
                    修改文件: {diffPreview.modified_files.length}
                  </span>
                  <span className="px-2.5 py-1 rounded-lg bg-red-500/15 text-red-300">
                    移除文件: {diffPreview.removed_files.length}
                  </span>
                </div>
                <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
                  <div>
                    <p className="mb-1.5 text-[var(--text-tertiary)]">当前本地 SKILL.md</p>
                    <CodeViewer code={diffPreview.current_skill_md} language="text" maxHeight="320px" />
                  </div>
                  <div>
                    <p className="mb-1.5 text-emerald-300">上游最新 SKILL.md</p>
                    <CodeViewer code={diffPreview.upstream_skill_md} language="text" maxHeight="320px" />
                  </div>
                </div>
              </>
            )}
          </div>
        )}
      </GlassModal>

      {/* 删除技能确认（含专属虚拟环境一并清理选项，规划 §10.7） */}
      <GlassModal
        isOpen={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        title={`确认删除技能 · ${deleteTarget?.skill_id || ""}`}
        size="md"
        footer={
          <div className="flex justify-end gap-2.5">
            <GlassButton variant="ghost" onClick={() => setDeleteTarget(null)}>
              取消
            </GlassButton>
            <GlassButton
              variant="danger"
              onClick={async () => {
                if (!deleteTarget) return
                await adminApi.deleteSkill(deleteTarget.skill_id, deleteAlsoVenv)
                setNotice(`已删除技能 ${deleteTarget.skill_id}`)
                setDeleteTarget(null)
                load()
              }}
            >
              确认删除
            </GlassButton>
          </div>
        }
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--text-secondary)]">
            确定删除技能包「{deleteTarget?.skill_id}」吗？删除后外部客户端将无法继续获取该技能。
          </p>
          {deleteTarget?.has_python_scripts && (
            <GlassSwitch
              checked={deleteAlsoVenv}
              onCheckedChange={setDeleteAlsoVenv}
              label="同时清理该技能的专属独立虚拟环境（若存在）"
              description="释放磁盘空间，不影响网关共享基础环境与其他技能"
            />
          )}
        </div>
      </GlassModal>

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
