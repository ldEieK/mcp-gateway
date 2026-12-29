import type { Metadata } from "next"
import { type ReactNode } from "react"
import "./globals.css"
import { ThemeProvider } from "@/contexts/theme-context"
import { ThemeScript } from "@/components/theme-script"
import { HydrationFix } from "@/components/hydration-fix"
import { AuthGate } from "@/components/auth-gate"
import { Header } from "@/components/layout"

export const metadata: Metadata = {
  title: "MCP Gateway · 网关与 Agent Skills 技能中心",
  description: "自托管 MCP Streamable HTTP 聚合网关 · Agent Skills 开放规范技能中心 · Python 3 依赖与运行环境管理台",
}

export default function RootLayout({
  children,
}: Readonly<{
  children: ReactNode
}>) {
  return (
    <html lang="zh-CN" suppressHydrationWarning>
      <head>
        <ThemeScript />
      </head>
      <body suppressHydrationWarning>
        <HydrationFix />
        <ThemeProvider>
          <AuthGate>
            <div className="min-h-screen flex flex-col overflow-x-clip">
              <Header />
              <main className="flex-1">{children}</main>
            </div>
          </AuthGate>
        </ThemeProvider>
      </body>
    </html>
  )
}
