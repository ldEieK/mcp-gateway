"use client"

import { useEffect, useState } from "react"
import Link from "next/link"
import { usePathname, useRouter } from "next/navigation"
import { cn } from "@/lib/utils"
import { Button } from "@/components/ui/button"
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { CodeViewer, GlassButton, GlassDrawer } from "@/components/glass"
import { getPageTitleByPath, navigationTabs } from "@/lib/navigation"
import {
  adminApi,
  BackgroundTask,
  getSavedAdminToken,
  setSavedAdminToken,
} from "@/lib/api"
import { buildBackgroundImageCss, useTheme } from "@/contexts/theme-context"
import {
  Menu,
  Settings,
  LayoutDashboard,
  Home,
  Server,
  Wrench,
  Package,
  Terminal,
  Activity,
  ShieldCheck,
  Palette,
  Check,
  X,
  User,
  LogOut,
  RotateCcw,
  Network,
  Loader2,
  type LucideIcon,
} from "lucide-react"

interface DrawerNavGroup {
  label: string
  items: {
    name: string
    href: string
    icon: LucideIcon
  }[]
}

const drawerNavGroups: DrawerNavGroup[] = [
  {
    label: "核心看板",
    items: [{ name: "仪表盘总览", href: "/", icon: Home }],
  },
  {
    label: "MCP 聚合网关",
    items: [
      { name: "MCP 后端接入", href: "/backends", icon: Server },
      { name: "聚合工具总览", href: "/tools", icon: Wrench },
    ],
  },
  {
    label: "技能与运行环境",
    items: [
      { name: "Agent Skills 中心", href: "/skills", icon: Package },
      { name: "Python 3 运行环境", href: "/environments", icon: Terminal },
      { name: "后台任务中心", href: "/tasks", icon: Activity },
    ],
  },
  {
    label: "安全与迁移",
    items: [
      { name: "访问控制与审计", href: "/access", icon: ShieldCheck },
      { name: "系统设置与备份", href: "/settings", icon: Settings },
    ],
  },
]

interface Tab {
  name: string
  href: string
}

interface HeaderProps {
  title?: string
  tabs?: Tab[]
}

let routesWarmed = false

