"use client"

import { useEffect, useState, type ReactNode } from "react"
import { GlassCard, GlassButton, GlassInput } from "@/components/glass"
import { adminApi, getSavedAdminToken, setSavedAdminToken } from "@/lib/api"
import { Lock } from "lucide-react"

export function AuthGate({ children }: { children: ReactNode }) {
  const [locked, setLocked] = useState(false)
  const [tokenInput, setTokenInput] = useState("")
  const [err, setErr] = useState<string | null>(null)
  const [checking, setChecking] = useState(false)

  useEffect(() => {
    const check = async () => {
      try {
        const st = await adminApi.getAuthStatus()
        if (st.auth_required) {
          const saved = getSavedAdminToken()
          if (!saved) {
            setLocked(true)
          } else {
            await adminApi.verifyToken(saved).catch(() => setLocked(true))
          }
        }
      } catch {
        // 后端未启动时交由各页面正常提示连接状态
      }
    }
    check()

    const onAuthRequired = () => setLocked(true)
    window.addEventListener("mobile-chat:auth-required", onAuthRequired)
    return () => window.removeEventListener("mobile-chat:auth-required", onAuthRequired)
  }, [])

  const handleUnlock = async () => {
    setChecking(true)
    setErr(null)
    try {
      await adminApi.verifyToken(tokenInput.trim())
      setSavedAdminToken(tokenInput.trim())
      setLocked(false)
      window.location.reload()
    } catch (e) {
      setErr(e instanceof Error ? e.message : "访问口令验证失败")
    } finally {
      setChecking(false)
    }
  }

  return (
    <>
      {children}
      {locked && (
        <div className="fixed inset-0 z-[200] bg-black/80 backdrop-blur-md flex items-center justify-center p-4">
          <GlassCard className="w-full max-w-sm p-6 space-y-4">
            <div className="flex items-center gap-3">
              <div className="w-10 h-10 rounded-xl bg-theme-gradient flex items-center justify-center">
                <Lock className="w-5 h-5 text-white" />
              </div>
              <div>
                <h2 className="text-lg font-semibold text-white">管理台安全验证</h2>
                <p className="text-xs text-[var(--text-muted)]">服务端已启用 ADMIN_TOKEN 口令保护</p>
              </div>
            </div>
            <GlassInput
              type="password"
              placeholder="请输入服务端 .env 中的 ADMIN_TOKEN"
              value={tokenInput}
              onChange={(e) => setTokenInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleUnlock()
              }}
            />
            {err && <p className="text-xs text-red-400">{err}</p>}
            <GlassButton variant="primary" className="w-full" onClick={handleUnlock} disabled={checking || !tokenInput.trim()}>
              {checking ? "验证中..." : "解锁控制台"}
            </GlassButton>
          </GlassCard>
        </div>
      )}
    </>
  )
}
