"use client"

import { useEffect, useState } from "react"
import {
  CodeViewer,
  GlassButton,
  GlassCard,
  GlassConfirmModal,
  GlassInput,
  GlassSelect,
  GlassSwitch,
  GlassTextarea,
  GlassToast,
} from "@/components/glass"
import {
  buildBackgroundImageCss,
  GRADIENT_SWATCHES_DARK,
  GRADIENT_SWATCHES_LIGHT,
  useTheme,
} from "@/contexts/theme-context"
import { Slider } from "@/components/ui/slider"
import { Button } from "@/components/ui/button"
import {
  adminApi,
  BackupPreviewReport,
  GatewaySettings,
  PythonRuntimeSettings,
  setSavedAdminToken,
} from "@/lib/api"
import {
  Shield,
  Terminal,
  Archive,
  Palette,
  Save,
  Check,
  Type,
  Layers,
  ChevronDown,
  RotateCcw,
  Sliders,
  Sparkles,
  Download,
  Upload,
  KeyRound,
  Eye,
  EyeOff,
  Loader2,
  AlertTriangle,
  Power,
} from "lucide-react"

const ALL_MCP_PROTOCOLS = [
  {
    version: "2026-07-28",
    title: "MCP 2026-07-28",
    desc: "Streamable HTTP 无状态发现 (server/discover) + 会话握手 + Skills 扩展",
  },
  {
    version: "2025-11-25",
    title: "MCP 2025-11-25",
    desc: "标准 initialize 会话握手 + MCP-Protocol-Version 头 + Extensions 扩展能力",
  },
  {
    version: "2025-06-18",
    title: "MCP 2025-06-18",
    desc: "标准 initialize 会话握手 + 结构化 title/_meta 元数据（无 JSON-RPC 批处理）",
  },
  {
    version: "2025-03-26",
    title: "MCP 2025-03-26",
    desc: "首版 Streamable HTTP Mcp-Session-Id 会话协议（支持 JSON-RPC 批处理数组）",
  },
  {
    version: "2024-11-05",
    title: "MCP 2024-11-05",
    desc: "早期主流标准：同时支持 Classic HTTP+SSE (/sse + /mcp/messages) 与 Streamable HTTP 握手",
  },
] as const

const DEFAULT_GW: GatewaySettings = {
  require_mcp_token: false,
  allow_http: true,
  allowed_origins: [],
  enabled_protocols: ALL_MCP_PROTOCOLS.map((p) => p.version),
  session_ttl_secs: 3600,
  default_backend_timeout_ms: 30000,
  global_rate_limit_rpm: 600,
  public_base_url: "http://127.0.0.1:8080",
  gateway_instructions: "",
  expose_skills_as_tools: true,
  auto_append_catalog_to_instructions: true,
}

const DEFAULT_PY: PythonRuntimeSettings = {
  python_bin: "python3",
  default_env_strategy: "shared",
  pypi_index_url: "",
  auto_install_on_import: false,
  script_timeout_sec: 60,
  max_output_bytes: 262144,
  allow_script_network: false,
}