export function Header({ title, tabs = navigationTabs }: HeaderProps) {
  const pathname = usePathname()
  const router = useRouter()
  const {
    activePreset,
    applyPreset,
    availablePresets,
    isCurrentThemeCustomized,
    isPresetCustomized,
    getPresetBackground,
    resetCurrentTheme,
  } = useTheme()
  const [mounted, setMounted] = useState(false)
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false)
  const [pendingHref, setPendingHref] = useState<string | null>(null)
  const [serverOnline, setServerOnline] = useState<"checking" | "online" | "offline">("online")

  // Global persistent background task indicator & quick drawer
  const [recentTasks, setRecentTasks] = useState<BackgroundTask[]>([])
  const [tasksLoading, setTasksLoading] = useState(true)
  const [taskDrawerOpen, setTaskDrawerOpen] = useState(false)
  const [selectedTask, setSelectedTask] = useState<BackgroundTask | null>(null)

  useEffect(() => {
    setMounted(true)
  }, [])

  const activePath = pendingHref ?? pathname
  const displayTitle = title || getPageTitleByPath(activePath)
  const isNavigating = pendingHref !== null && pendingHref !== pathname
  const currentPresetMeta = availablePresets.find((p) => p.id === activePreset)
  const runningTasksCount = recentTasks.filter(
    (t) => t.status === "queued" || t.status === "running"
  ).length

  useEffect(() => {
    setPendingHref(null)
  }, [pathname])

  useEffect(() => {
    if (routesWarmed) return
    routesWarmed = true
    const targets = navigationTabs.map((t) => t.href).filter((href) => href !== pathname)
    const timers: ReturnType<typeof setTimeout>[] = []
    targets.forEach((href, idx) => {
      timers.push(setTimeout(() => router.prefetch(href), 450 + idx * 220))
    })
    return () => timers.forEach(clearTimeout)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // Subscribe to background task updates via SSE + periodic fallback so refresh/navigation never loses task state
  useEffect(() => {
    let cancelled = false
    const fetchTasks = async () => {
      try {
        const list = await adminApi.listTasks()
        if (!cancelled) {
          setRecentTasks(list.slice(0, 15))
          setServerOnline("online")
        }
      } catch {
        if (!cancelled) setServerOnline("offline")
      } finally {
        if (!cancelled) setTasksLoading(false)
      }
    }
    fetchTasks()

    const timer = setInterval(fetchTasks, 4500)
    let es: EventSource | null = null
    try {
      const tok = getSavedAdminToken()
      const qs = tok ? `?token=${encodeURIComponent(tok)}` : ""
      es = new EventSource(`/api/admin/tasks/stream${qs}`)
      es.addEventListener("task_update", () => {
        fetchTasks()
      })
    } catch {
      // fallback polling handles updates
    }

    const onOpenTaskDrawer = () => {
      fetchTasks()
      setTaskDrawerOpen(true)
    }
    window.addEventListener("mcp-gateway:open-tasks", onOpenTaskDrawer)

    return () => {
      cancelled = true
      clearInterval(timer)
      es?.close()
      window.removeEventListener("mcp-gateway:open-tasks", onOpenTaskDrawer)
    }
  }, [])

  useEffect(() => {
    if (!selectedTask) return
    const updated = recentTasks.find((t) => t.id === selectedTask.id)
    if (updated) setSelectedTask(updated)
  }, [recentTasks, selectedTask])

  useEffect(() => {
    if (!mobileMenuOpen) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMobileMenuOpen(false)
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [mobileMenuOpen])

  const handleNavClick = (href: string) => {
    if (href !== pathname) setPendingHref(href)
    setMobileMenuOpen(false)
  }

  const handleLockConsole = async () => {
    try {
      await adminApi.logout()
    } catch {
      // ignore network errors during logout
    }
    setSavedAdminToken("")
    setMobileMenuOpen(false)
    window.dispatchEvent(new CustomEvent("mcp-gateway:logout"))
  }

  return (
    <TooltipProvider delayDuration={200}>
      {isNavigating && (
        <div
          aria-hidden="true"
          className="fixed top-0 left-0 right-0 z-[150] h-[2px] overflow-hidden bg-white/5"
        >
          <div className="h-full w-1/2 bg-theme-gradient animate-pulse" />
        </div>
      )}

      <header className="relative z-50 px-4 sm:px-6 pt-4">
        <div className="flex items-center justify-between gap-2 mb-3.5">
          <Link
            href="/"
            prefetch
            onClick={() => handleNavClick("/")}
            className="flex items-center gap-2.5 sm:gap-3 group min-w-0"
          >
            <div className="w-9 h-9 sm:w-10 sm:h-10 rounded-xl bg-theme-gradient flex items-center justify-center shrink-0">
              <Network className="text-white w-5 h-5" />
            </div>
            <div className="min-w-0">
              <span className="text-base sm:text-xl font-bold text-white block leading-tight truncate">
                MCP Gateway
              </span>
              <span className="text-[11px] text-[var(--text-muted)] block truncate">
                Rust 聚合网关 · Agent Skills 中心 · Python 3
              </span>
            </div>
          </Link>

          <div className="flex items-center gap-1.5 sm:gap-2 shrink-0">
            {/* 全局持续性任务状态胶囊：固定最小宽度防止状态文字变化引起相邻按钮偏移 */}
            <Button
              variant="glass"
              size="sm"
              onClick={() => setTaskDrawerOpen(true)}
              className={cn(
                "gap-1.5 rounded-full px-3 h-9 sm:min-w-[96px] justify-center shrink-0",
                runningTasksCount > 0 &&
                  "border-[rgba(var(--theme-primary-rgb),0.55)] bg-[rgba(var(--theme-primary-rgb),0.14)]"
              )}
              title="查看后台持续性任务进度与日志"
            >
              {runningTasksCount > 0 ? (
                <Loader2 className="w-3.5 h-3.5 text-theme animate-spin shrink-0" />
              ) : (
                <Activity className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
              )}
              <span className="text-xs font-medium">
                {runningTasksCount > 0 ? `${runningTasksCount} 项执行中` : "任务中心"}
              </span>
            </Button>

            {mounted ? (
              <DropdownMenu modal={false}>
                <DropdownMenuTrigger asChild id="header-theme-preset-trigger">
                  <Button
                    variant="glass"
                    size="sm"
                    className="gap-1.5 rounded-full px-3 h-9 sm:min-w-[100px] justify-center shrink-0"
                    title="切换主题预设"
                  >
                    <Palette className="w-3.5 h-3.5 text-theme shrink-0" />
                    <span className="hidden sm:inline text-xs font-medium">
                      {currentPresetMeta ? currentPresetMeta.name : "曜石暖金"}
                    </span>
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent
                  align="end"
                  className="w-60 glass-dropdown border border-[rgba(255,255,255,0.14)] rounded-2xl p-1.5 shadow-2xl"
                >
                  <DropdownMenuLabel className="text-xs text-[var(--text-muted)] px-2.5 py-1.5">
                    快捷切换外观主题预设
                  </DropdownMenuLabel>
                  <DropdownMenuSeparator className="bg-[rgba(255,255,255,0.08)]" />
                  {availablePresets.map((preset) => {
                    const selected = activePreset === preset.id
                    const customized = isPresetCustomized(preset.id)
                    const bgCfg = getPresetBackground(preset.id)
                    return (
                      <DropdownMenuItem
                        key={preset.id}
                        onClick={() => applyPreset(preset.id)}
                        className={cn(
                          "flex items-center justify-between gap-2.5 px-2.5 py-2 rounded-xl cursor-pointer",
                          selected
                            ? "bg-[rgba(var(--theme-primary-rgb),0.16)] text-white"
                            : "text-[var(--text-secondary)] focus:bg-[rgba(var(--theme-primary-rgb),0.12)] focus:text-white"
                        )}
                      >
                        <div className="flex items-center gap-2.5 min-w-0">
                          <span
                            className="w-6 h-6 rounded-lg border border-white/20 flex items-center justify-center shrink-0"
                            style={{
                              backgroundColor: bgCfg.baseFrom,
                              backgroundImage: buildBackgroundImageCss(bgCfg),
                            }}
                          >
                            <span
                              className="w-2.5 h-2.5 rounded-full"
                              style={{ backgroundColor: preset.previewAccent }}
                            />
                          </span>
                          <div className="min-w-0">
                            <div className="text-xs font-medium leading-tight flex items-center gap-1.5">
                              <span className="truncate">{preset.name}</span>
                              <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-white/10 text-[var(--text-muted)] shrink-0">
                                {customized ? "已微调" : preset.tag}
                              </span>
                            </div>
                          </div>
                        </div>
                        {selected && <Check className="w-3.5 h-3.5 text-theme shrink-0" />}
                      </DropdownMenuItem>
                    )
                  })}
                  <DropdownMenuSeparator className="bg-[rgba(255,255,255,0.08)]" />
                  {isCurrentThemeCustomized && (
                    <DropdownMenuItem
                      onClick={() => resetCurrentTheme()}
                      className="rounded-xl px-2.5 py-2 cursor-pointer text-xs text-amber-300 focus:bg-[rgba(var(--theme-primary-rgb),0.12)] flex items-center gap-1.5"
                    >
                      <RotateCcw className="w-3.5 h-3.5 shrink-0" />
                      <span>重置当前主题为默认</span>
                    </DropdownMenuItem>
                  )}
                  <DropdownMenuItem asChild className="rounded-xl px-2.5 py-2 cursor-pointer focus:bg-[rgba(var(--theme-primary-rgb),0.12)]">
                    <Link
                      href="/settings?tab=appearance"
                      onClick={() => handleNavClick("/settings")}
                      className="text-xs text-theme flex items-center justify-between w-full"
                    >
                      <span>微调背景渐变与外观</span>
                      <span>→</span>
                    </Link>
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            ) : (
              <Button
                variant="glass"
                size="sm"
                className="gap-1.5 rounded-full px-3 h-9 sm:min-w-[100px] justify-center shrink-0"
              >
                <Palette className="w-3.5 h-3.5 text-theme shrink-0" />
                <span className="hidden sm:inline text-xs font-medium">曜石暖金</span>
              </Button>
            )}

            {mounted ? (
              <Tooltip>
                <TooltipTrigger asChild>
                  <Link
                    href="/settings"
                    prefetch
                    onMouseEnter={() => router.prefetch("/settings")}
                    onClick={() => handleNavClick("/settings")}
                  >
                    <Button variant="glass-circle" size="icon-lg" className="w-9 h-9 sm:w-10 sm:h-10">
                      <Settings className="w-4 h-4 sm:w-5 sm:h-5" />
                    </Button>
                  </Link>
                </TooltipTrigger>
                <TooltipContent>
                  <p>系统策略、迁移备份与外观</p>
                </TooltipContent>
              </Tooltip>
            ) : (
              <Link href="/settings" prefetch onClick={() => handleNavClick("/settings")}>
                <Button variant="glass-circle" size="icon-lg" className="w-9 h-9 sm:w-10 sm:h-10">
                  <Settings className="w-4 h-4 sm:w-5 sm:h-5" />
                </Button>
              </Link>
            )}

            {mounted ? (
              <Tooltip>
                <TooltipTrigger asChild>
                  <a
                    href="https://github.com/ldEieK/mcp-gateway"
                    target="_blank"
                    rel="noopener noreferrer"
                    aria-label="GitHub 开源仓库"
                    className="inline-flex items-center justify-center rounded-full glass-circle w-9 h-9 sm:w-10 sm:h-10 text-white/80 hover:text-white transition-colors shrink-0 border border-[rgba(255,255,255,0.12)] bg-[rgba(255,255,255,0.06)] hover:bg-[rgba(255,255,255,0.14)]"
                  >
                    <svg
                      viewBox="0 0 24 24"
                      fill="currentColor"
                      className="w-4 h-4 sm:w-[18px] sm:h-[18px]"
                      aria-hidden="true"
                    >
                      <path d="M12 0C5.37 0 0 5.37 0 12c0 5.31 3.435 9.795 8.205 11.385.6.105.825-.255.825-.57 0-.285-.015-1.23-.015-2.235-3.015.555-3.795-.735-4.035-1.41-.135-.345-.72-1.41-1.23-1.695-.42-.225-1.02-.78-.015-.795.945-.015 1.62.87 1.845 1.23 1.08 1.815 2.805 1.305 3.495.99.105-.78.42-1.305.765-1.605-2.67-.3-5.46-1.335-5.46-5.925 0-1.305.465-2.385 1.23-3.225-.12-.3-.54-1.53.12-3.18 0 0 1.005-.315 3.3 1.23.96-.27 1.98-.405 3-.405s2.04.135 3 .405c2.295-1.56 3.3-1.23 3.3-1.23.66 1.65.24 2.88.12 3.18.765.84 1.23 1.905 1.23 3.225 0 4.605-2.805 5.625-5.475 5.925.435.375.81 1.095.81 2.22 0 1.605-.015 2.895-.015 3.3 0 .315.225.69.825.57A12.02 12.02 0 0 0 24 12c0-6.63-5.37-12-12-12Z" />
                    </svg>
                  </a>
                </TooltipTrigger>
                <TooltipContent>
                  <p>GitHub 开源仓库 · ldEieK/mcp-gateway</p>
                </TooltipContent>
              </Tooltip>
            ) : (
              <a
                href="https://github.com/ldEieK/mcp-gateway"
                target="_blank"
                rel="noopener noreferrer"
                aria-label="GitHub 开源仓库"
                className="inline-flex items-center justify-center rounded-full glass-circle w-9 h-9 sm:w-10 sm:h-10 text-white/80 hover:text-white transition-colors shrink-0 border border-[rgba(255,255,255,0.12)] bg-[rgba(255,255,255,0.06)] hover:bg-[rgba(255,255,255,0.14)]"
              >
                <svg
                  viewBox="0 0 24 24"
                  fill="currentColor"
                  className="w-4 h-4 sm:w-[18px] sm:h-[18px]"
                  aria-hidden="true"
                >
                  <path d="M12 0C5.37 0 0 5.37 0 12c0 5.31 3.435 9.795 8.205 11.385.6.105.825-.255.825-.57 0-.285-.015-1.23-.015-2.235-3.015.555-3.795-.735-4.035-1.41-.135-.345-.72-1.41-1.23-1.695-.42-.225-1.02-.78-.015-.795.945-.015 1.62.87 1.845 1.23 1.08 1.815 2.805 1.305 3.495.99.105-.78.42-1.305.765-1.605-2.67-.3-5.46-1.335-5.46-5.925 0-1.305.465-2.385 1.23-3.225-.12-.3-.54-1.53.12-3.18 0 0 1.005-.315 3.3 1.23.96-.27 1.98-.405 3-.405s2.04.135 3 .405c2.295-1.56 3.3-1.23 3.3-1.23.66 1.65.24 2.88.12 3.18.765.84 1.23 1.905 1.23 3.225 0 4.605-2.805 5.625-5.475 5.925.435.375.81 1.095.81 2.22 0 1.605-.015 2.895-.015 3.3 0 .315.225.69.825.57A12.02 12.02 0 0 0 24 12c0-6.63-5.37-12-12-12Z" />
                </svg>
              </a>
            )}

            {mounted ? (
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    variant="glass-circle"
                    size="icon-lg"
                    onClick={handleLockConsole}
                    aria-label="退出管理员登录"
                    className="w-9 h-9 sm:w-10 sm:h-10 text-white/75 hover:text-red-300"
                  >
                    <LogOut className="w-4 h-4 sm:w-[18px] sm:h-[18px]" />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>
                  <p>退出管理员登录</p>
                </TooltipContent>
              </Tooltip>
            ) : (
              <Button
                variant="glass-circle"
                size="icon-lg"
                onClick={handleLockConsole}
                aria-label="退出管理员登录"
                className="w-9 h-9 sm:w-10 sm:h-10"
              >
                <LogOut className="w-4 h-4 sm:w-[18px] sm:h-[18px]" />
              </Button>
            )}
          </div>
        </div>

        <div className="glass-header px-3 sm:px-5 py-2.5">
          <div className="flex items-center justify-between gap-4">
            <div className="flex items-center gap-2 sm:gap-3 min-w-0 flex-1">
              <Button
                variant="ghost"
                size="icon"
                className="flex-shrink-0 text-[var(--text-tertiary)] hover:text-white hover:bg-[rgba(255,255,255,var(--ui-opacity-10))]"
                onClick={() => setMobileMenuOpen(true)}
                aria-label="展开导航抽屉"
              >
                <LayoutDashboard className="hidden md:block w-5 h-5" />
                <Menu className="md:hidden w-5 h-5" />
              </Button>

              <h1 className="md:hidden text-base font-semibold text-white truncate">
                {displayTitle}
              </h1>

              {tabs && tabs.length > 0 && (
                <nav className="hidden md:flex items-center gap-1 overflow-x-auto scrollbar-hide">
                  {tabs.map((tab) => {
                    const isActive =
                      activePath === tab.href ||
                      (tab.href !== "/" && activePath.startsWith(tab.href))
                    return (
                      <Link
                        key={tab.href}
                        href={tab.href}
                        prefetch
                        onMouseEnter={() => router.prefetch(tab.href)}
                        onClick={() => handleNavClick(tab.href)}
                        className={cn(
                          "px-3 py-1.5 rounded-full text-[13px] font-medium whitespace-nowrap transition-colors duration-150",
                          isActive
                            ? "bg-theme-gradient text-white shadow-sm"
                            : "text-[var(--text-tertiary)] hover:text-white hover:bg-[rgba(255,255,255,var(--ui-opacity-10))]"
                        )}
                      >
                        {tab.name}
                      </Link>
                    )
                  })}
                </nav>
              )}
            </div>

            <div className="hidden 2xl:flex items-center shrink-0 pl-4 border-l border-[rgba(255,255,255,0.08)]">
              <h1 className="text-sm font-medium text-[var(--text-secondary)] truncate max-w-[240px]">
                {displayTitle}
              </h1>
            </div>
          </div>
        </div>

        {/* 侧边抽屉导航 */}
        {mobileMenuOpen && (
          <div className="fixed inset-0 z-[100]">
            <div
              className="absolute inset-0 bg-black/65 backdrop-blur-sm transition-opacity"
              onClick={() => setMobileMenuOpen(false)}
            />
            <aside className="absolute left-0 top-0 h-full w-[272px] max-w-[84vw] glass-sidebar animate-slide-in flex flex-col">
              <div className="px-4 py-4 border-b border-white/[0.07] flex items-center justify-between gap-2.5 shrink-0">
                <Link
                  href="/"
                  prefetch
                  className="flex items-center gap-2.5 min-w-0"
                  onClick={() => handleNavClick("/")}
                >
                  <div className="w-9 h-9 rounded-xl bg-theme-gradient flex items-center justify-center shrink-0 shadow-sm">
                    <Network className="text-white w-4 h-4" />
                  </div>
                  <div className="min-w-0">
                    <span className="text-[15px] font-semibold tracking-tight text-white block leading-tight truncate">
                      MCP Gateway
                    </span>
                    <span className="text-[11px] text-white/40 block mt-0.5 leading-tight truncate">
                      Multi-Protocol MCP · v0.2.0
                    </span>
                  </div>
                </Link>
                <button
                  type="button"
                  onClick={() => setMobileMenuOpen(false)}
                  aria-label="关闭侧边栏"
                  className="w-8 h-8 rounded-full border border-white/[0.1] bg-white/[0.03] hover:bg-white/[0.09] text-white/55 hover:text-white flex items-center justify-center transition-colors shrink-0"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              <nav className="flex-1 overflow-y-auto px-3 py-4 space-y-5 scrollbar-hide">
                {drawerNavGroups.map((group) => (
                  <div key={group.label}>
                    <div className="px-3 mb-1.5 text-[11px] font-medium tracking-wider text-white/35 select-none">
                      {group.label}
                    </div>
                    <div className="space-y-0.5">
                      {group.items.map((item) => {
                        const Icon = item.icon
                        const isActive =
                          activePath === item.href ||
                          (item.href !== "/" && activePath.startsWith(item.href))
                        return (
                          <Link
                            key={item.href}
                            href={item.href}
                            prefetch
                            onMouseEnter={() => router.prefetch(item.href)}
                            onClick={() => handleNavClick(item.href)}
                            className={cn(
                              "relative flex items-center justify-between gap-2.5 px-3 py-2 rounded-xl text-[13.5px] transition-all duration-150 group",
                              isActive
                                ? "bg-[rgba(var(--theme-primary-rgb),0.14)] border border-[rgba(var(--theme-primary-rgb),0.28)] text-white font-medium"
                                : "border border-transparent text-white/65 hover:text-white hover:bg-white/[0.05] font-normal"
                            )}
                          >
                            <div className="flex items-center gap-2.5 min-w-0">
                              <Icon
                                className={cn(
                                  "w-4 h-4 shrink-0 transition-colors",
                                  isActive ? "text-theme" : "text-white/40 group-hover:text-white/80"
                                )}
                              />
                              <span className="truncate">{item.name}</span>
                            </div>
                          </Link>
                        )
                      })}
                    </div>
                  </div>
                ))}
              </nav>

              <div className="p-3 border-t border-white/[0.07] shrink-0">
                <div className="rounded-xl bg-white/[0.03] border border-white/[0.08] px-3 py-2.5 flex items-center justify-between gap-2.5">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <div className="relative w-8 h-8 rounded-full bg-white/[0.08] border border-white/[0.1] flex items-center justify-center shrink-0">
                      <User className="w-4 h-4 text-white/75" />
                      <span
                        className={cn(
                          "absolute -bottom-0.5 -right-0.5 w-2.5 h-2.5 rounded-full border-2 border-[var(--theme-bg-color)]",
                          serverOnline === "online" ? "bg-emerald-400" : "bg-red-400"
                        )}
                      />
                    </div>
                    <div className="min-w-0">
                      <p className="text-xs font-medium text-white leading-tight truncate">
                        Gateway Admin
                      </p>
                      <p className="text-[11px] text-white/45 mt-0.5 leading-tight truncate">
                        {serverOnline === "online" ? "Rust 网关在线" : "后端未连接"}
                      </p>
                    </div>
                  </div>

                  <button
                    type="button"
                    onClick={handleLockConsole}
                    title="退出管理员登录"
                    className="w-8 h-8 rounded-lg text-white/55 hover:text-red-300 hover:bg-white/[0.08] flex items-center justify-center transition-colors shrink-0"
                  >
                    <LogOut className="w-4 h-4" />
                  </button>
                </div>
              </div>
            </aside>
          </div>
        )}
      </header>

      {/* 全局快捷任务抽屉：跨页面随时查看持续性操作状态与实时输出 */}
      <GlassDrawer
        isOpen={taskDrawerOpen}
        onClose={() => setTaskDrawerOpen(false)}
        title="后台持续性任务追踪"
        subtitle="切换或刷新页面不会中断后台任务，所有依赖安装、后端同步与 GitHub 导入全程可追溯"
        size="lg"
        footer={
          <div className="flex items-center justify-between w-full">
            <Link
              href="/tasks"
              onClick={() => setTaskDrawerOpen(false)}
              className="text-xs text-theme hover:underline"
            >
              打开完整任务中心视图 →
            </Link>
            <GlassButton size="sm" variant="ghost" onClick={() => setTaskDrawerOpen(false)}>
              关闭
            </GlassButton>
          </div>
        }
      >
        {tasksLoading && recentTasks.length === 0 ? (
          <div className="py-14 flex flex-col items-center justify-center gap-2.5 text-xs text-[var(--text-tertiary)]">
            <Loader2 className="w-5 h-5 text-theme animate-spin" />
            <span>正在加载任务列表...</span>
          </div>
        ) : recentTasks.length === 0 ? (
          <div className="py-10 text-center text-sm text-[var(--text-muted)]">
            暂无后台任务记录
          </div>
        ) : (
          <div className="space-y-3">
            {recentTasks.map((t) => {
              const active = selectedTask?.id === t.id
              return (
                <div
                  key={t.id}
                  onClick={() => setSelectedTask(active ? null : t)}
                  className={cn(
                    "p-3.5 rounded-xl border cursor-pointer transition-colors space-y-2",
                    active
                      ? "bg-[rgba(var(--theme-primary-rgb),0.1)] border-[rgba(var(--theme-primary-rgb),0.4)]"
                      : "bg-white/[0.03] border-white/[0.08] hover:bg-white/[0.06]"
                  )}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm font-medium text-white truncate">
                      {t.target_name || t.task_type}
                    </span>
                    <span
                      className={cn(
                        "text-[11px] px-2 py-0.5 rounded-full shrink-0",
                        t.status === "succeeded" && "bg-emerald-500/20 text-emerald-300",
                        (t.status === "running" || t.status === "queued") &&
                          "bg-sky-500/20 text-sky-300",
                        t.status === "failed" && "bg-red-500/20 text-red-300",
                        (t.status === "cancelled" || t.status === "unknown") &&
                          "bg-amber-500/20 text-amber-300"
                      )}
                    >
                      {t.status} · {t.stage}
                    </span>
                  </div>
                  <p className="text-xs text-[var(--text-tertiary)]">{t.stage_message}</p>
                  {typeof t.progress_percent === "number" && (
                    <div className="w-full h-1.5 rounded-full bg-white/10 overflow-hidden">
                      <div
                        className="h-full bg-theme-gradient transition-all"
                        style={{ width: `${Math.min(100, Math.max(0, t.progress_percent))}%` }}
                      />
                    </div>
                  )}
                  {active && (
                    <div className="pt-2 space-y-2" onClick={(e) => e.stopPropagation()}>
                      <CodeViewer
                        code={t.logs_text || "暂无输出日志"}
                        language="text"
                        filename={`${t.id}.log`}
                        maxHeight="240px"
                      />
                      <div className="flex justify-end gap-2">
                        {(t.status === "running" || t.status === "queued") && t.cancellable && (
                          <GlassButton
                            size="sm"
                            variant="danger"
                            onClick={async () => {
                              await adminApi.cancelTask(t.id)
                            }}
                          >
                            取消任务
                          </GlassButton>
                        )}
                        {(t.status === "failed" ||
                          t.status === "cancelled" ||
                          t.status === "unknown") &&
                          t.retryable && (
                            <GlassButton
                              size="sm"
                              variant="primary"
                              onClick={async () => {
                                const nt = await adminApi.retryTask(t.id)
                                setSelectedTask(nt)
                              }}
                            >
                              重试任务
                            </GlassButton>
                          )}
                      </div>
                    </div>
                  )}
                </div>
              )
            })}
          </div>
        )}
      </GlassDrawer>
    </TooltipProvider>
  )
}
