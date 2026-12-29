"use client"

import { cn } from "@/lib/utils"
import Link from "next/link"
import { usePathname } from "next/navigation"
import {
  Home,
  Bot,
  Code2,
  Clock,
  KeyRound,
  ScrollText,
  Image as ImageIcon,
  Settings,
  Menu,
  X,
  Sparkles,
  User,
  ExternalLink,
  Network,
  type LucideIcon,
} from "lucide-react"
import { useState } from "react"

interface SidebarGroup {
  label: string
  items: {
    name: string
    href: string
    icon: LucideIcon
  }[]
}

const sidebarGroups: SidebarGroup[] = [
  {
    label: "核心看板",
    items: [{ name: "控制台总览", href: "/", icon: Home }],
  },
  {
    label: "智能自动化",
    items: [
      { name: "应用机器人", href: "/bots", icon: Bot },
      { name: "脚本与 AI 工具", href: "/scripts", icon: Code2 },
      { name: "定时任务调度", href: "/cron", icon: Clock },
    ],
  },
  {
    label: "网络与数据",
    items: [
      { name: "代理组与隧道", href: "/proxies", icon: Network },
      { name: "凭证与重登会话", href: "/credentials", icon: KeyRound },
      { name: "执行日志与日报", href: "/logs", icon: ScrollText },
      { name: "图床与媒体中心", href: "/media", icon: ImageIcon },
    ],
  },
  {
    label: "系统配置",
    items: [{ name: "系统配置中心", href: "/settings", icon: Settings }],
  },
]

export function Sidebar() {
  const pathname = usePathname()
  const [isMobileOpen, setIsMobileOpen] = useState(false)
  const h5Url = process.env.NEXT_PUBLIC_H5_URL || "http://127.0.0.1:5173"

  return (
    <>
      <button
        type="button"
        className="lg:hidden fixed top-4 left-4 z-50 p-2 rounded-lg glass"
        onClick={() => setIsMobileOpen(!isMobileOpen)}
      >
        {isMobileOpen ? <X className="w-5 h-5 text-white" /> : <Menu className="w-5 h-5 text-white" />}
      </button>

      {isMobileOpen && (
        <div
          className="lg:hidden fixed inset-0 bg-black/65 backdrop-blur-sm z-30"
          onClick={() => setIsMobileOpen(false)}
        />
      )}

      <aside
        className={cn(
          "fixed left-0 top-0 h-screen w-[268px] glass-sidebar z-40 transition-transform duration-300 lg:translate-x-0 flex flex-col",
          isMobileOpen ? "translate-x-0" : "-translate-x-full lg:translate-x-0"
        )}
      >
        <div className="px-4 py-4 border-b border-white/[0.07] flex items-center justify-between shrink-0">
          <Link href="/" className="flex items-center gap-2.5 min-w-0">
            <div className="w-9 h-9 rounded-xl bg-theme-gradient flex items-center justify-center shrink-0">
              <Sparkles className="w-4 h-4 text-white" />
            </div>
            <div className="min-w-0">
              <span className="text-[15px] font-semibold text-white block leading-tight truncate">
                MobileChat
              </span>
              <span className="text-[11px] text-white/40 block mt-0.5 leading-tight truncate">
                AI 自动化管理后台 · v0.3.0
              </span>
            </div>
          </Link>
        </div>

        <nav className="flex-1 overflow-y-auto px-3 py-4 space-y-5 scrollbar-hide">
          {sidebarGroups.map((group) => (
            <div key={group.label}>
              <div className="px-3 mb-1.5 text-[11px] font-medium tracking-wider text-white/35 select-none">
                {group.label}
              </div>
              <div className="space-y-0.5">
                {group.items.map((item) => {
                  const Icon = item.icon
                  const isActive =
                    pathname === item.href ||
                    (item.href !== "/" && pathname.startsWith(item.href))
                  return (
                    <Link
                      key={item.href}
                      href={item.href}
                      onClick={() => setIsMobileOpen(false)}
                      className={cn(
                        "relative flex items-center justify-between gap-2.5 px-3 py-2 rounded-xl text-[13.5px] transition-all duration-200 group",
                        isActive
                          ? "bg-[rgba(var(--theme-primary-rgb),0.12)] border border-[rgba(var(--theme-primary-rgb),0.26)] text-white font-medium"
                          : "border border-transparent text-white/65 hover:text-white hover:bg-white/[0.05] font-normal"
                      )}
                    >
                      {isActive && (
                        <span
                          aria-hidden="true"
                          className="absolute left-0 top-1/2 -translate-y-1/2 w-[3px] h-4 rounded-r-full bg-theme-gradient"
                        />
                      )}
                      <div className="flex items-center gap-2.5 min-w-0">
                        <Icon
                          className={cn(
                            "w-4 h-4 shrink-0 transition-colors",
                            isActive ? "text-theme" : "text-white/40 group-hover:text-white/80"
                          )}
                        />
                        <span className="truncate">{item.name}</span>
                      </div>
                      {isActive && (
                        <span
                          aria-hidden="true"
                          className="w-1.5 h-1.5 rounded-full bg-theme-gradient shrink-0"
                        />
                      )}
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
                <span className="absolute -bottom-0.5 -right-0.5 w-2.5 h-2.5 rounded-full border-2 border-[#0e0f14] bg-emerald-400" />
              </div>
              <div className="min-w-0">
                <p className="text-xs font-medium text-white leading-tight truncate">Admin · 管理员</p>
                <p className="text-[11px] text-white/45 mt-0.5 leading-tight truncate">在线 · 服务正常</p>
              </div>
            </div>
            <a
              href={h5Url}
              target="_blank"
              rel="noreferrer"
              title="打开 H5 聊天端"
              className="w-8 h-8 rounded-lg text-white/45 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors shrink-0"
            >
              <ExternalLink className="w-4 h-4" />
            </a>
          </div>
        </div>
      </aside>
    </>
  )
}
