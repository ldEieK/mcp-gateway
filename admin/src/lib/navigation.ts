export interface NavTab {
  name: string
  href: string
  title: string
}

export const navigationTabs: NavTab[] = [
  { name: "仪表盘", href: "/", title: "MCP 网关与技能中心总览" },
  { name: "MCP 后端", href: "/backends", title: "MCP 后端连接与健康管理" },
  { name: "工具总览", href: "/tools", title: "聚合工具命名空间与在线调试" },
  { name: "技能中心", href: "/skills", title: "Agent Skills 技能包管理与分发" },
  { name: "Python 环境", href: "/environments", title: "Python 3 依赖检测与运行环境" },
  { name: "任务中心", href: "/tasks", title: "持续性后台任务追踪中心" },
  { name: "访问控制", href: "/access", title: "客户端凭证、权限与审计日志" },
  { name: "系统设置", href: "/settings", title: "网关策略、备份迁移与外观" },
]

export function getPageTitleByPath(pathname: string): string {
  const exact = navigationTabs.find((t) => t.href === pathname)
  if (exact) return exact.title
  const prefix = navigationTabs.find((t) => t.href !== "/" && pathname.startsWith(t.href))
  return prefix ? prefix.title : "MCP 网关控制台"
}