export default function SettingsPage() {
  const {
    themeMode,
    activePreset,
    activePresetMeta,
    applyPreset,
    availablePresets,
    isCurrentThemeCustomized,
    isPresetCustomized,
    getPresetBackground,
    resetCurrentTheme,
    resetAllThemes,
    backgroundGradient,
    updateBackgroundGradient,
    themeColor,
    setThemeColor,
    availableColors,
    themeFont,
    setThemeFont,
    availableFonts,
    glassSettings,
    setGlassPreset,
    setGlassCustomValue,
    resetGlassToPreset,
  } = useTheme()

  const [activeTab, setActiveTab] = useState("gateway")
  const [glassAdvancedOpen, setGlassAdvancedOpen] = useState(false)
  const [resetAllConfirmOpen, setResetAllConfirmOpen] = useState(false)

  const [gw, setGw] = useState<GatewaySettings>(DEFAULT_GW)
  const [defaultInstructionsTpl, setDefaultInstructionsTpl] = useState("")
  const [effectiveInstructionsPreview, setEffectiveInstructionsPreview] = useState("")
  const [originsText, setOriginsText] = useState("")
  const [py, setPy] = useState<PythonRuntimeSettings>(DEFAULT_PY)
  const [dataDir, setDataDir] = useState("./data")
  const [isDefaultPassword, setIsDefaultPassword] = useState(false)
  const [currentPassword, setCurrentPassword] = useState("")
  const [newPassword, setNewPassword] = useState("")
  const [confirmPassword, setConfirmPassword] = useState("")
  const [showPasswords, setShowPasswords] = useState(false)
  const [savingPassword, setSavingPassword] = useState(false)
  const [saving, setSaving] = useState(false)
  const [restartConfirmOpen, setRestartConfirmOpen] = useState(false)
  const [restarting, setRestarting] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)

  // Backup & Restore state (Planning §8)
  const [exportMode, setExportMode] = useState("full")
  const [exporting, setExporting] = useState(false)
  const [restoreFile, setRestoreFile] = useState<File | null>(null)
  const [restorePreview, setRestorePreview] = useState<BackupPreviewReport | null>(null)
  const [overwriteConflicts, setOverwriteConflicts] = useState(false)
  const [restoring, setRestoring] = useState(false)

  const refreshInstructionsPreview = () => {
    adminApi
      .getInstructionsPreview()
      .then((p) => {
        setEffectiveInstructionsPreview(p.effective_instructions || "")
        if (p.default_template) setDefaultInstructionsTpl(p.default_template)
      })
      .catch(() => {})
  }

  useEffect(() => {
    if (typeof window !== "undefined") {
      const tab = new URLSearchParams(window.location.search).get("tab")
      if (tab && ["gateway", "prompts", "python", "backup", "appearance"].includes(tab)) {
        setActiveTab(tab)
      }
    }
    adminApi
      .getSettings()
      .then((res) => {
        setGw({
          ...DEFAULT_GW,
          ...res.gateway,
          expose_skills_as_tools: res.gateway.expose_skills_as_tools ?? true,
          auto_append_catalog_to_instructions:
            res.gateway.auto_append_catalog_to_instructions ?? true,
        })
        if (res.default_gateway_instructions) {
          setDefaultInstructionsTpl(res.default_gateway_instructions)
        }
        setOriginsText((res.gateway.allowed_origins || []).join(", "))
        setPy(res.python)
        setDataDir(res.data_dir)
        setIsDefaultPassword(Boolean(res.is_default_password))
      })
      .catch(() => {})
    refreshInstructionsPreview()
  }, [])

  const handleChangeAdminPassword = async () => {
    if (!currentPassword.trim()) {
      setNotice("请输入当前管理员密码")
      return
    }
    if (newPassword.trim().length < 6) {
      setNotice("密码修改失败：新管理员密码长度不能少于 6 位")
      return
    }
    if (newPassword.trim() !== confirmPassword.trim()) {
      setNotice("密码修改失败：两次输入的新密码不一致")
      return
    }
    setSavingPassword(true)
    try {
      const res = await adminApi.changeAdminPassword(currentPassword.trim(), newPassword.trim())
      if (res.session_token) {
        setSavedAdminToken(res.session_token)
      }
      setIsDefaultPassword(false)
      setCurrentPassword("")
      setNewPassword("")
      setConfirmPassword("")
      setNotice("管理员登录密码已更新，其他浏览器的旧登录会话已自动失效")
    } catch (e) {
      setNotice(`密码修改失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSavingPassword(false)
    }
  }

  const handleRestartServer = async () => {
    setRestartConfirmOpen(false)
    setRestarting(true)
    try {
      const res = await adminApi.restartServer()
      setNotice(res.message || "网关服务正在重启，预计 3~5 秒内恢复在线...")
      const deadline = Date.now() + 25000
      let backOnline = false
      await new Promise((r) => setTimeout(r, 1500))
      while (Date.now() < deadline) {
        try {
          await adminApi.getAuthStatus()
          backOnline = true
          break
        } catch {
          await new Promise((r) => setTimeout(r, 1200))
        }
      }
      if (backOnline) {
        setNotice("网关服务已重启并恢复在线")
      } else {
        setNotice("已发送重启指令，请稍后刷新页面确认服务状态")
      }
    } catch (e) {
      setNotice(`触发重启失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setRestarting(false)
    }
  }

  const handleSaveGateway = async () => {
    setSaving(true)
    try {
      const next: GatewaySettings = {
        ...gw,
        allowed_origins: originsText
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
      }
      const saved = await adminApi.saveGatewaySettings(next)
      setGw(saved)
      refreshInstructionsPreview()
      setNotice("MCP 网关策略与 AI 提示词设置已加密保存并即时生效")
    } catch (e) {
      setNotice(`保存失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSaving(false)
    }
  }

  const handleSavePython = async () => {
    setSaving(true)
    try {
      const saved = await adminApi.savePythonSettings(py)
      setPy(saved)
      setNotice("Python 3 运行环境策略已保存")
    } catch (e) {
      setNotice(`保存失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSaving(false)
    }
  }

  const handleExportBackup = async () => {
    setExporting(true)
    try {
      const { filename, blob } = await adminApi.exportBackupBlob({ mode: exportMode })
      const url = URL.createObjectURL(blob)
      const a = document.createElement("a")
      a.href = url
      a.download = filename
      a.click()
      URL.revokeObjectURL(url)
      setNotice(`已导出迁移备份包 ${filename}（不含明文密钥）`)
    } catch (e) {
      setNotice(`导出失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setExporting(false)
    }
  }

  const handleSelectRestoreFile = async (file: File | null) => {
    setRestoreFile(file)
    setRestorePreview(null)
    if (!file) return
    try {
      const preview = await adminApi.previewBackup(file)
      setRestorePreview(preview)
      setNotice("备份包 SHA-256 完整性校验通过，请查看恢复前预检清单")
    } catch (e) {
      setNotice(`备份包预检失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const handleExecuteRestore = async () => {
    if (!restoreFile) return
    setRestoring(true)
    try {
      const res = await adminApi.restoreBackup(restoreFile, overwriteConflicts)
      setNotice(
        `恢复完成：已导入 ${res.restored_backends} 个后端与 ${res.restored_skills} 个技能`
      )
    } catch (e) {
      setNotice(`恢复失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setRestoring(false)
    }
  }

  const tabs = [
    { id: "gateway", name: "HTTP / 协议与安全", icon: Shield },
    { id: "prompts", name: "AI 提示词与技能暴露", icon: Sparkles },
    { id: "python", name: "Python 3 运行策略", icon: Terminal },
    { id: "backup", name: "备份恢复与跨环境迁移", icon: Archive },
    { id: "appearance", name: "外观与毛玻璃", icon: Palette },
  ]

  return (
    <div className="pb-8">
      <div className="px-4 sm:px-6 space-y-4 sm:space-y-6 mt-6">
        <div className="flex flex-col lg:flex-row gap-4 sm:gap-6">
          <div className="lg:w-64">
            <GlassCard className="p-3">
              <nav className="space-y-1">
                {tabs.map((tab) => {
                  const Icon = tab.icon
                  return (
                    <Button
                      key={tab.id}
                      variant="ghost"
                      onClick={() => setActiveTab(tab.id)}
                      className={`w-full justify-start gap-2.5 h-10 px-3 text-sm rounded-xl transition-colors ${
                        activeTab === tab.id
                          ? "bg-[rgba(var(--theme-primary-rgb),0.14)] ring-1 ring-[rgba(var(--theme-primary-rgb),0.45)] text-theme font-medium"
                          : "font-normal text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-hover)]"
                      }`}
                    >
                      <Icon className="w-4 h-4" />
                      {tab.name}
                    </Button>
                  )
                })}
              </nav>
            </GlassCard>
          </div>

          <div className="flex-1 space-y-6">
            {activeTab === "gateway" && (
              <>
              <GlassCard className="p-6 space-y-5">
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                  <div>
                    <div className="flex items-center gap-2">
                      <KeyRound className="w-4 h-4 text-theme" />
                      <h3 className="text-lg font-medium text-white">管理后台管理员密码</h3>
                    </div>
                    <p className="text-xs text-[var(--text-muted)] mt-0.5">
                      登录管理控制台所使用的管理员密码（加盐 SHA-256 加密存储，修改后其他设备旧会话立即失效）
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => setShowPasswords((v) => !v)}
                    className="inline-flex items-center gap-1.5 text-xs text-[var(--text-tertiary)] hover:text-white self-start sm:self-auto"
                  >
                    {showPasswords ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                    {showPasswords ? "隐藏明文" : "显示输入"}
                  </button>
                </div>

                {isDefaultPassword && (
                  <div className="flex items-start gap-2.5 rounded-xl border border-amber-500/35 bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200">
                    <AlertTriangle className="w-4 h-4 shrink-0 text-amber-400 mt-0.5" />
                    <span>当前仍在使用系统初始默认密码，为保障网关安全，请立即修改为自定义强密码。</span>
                  </div>
                )}

                <div className="space-y-4 max-w-xl">
                  <div>
                    <label className="block text-xs text-theme mb-1.5">当前管理员密码</label>
                    <GlassInput
                      type={showPasswords ? "text" : "password"}
                      placeholder="输入当前密码"
                      value={currentPassword}
                      onChange={(e) => setCurrentPassword(e.target.value)}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-theme mb-1.5">新管理员密码（至少 6 位）</label>
                    <GlassInput
                      type={showPasswords ? "text" : "password"}
                      placeholder="输入新密码"
                      value={newPassword}
                      onChange={(e) => setNewPassword(e.target.value)}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-theme mb-1.5">确认新管理员密码</label>
                    <GlassInput
                      type={showPasswords ? "text" : "password"}
                      placeholder="再次输入新密码"
                      value={confirmPassword}
                      onChange={(e) => setConfirmPassword(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") handleChangeAdminPassword()
                      }}
                    />
                  </div>
                </div>

                <GlassButton
                  variant="primary"
                  onClick={handleChangeAdminPassword}
                  disabled={savingPassword || !currentPassword.trim() || !newPassword.trim()}
                >
                  {savingPassword ? (
                    <>
                      <Loader2 className="w-4 h-4 animate-spin" /> 更新中...
                    </>
                  ) : (
                    <>
                      <KeyRound className="w-4 h-4" /> 更新管理员密码
                    </>
                  )}
                </GlassButton>
              </GlassCard>

              <GlassCard className="p-6 space-y-5">
                <div>
                  <h3 className="text-lg font-medium text-white">MCP 网关协议、HTTP 部署与 Origin 防护</h3>
                  <p className="text-xs text-[var(--text-muted)] mt-0.5">
                    当前持久化数据目录：<code className="text-sky-300">{dataDir}</code>（相对路径设计，可整目录搬迁或挂载 Docker Volume）
                  </p>
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <div>
                    <label className="block text-xs text-theme mb-1.5">对外公开基础 URL</label>
                    <GlassInput
                      placeholder="http://127.0.0.1:8080 或 https://mcp.example.com"
                      value={gw.public_base_url}
                      onChange={(e) => setGw({ ...gw, public_base_url: e.target.value })}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-theme mb-1.5">
                      MCP 握手会话空闲超时 (秒)
                    </label>
                    <GlassInput
                      type="number"
                      value={gw.session_ttl_secs}
                      onChange={(e) =>
                        setGw({ ...gw, session_ttl_secs: Number(e.target.value) || 3600 })
                      }
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                      Allowed Origins 白名单（逗号分隔，留空允许无 Origin CLI 客户端）
                    </label>
                    <GlassInput
                      placeholder="https://mcp.example.com, http://localhost:3000"
                      value={originsText}
                      onChange={(e) => setOriginsText(e.target.value)}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                      单客户端全局限流阈值 (RPM)
                    </label>
                    <GlassInput
                      type="number"
                      value={gw.global_rate_limit_rpm}
                      onChange={(e) =>
                        setGw({ ...gw, global_rate_limit_rpm: Number(e.target.value) || 600 })
                      }
                    />
                  </div>
                </div>

                <div className="space-y-2.5">
                  <div className="flex items-center justify-between">
                    <p className="text-xs font-medium text-theme">
                      允许客户端握手协商的 MCP 协议集（网关按每个客户端 initialize 请求版本一对一独立协商并锁定返回格式）
                    </p>
                  </div>
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                    {ALL_MCP_PROTOCOLS.map((proto) => {
                      const enabledList = gw.enabled_protocols || []
                      const isChecked = enabledList.includes(proto.version)
                      return (
                        <GlassSwitch
                          key={proto.version}
                          checked={isChecked}
                          onCheckedChange={(checked) => {
                            const next = checked
                              ? Array.from(new Set([...enabledList, proto.version]))
                              : enabledList.filter((v) => v !== proto.version)
                            if (next.length === 0) {
                              setNotice("请至少保留启用一套 MCP 协议版本")
                              return
                            }
                            setGw({ ...gw, enabled_protocols: next })
                          }}
                          label={proto.title}
                          description={proto.desc}
                        />
                      )
                    })}
                  </div>
                </div>

                <div className="space-y-2.5">
                  <GlassSwitch
                    checked={gw.require_mcp_token}
                    onCheckedChange={(v) => setGw({ ...gw, require_mcp_token: v })}
                    label="强制 `/mcp` 与 `/sse` 客户端提供 Bearer API Token 认证"
                    description="认证与传输加密独立配置：即使在内网纯 HTTP 部署下也可开启认证"
                  />
                </div>

                <div className="p-4 rounded-xl bg-white/[0.03] border border-white/[0.08] space-y-2">
                  <p className="text-xs font-medium text-white">公网 HTTPS 反向代理建议配置 (Nginx)</p>
                  <CodeViewer
                    language="text"
                    filename="nginx-mcp-gateway.conf"
                    maxHeight="280px"
                    defaultWrap={false}
                    code={`location ^~ /mcp {\n    proxy_pass http://127.0.0.1:8080;\n    proxy_http_version 1.1;\n    proxy_buffering off;\n    proxy_set_header Host $host;\n    proxy_set_header X-Forwarded-Proto $scheme;\n}\nlocation = /sse {\n    proxy_pass http://127.0.0.1:8080/sse;\n    proxy_http_version 1.1;\n    proxy_buffering off;\n    proxy_set_header Host $host;\n    proxy_set_header X-Forwarded-Proto $scheme;\n}`}
                  />
                </div>

                <GlassButton variant="primary" onClick={handleSaveGateway} disabled={saving}>
                  <Save className="w-4 h-4" /> {saving ? "保存中..." : "保存网关策略"}
                </GlassButton>
              </GlassCard>

              <GlassCard className="p-6 space-y-4">
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
                  <div className="space-y-1">
                    <div className="flex items-center gap-2">
                      <Power className="w-4 h-4 text-amber-400" />
                      <h3 className="text-lg font-medium text-white">服务运维与安全重启</h3>
                    </div>
                    <p className="text-xs text-[var(--text-muted)] leading-relaxed">
                      当后台任务卡滞、下游连接池需要重置或排查异常状态时，可手动触发网关后端服务安全重启。重启前会自动执行 SQLite WAL 刷盘并安全关闭连接池，由 systemd / 容器自动拉起（约 3~5 秒恢复）。
                    </p>
                  </div>
                  <GlassButton
                    variant="danger"
                    onClick={() => setRestartConfirmOpen(true)}
                    disabled={restarting}
                    className="shrink-0"
                  >
                    {restarting ? (
                      <>
                        <Loader2 className="w-4 h-4 animate-spin" /> 正在重启并等待恢复...
                      </>
                    ) : (
                      <>
                        <Power className="w-4 h-4" /> 重启网关服务
                      </>
                    )}
                  </GlassButton>
                </div>
              </GlassCard>
              </>
            )}

            {activeTab === "prompts" && (
              <div className="space-y-6">
                <GlassCard className="p-6 space-y-5">
                  <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                    <div>
                      <h3 className="text-lg font-medium text-white">
                        AI 客户端握手提示词与技能工具桥接
                      </h3>
                      <p className="text-xs text-[var(--text-muted)] mt-0.5 leading-relaxed">
                        任何连接本网关的 AI 客户端（包括 Cloudflare MCP Portal、Claude、Gemini、Cursor、Codex）在握手时都会收到{" "}
                        <span className="font-mono text-sky-300">initialize.result.instructions</span>{" "}
                        全局提示词。开启技能工具暴露后，仅支持{" "}
                        <span className="font-mono text-sky-300">tools/list</span>{" "}
                        的聚合平台也能直接读取后台维护的{" "}
                        <span className="font-mono text-emerald-300">SKILL.md</span> 规范。
                      </p>
                    </div>
                    <GlassButton
                      size="sm"
                      onClick={() => {
                        if (defaultInstructionsTpl) {
                          setGw({ ...gw, gateway_instructions: defaultInstructionsTpl })
                          setNotice("已填入推荐默认提示词模板，点击下方「保存 AI 提示词策略」即可生效")
                        }
                      }}
                    >
                      <RotateCcw className="w-3.5 h-3.5" /> 填充推荐规范模板
                    </GlassButton>
                  </div>

                  <div className="space-y-2.5">
                    <GlassSwitch
                      checked={gw.expose_skills_as_tools ?? true}
                      onCheckedChange={(v) => setGw({ ...gw, expose_skills_as_tools: v })}
                      label="将后台 Agent Skills 作为标准 MCP 工具暴露 (skills_list / skills_read)"
                      description="兼容 Cloudflare MCP Portal 等不转发 MCP Resources/Prompts 的客户端，使 AI 可随时读取 ssh-skill、har-analysis 等完整技能文档"
                    />
                    <GlassSwitch
                      checked={gw.auto_append_catalog_to_instructions ?? true}
                      onCheckedChange={(v) =>
                        setGw({ ...gw, auto_append_catalog_to_instructions: v })
                      }
                      label="自动在握手提示词末尾附加已启用后端调用提示与技能目录摘要"
                      description="开启后，修改后端「AI 路由调用提示」或新增/更新技能时无需手动改写全局提示词，AI 握手时自动获取最新清单"
                    />
                  </div>

                  <div className="space-y-2">
                    <label className="block text-xs text-theme">
                      全局核心调用规范提示词（留空则自动使用内置默认规范模板；请勿包含自定义{" "}
                      <span className="font-mono">skill://</span> 链接以免被第三方 Portal 过滤）
                    </label>
                    <GlassTextarea
                      rows={12}
                      value={gw.gateway_instructions ?? ""}
                      onChange={(e) => setGw({ ...gw, gateway_instructions: e.target.value })}
                      placeholder="在此编写下发给 AI 的工具选择与技能使用强制规范（如 HAR 分析必须走 har_* 工具、连接远程服务器必须走 ssh-skill 并首次连接命名保存别名）..."
                    />
                  </div>

                  <GlassButton variant="primary" onClick={handleSaveGateway} disabled={saving}>
                    <Save className="w-4 h-4" /> {saving ? "保存中..." : "保存 AI 提示词策略"}
                  </GlassButton>
                </GlassCard>

                <GlassCard className="p-6 space-y-3">
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <h4 className="text-sm font-medium text-white">
                        实际下发给 AI 客户端的完整提示词实时预览
                      </h4>
                      <p className="text-xs text-[var(--text-muted)] mt-0.5">
                        以下为保存后客户端在 <span className="font-mono">initialize</span> /{" "}
                        <span className="font-mono">server/discover</span> 中实际收到的最终合并内容
                      </p>
                    </div>
                    <GlassButton size="sm" onClick={refreshInstructionsPreview}>
                      <RotateCcw className="w-3.5 h-3.5" /> 刷新预览
                    </GlassButton>
                  </div>
                  <div className="rounded-xl bg-black/35 border border-white/[0.08] p-4 text-xs text-[var(--text-secondary)] whitespace-pre-wrap leading-relaxed max-h-[380px] overflow-y-auto">
                    {effectiveInstructionsPreview || "正在加载提示词预览..."}
                  </div>
                </GlassCard>
              </div>
            )}

            {activeTab === "python" && (
              <GlassCard className="p-6 space-y-5">
                <div>
                  <h3 className="text-lg font-medium text-white">Python 3 技能运行环境与资源边界</h3>
                  <p className="text-xs text-[var(--text-muted)]">
                    本期仅开放 Python 3 运行时；无脚本技能不会创建虚拟环境，导入时绝不自动运行技能脚本
                  </p>
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <div>
                    <label className="block text-xs text-theme mb-1.5">全局默认虚拟环境策略</label>
                    <GlassSelect
                      value={py.default_env_strategy}
                      onValueChange={(v) => setPy({ ...py, default_env_strategy: v })}
                      options={[
                        {
                          value: "shared",
                          label: "默认共享基础环境 (shared) + 冲突按需隔离",
                        },
                        {
                          value: "isolated",
                          label: "默认每技能独立虚拟环境 (isolated)",
                        },
                      ]}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-theme mb-1.5">Python 3 解释器命令</label>
                    <GlassInput
                      value={py.python_bin}
                      onChange={(e) => setPy({ ...py, python_bin: e.target.value })}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                      PyPI 镜像索引地址（留空使用官方 PyPI，可填企业内网镜像）
                    </label>
                    <GlassInput
                      placeholder="例如：https://pypi.tuna.tsinghua.edu.cn/simple"
                      value={py.pypi_index_url}
                      onChange={(e) => setPy({ ...py, pypi_index_url: e.target.value })}
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-[var(--text-tertiary)] mb-1.5">
                      单次脚本执行超时上限 (秒)
                    </label>
                    <GlassInput
                      type="number"
                      value={py.script_timeout_sec}
                      onChange={(e) =>
                        setPy({ ...py, script_timeout_sec: Number(e.target.value) || 60 })
                      }
                    />
                  </div>
                </div>

                <div className="space-y-2.5">
                  <GlassSwitch
                    checked={py.auto_install_on_import}
                    onCheckedChange={(v) => setPy({ ...py, auto_install_on_import: v })}
                    label="技能导入后无冲突时自动创建依赖安装后台任务"
                    description="即使开启也仅执行 pip 依赖准备（任务中心全程可见），绝不自动执行技能脚本本身"
                  />
                  <GlassSwitch
                    checked={py.allow_script_network}
                    onCheckedChange={(v) => setPy({ ...py, allow_script_network: v })}
                    label="允许技能 Python 脚本发起外部网络请求"
                    description="默认关闭以降低不可信第三方技能外传数据风险"
                  />
                </div>

                <GlassButton variant="primary" onClick={handleSavePython} disabled={saving}>
                  <Save className="w-4 h-4" /> {saving ? "保存中..." : "保存 Python 策略"}
                </GlassButton>
              </GlassCard>
            )}

            {activeTab === "backup" && (
              <div className="space-y-5">
                <GlassCard className="p-6 space-y-4">
                  <div>
                    <h3 className="text-lg font-medium text-white">导出统一迁移备份包 (.zip)</h3>
                    <p className="text-xs text-[var(--text-muted)]">
                      包含 `manifest.json`、SHA-256 文件校验摘要、原始技能目录与 Python 依赖锁定清单；默认剔除明文密钥与不可跨架构的虚拟环境二进制目录
                    </p>
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 items-end">
                    <div>
                      <label className="block text-xs text-theme mb-1.5">导出范围</label>
                      <GlassSelect
                        value={exportMode}
                        onValueChange={setExportMode}
                        options={[
                          { value: "full", label: "全量导出（网关配置 + 后端定义 + 完整技能库）" },
                          { value: "config_only", label: "仅导出核心配置与 MCP 后端定义" },
                          { value: "skills_only", label: "仅导出 Agent Skills 技能库与依赖清单" },
                        ]}
                      />
                    </div>
                    <div>
                      <GlassButton
                        variant="primary"
                        onClick={handleExportBackup}
                        disabled={exporting}
                      >
                        <Download className="w-4 h-4" />
                        {exporting ? "正在打包校验..." : "生成并下载迁移包"}
                      </GlassButton>
                    </div>
                  </div>
                </GlassCard>

                <GlassCard className="p-6 space-y-4">
                  <div>
                    <h3 className="text-lg font-medium text-white">从备份包预检与恢复</h3>
                    <p className="text-xs text-[var(--text-muted)]">
                      选择备份包后先自动验证 `manifest.json` 与 SHA-256 完整性，并展示同名冲突与需重新绑定的密钥提示
                    </p>
                  </div>

                  <div className="grid grid-cols-1 lg:grid-cols-2 gap-5">
                    <div className="space-y-4">
                      <div className="p-5 rounded-2xl border border-dashed border-white/20 bg-white/[0.02] space-y-2">
                        <label className="block text-xs text-white font-medium">
                          上传 `mcp_gateway_backup_*.zip`
                        </label>
                        <input
                          type="file"
                          accept=".zip"
                          onChange={(e) => handleSelectRestoreFile(e.target.files?.[0] || null)}
                          className="block text-xs text-[var(--text-secondary)]"
                        />
                      </div>

                      <GlassSwitch
                        checked={overwriteConflicts}
                        onCheckedChange={setOverwriteConflicts}
                        label="允许覆盖当前环境中的同名后端与同名技能"
                        description="关闭时将自动跳过已存在的同名项，仅恢复缺失项"
                      />

                      <GlassButton
                        variant="primary"
                        disabled={!restorePreview || restoring}
                        onClick={handleExecuteRestore}
                      >
                        <Upload className="w-4 h-4" />
                        {restoring ? "正在恢复并复检依赖..." : "确认执行迁移恢复"}
                      </GlassButton>
                    </div>

                    <div>
                      <p className="text-xs text-[var(--text-tertiary)] mb-1.5">
                        备份包预检与冲突预览清单
                      </p>
                      <CodeViewer
                        language="json"
                        filename="restore_preflight.json"
                        maxHeight="460px"
                        defaultWrap={false}
                        className="min-h-[280px]"
                        code={
                          restorePreview
                            ? JSON.stringify(restorePreview, null, 2)
                            : "// 上传备份 ZIP 包后在此显示格式版本、SHA-256 校验结果、冲突项与缺失密钥提示"
                        }
                      />
                    </div>
                  </div>
                </GlassCard>
              </div>
            )}

            {activeTab === "appearance" && (
              <div className="space-y-6">
                <GlassCard className="p-6">
                  <div className="flex flex-wrap items-center justify-between gap-3 mb-5">
                    <div className="flex items-center gap-3">
                      <div className="w-10 h-10 rounded-lg bg-[rgba(255,255,255,var(--ui-opacity-10))] flex items-center justify-center shrink-0">
                        <Sparkles className="w-5 h-5 text-theme" />
                      </div>
                      <div>
                        <h3 className="text-lg font-medium text-white">一键主题预设</h3>
                        <p className="text-[var(--text-muted)] text-sm">
                          内置 6 套暗色 / 明亮风格，每套主题支持独立微调并单独记忆
                        </p>
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      <GlassButton
                        size="sm"
                        onClick={() => {
                          resetCurrentTheme()
                          setNotice(`已将「${activePresetMeta.name}」恢复为默认配色与渐变`)
                        }}
                        disabled={!isCurrentThemeCustomized}
                      >
                        <RotateCcw className="w-3.5 h-3.5" />
                        重置当前主题
                      </GlassButton>
                      <GlassButton
                        size="sm"
                        variant="ghost"
                        onClick={() => setResetAllConfirmOpen(true)}
                      >
                        恢复全部默认
                      </GlassButton>
                    </div>
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-3 gap-3.5">
                    {availablePresets.map((preset) => {
                      const selected = activePreset === preset.id
                      const customized = isPresetCustomized(preset.id)
                      const bgCfg = getPresetBackground(preset.id)
                      return (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => applyPreset(preset.id)}
                          className={`text-left p-3.5 rounded-2xl border transition-all duration-200 ${
                            selected
                              ? "border-[rgba(var(--theme-primary-rgb),0.7)] ring-1 ring-[rgba(var(--theme-primary-rgb),0.45)] bg-[rgba(var(--theme-primary-rgb),0.1)]"
                              : "border-[rgba(255,255,255,var(--glass-border-opacity))] bg-white/[0.03] hover:bg-white/[0.06]"
                          }`}
                        >
                          <div
                            className="h-16 rounded-xl mb-3 p-2.5 flex items-end justify-between border border-white/15 relative overflow-hidden"
                            style={{
                              backgroundColor: bgCfg.baseFrom,
                              backgroundImage: buildBackgroundImageCss(bgCfg),
                            }}
                          >
                            <div className="flex items-center gap-1.5">
                              <span
                                className="w-6 h-2.5 rounded-full"
                                style={{ backgroundColor: preset.previewAccent }}
                              />
                              <span
                                className="w-10 h-2.5 rounded-full"
                                style={{
                                  backgroundColor:
                                    preset.mode === "light"
                                      ? "rgba(30,41,59,0.18)"
                                      : "rgba(255,255,255,0.22)",
                                }}
                              />
                            </div>
                            <span
                              className="text-[10px] font-medium px-2 py-0.5 rounded-full"
                              style={{
                                backgroundColor:
                                  preset.mode === "light"
                                    ? "rgba(255,255,255,0.88)"
                                    : "rgba(0,0,0,0.48)",
                                color: preset.mode === "light" ? "#1e293b" : "#f8fafc",
                              }}
                            >
                              {customized ? "已微调" : preset.tag}
                            </span>
                          </div>
                          <div className="flex items-center justify-between gap-2">
                            <p className="text-sm font-semibold text-white">{preset.name}</p>
                            {selected && <Check className="w-4 h-4 text-theme shrink-0" />}
                          </div>
                          <p className="text-xs text-[var(--text-muted)] mt-1 leading-relaxed">
                            {preset.description}
                          </p>
                        </button>
                      )
                    })}
                  </div>
                </GlassCard>

                <GlassCard className="p-6 space-y-5">
                  <div className="flex items-center gap-3">
                    <div className="w-10 h-10 rounded-lg bg-[rgba(255,255,255,var(--ui-opacity-10))] flex items-center justify-center shrink-0">
                      <Sliders className="w-5 h-5 text-theme" />
                    </div>
                    <div>
                      <h3 className="text-lg font-medium text-white">
                        背景渐变微调 · {activePresetMeta.name}
                      </h3>
                      <p className="text-[var(--text-muted)] text-sm">
                        针对当前主题单独微调底色线性渐变、角度与双色氛围光晕
                      </p>
                    </div>
                  </div>

                  <GlassSwitch
                    checked={backgroundGradient.enabled}
                    onCheckedChange={(v) => updateBackgroundGradient({ enabled: v })}
                    label="启用背景线性渐变与双氛围光晕"
                  />

                  <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-2">
                    {(themeMode === "light" ? GRADIENT_SWATCHES_LIGHT : GRADIENT_SWATCHES_DARK).map(
                      (sw) => (
                        <button
                          key={sw.name}
                          type="button"
                          onClick={() =>
                            updateBackgroundGradient({
                              enabled: true,
                              baseFrom: sw.baseFrom,
                              baseTo: sw.baseTo,
                              glow1Color: sw.glow1Color,
                              glow2Color: sw.glow2Color,
                            })
                          }
                          className="p-2 rounded-xl border border-white/10 hover:border-[rgba(var(--theme-primary-rgb),0.45)] text-left"
                        >
                          <div
                            className="h-8 rounded-lg mb-1.5 border border-white/15"
                            style={{
                              backgroundColor: sw.baseFrom,
                              backgroundImage: buildBackgroundImageCss({
                                ...backgroundGradient,
                                enabled: true,
                                baseFrom: sw.baseFrom,
                                baseTo: sw.baseTo,
                                glow1Color: sw.glow1Color,
                                glow2Color: sw.glow2Color,
                              }),
                            }}
                          />
                          <span className="text-[11px] font-medium text-white block truncate">
                            {sw.name}
                          </span>
                        </button>
                      )
                    )}
                  </div>

                  <Slider
                    label="线性渐变角度"
                    value={backgroundGradient.angle}
                    onChange={(v) => updateBackgroundGradient({ angle: v })}
                    min={0}
                    max={360}
                    step={5}
                    valueLabel={`${backgroundGradient.angle}°`}
                  />
                </GlassCard>

                <GlassCard className="p-6">
                  <div className="flex flex-wrap items-center justify-between gap-4">
                    <div className="flex items-center gap-3">
                      <div className="w-10 h-10 rounded-lg bg-[rgba(255,255,255,var(--ui-opacity-10))] flex items-center justify-center shrink-0">
                        <Palette className="w-5 h-5 text-theme" />
                      </div>
                      <div>
                        <h3 className="text-lg font-medium text-white">主题强调色</h3>
                        <p className="text-[var(--text-muted)] text-sm">
                          自动适配当前明暗模式的按钮与文字对比度
                        </p>
                      </div>
                    </div>
                    <div className="flex items-center gap-2.5">
                      {availableColors.map(({ key, colors }) => (
                        <button
                          key={key}
                          type="button"
                          onClick={() => setThemeColor(key)}
                          className={`w-6 h-6 rounded-full transition-all ${
                            themeColor === key
                              ? "ring-2 ring-white ring-offset-2 ring-offset-transparent scale-110"
                              : "hover:scale-110"
                          }`}
                          style={{ background: colors.gradientFrom }}
                          title={colors.name}
                        />
                      ))}
                    </div>
                  </div>
                </GlassCard>

                <GlassCard className="p-6">
                  <div className="flex items-center gap-3 mb-6">
                    <div className="w-10 h-10 rounded-lg bg-[rgba(255,255,255,var(--ui-opacity-10))] flex items-center justify-center shrink-0">
                      <Layers className="w-5 h-5 text-theme" />
                    </div>
                    <div>
                      <h3 className="text-lg font-medium text-white">毛玻璃质感强度</h3>
                      <p className="text-[var(--text-muted)] text-sm">实时调整面板透明度与模糊度</p>
                    </div>
                  </div>
                  <div className="grid grid-cols-3 sm:grid-cols-5 gap-2 mb-4">
                    {(["off", "subtle", "normal", "strong", "custom"] as const).map((preset) => (
                      <button
                        key={preset}
                        type="button"
                        onClick={() => preset !== "custom" && setGlassPreset(preset)}
                        disabled={preset === "custom"}
                        className={`px-3 py-2 rounded-lg text-sm font-medium transition-all glass ${
                          glassSettings.preset === preset
                            ? "ring-1 ring-[rgba(var(--theme-primary-rgb),0.55)] text-theme"
                            : preset === "custom"
                              ? "text-[var(--text-muted)] opacity-50 cursor-not-allowed"
                              : "text-[var(--text-tertiary)] hover:text-white"
                        }`}
                      >
                        {preset}
                      </button>
                    ))}
                  </div>
                  <button
                    type="button"
                    onClick={() => setGlassAdvancedOpen(!glassAdvancedOpen)}
                    className="flex items-center justify-between w-full text-[var(--text-tertiary)] hover:text-white"
                  >
                    <span className="text-sm font-medium">高级微调</span>
                    <ChevronDown
                      className={`w-4 h-4 transition-transform ${glassAdvancedOpen ? "rotate-180" : ""}`}
                    />
                  </button>
                  {glassAdvancedOpen && (
                    <div className="mt-4 space-y-4 pt-4 border-t border-[rgba(255,255,255,var(--glass-border-opacity))]">
                      <Slider
                        label="背景透明度"
                        value={Math.round(glassSettings.opacity * 100)}
                        onChange={(v) => setGlassCustomValue("opacity", v / 100)}
                        min={0}
                        max={20}
                        step={1}
                        valueLabel={`${Math.round(glassSettings.opacity * 100)}%`}
                      />
                      <Slider
                        label="模糊半径"
                        value={glassSettings.blur}
                        onChange={(v) => setGlassCustomValue("blur", v)}
                        min={0}
                        max={40}
                        step={2}
                        valueLabel={`${glassSettings.blur}px`}
                      />
                      {glassSettings.preset === "custom" && (
                        <GlassButton
                          variant="ghost"
                          size="sm"
                          onClick={() => resetGlassToPreset(activePresetMeta.glassPreset)}
                        >
                          重置毛玻璃为当前主题默认
                        </GlassButton>
                      )}
                    </div>
                  )}
                </GlassCard>

                <GlassCard className="p-6">
                  <div className="flex items-center gap-3 mb-4">
                    <div className="w-10 h-10 rounded-lg bg-[rgba(255,255,255,var(--ui-opacity-10))] flex items-center justify-center shrink-0">
                      <Type className="w-5 h-5 text-theme" />
                    </div>
                    <div>
                      <h3 className="text-lg font-medium text-white">界面字体</h3>
                      <p className="text-[var(--text-muted)] text-sm">切换管理台英数与界面排版字体</p>
                    </div>
                  </div>
                  <div className="grid grid-cols-2 sm:grid-cols-5 gap-2">
                    {availableFonts.map(({ key, config }) => (
                      <button
                        key={key}
                        type="button"
                        onClick={() => setThemeFont(key)}
                        className={`p-2.5 rounded-xl glass text-xs flex items-center justify-between transition-colors ${
                          themeFont === key
                            ? "ring-1 ring-[rgba(var(--theme-primary-rgb),0.55)] text-theme font-medium"
                            : "text-[var(--text-secondary)] hover:text-white"
                        }`}
                      >
                        <span style={{ fontFamily: config.fontFamily }}>{config.name}</span>
                        {themeFont === key && <Check className="w-3.5 h-3.5" />}
                      </button>
                    ))}
                  </div>
                </GlassCard>
              </div>
            )}
          </div>
        </div>
      </div>

      <GlassConfirmModal
        isOpen={resetAllConfirmOpen}
        onClose={() => setResetAllConfirmOpen(false)}
        onConfirm={() => {
          resetAllThemes()
          setResetAllConfirmOpen(false)
          setNotice("已恢复全部默认外观主题设置")
        }}
        title="确认恢复全部外观默认"
        description="确定清空所有主题预设的自定义微调并恢复默认吗？"
        confirmLabel="确认恢复"
      />

      <GlassConfirmModal
        isOpen={restartConfirmOpen}
        onClose={() => setRestartConfirmOpen(false)}
        onConfirm={handleRestartServer}
        title="确认重启网关服务"
        description="重启过程约 3~5 秒，期间进行中的 MCP 工具调用与后台任务会中断。确认立即安全重启吗？"
        confirmLabel="确认重启"
      />

      <GlassToast message={notice} onClose={() => setNotice(null)} />
    </div>
  )
}
