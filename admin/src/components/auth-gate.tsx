"use client"

import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react"
import { GlassCard, GlassButton, GlassInput } from "@/components/glass"
import { adminApi, setSavedAdminToken } from "@/lib/api"
import { AlertTriangle, Eye, EyeOff, Loader2, Lock, Network } from "lucide-react"

type AuthStage = "checking" | "unauthenticated" | "authenticated"

export function AuthGate({ children }: { children: ReactNode }) {
  const [stage, setStage] = useState<AuthStage>("checking")
  const [password, setPassword] = useState("")
  const [showPassword, setShowPassword] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [submitting, setSubmitting] = useState(false)

  const checkSession = useCallback(async () => {
    try {
      const st = await adminApi.getAuthStatus()
      if (!st.auth_required || st.authenticated) {
        setStage("authenticated")
      } else {
        setStage("unauthenticated")
      }
    } catch {
      // 后端无法访问时也先要求登录或重试验证，避免未登录直接暴露后台界面
      setStage("unauthenticated")
      setErr("无法连接到网关后端服务，请确认后端已启动后再试")
    }
  }, [])

  useEffect(() => {
    checkSession()

    const onRequireLogin = () => {
      setSavedAdminToken("")
      setPassword("")
      setStage("unauthenticated")
    }

    window.addEventListener("mcp-gateway:auth-required", onRequireLogin)
    window.addEventListener("mobile-chat:auth-required", onRequireLogin)
    window.addEventListener("mcp-gateway:logout", onRequireLogin)
    return () => {
      window.removeEventListener("mcp-gateway:auth-required", onRequireLogin)
      window.removeEventListener("mobile-chat:auth-required", onRequireLogin)
      window.removeEventListener("mcp-gateway:logout", onRequireLogin)
    }
  }, [checkSession])

  const handleLogin = async (e?: FormEvent) => {
    e?.preventDefault()
    const trimmed = password.trim()
    if (!trimmed || submitting) return

    setSubmitting(true)
    setErr(null)
    try {
      const res = await adminApi.login(trimmed)
      if (res.session_token) {
        setSavedAdminToken(res.session_token)
      }
      setPassword("")
      setStage("authenticated")
    } catch (error) {
      setErr(error instanceof Error ? error.message : "管理员密码验证失败")
    } finally {
      setSubmitting(false)
    }
  }

  if (stage === "checking") {
    return (
      <div className="min-h-screen flex flex-col items-center justify-center px-4">
        <div className="flex flex-col items-center gap-3.5 text-center">
          <div className="w-12 h-12 rounded-2xl bg-[rgba(var(--theme-primary-rgb),0.14)] border border-[rgba(var(--theme-primary-rgb),0.3)] flex items-center justify-center">
            <Loader2 className="w-6 h-6 text-theme animate-spin" />
          </div>
          <p className="text-sm text-[var(--text-tertiary)]">正在验证管理员登录状态...</p>
        </div>
      </div>
    )
  }

  if (stage === "unauthenticated") {
    return (
      <div className="min-h-screen flex items-center justify-center px-4 py-10">
        <GlassCard className="w-full max-w-[400px] p-6 sm:p-7 space-y-6 shadow-2xl border border-white/[0.12]">
          <div className="flex flex-col items-center text-center space-y-2.5">
            <div className="w-12 h-12 rounded-2xl bg-theme-gradient flex items-center justify-center shadow-lg">
              <Network className="w-6 h-6 text-white" />
            </div>
            <div className="space-y-1">
              <h1 className="text-xl font-bold text-white tracking-tight">MCP Gateway 管理后台</h1>
              <p className="text-xs text-[var(--text-muted)]">
                请输入管理员密码登录网关与 Agent Skills 控制台
              </p>
            </div>
          </div>

          <form onSubmit={handleLogin} className="space-y-4">
            <div className="space-y-1.5">
              <label htmlFor="admin-login-password" className="block text-xs font-medium text-[var(--text-secondary)]">
                管理员密码
              </label>
              <div className="relative">
                <span className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)]">
                  <Lock className="w-4 h-4" />
                </span>
                <GlassInput
                  id="admin-login-password"
                  type={showPassword ? "text" : "password"}
                  autoComplete="current-password"
                  autoFocus
                  placeholder="请输入管理员密码"
                  value={password}
                  onChange={(e) => {
                    setPassword(e.target.value)
                    if (err) setErr(null)
                  }}
                  className="pl-10 pr-10"
                />
                <button
                  type="button"
                  onClick={() => setShowPassword((v) => !v)}
                  aria-label={showPassword ? "隐藏密码" : "显示密码"}
                  className="absolute right-3 top-1/2 -translate-y-1/2 p-1 rounded-md text-[var(--text-muted)] hover:text-white transition-colors"
                >
                  {showPassword ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
                </button>
              </div>
            </div>

            <div className="min-h-[44px] flex items-center" aria-live="polite">
              <div
                className={`w-full flex items-center gap-2 rounded-xl border px-3.5 py-2 text-xs transition-opacity duration-150 ${
                  err
                    ? "border-red-500/35 bg-red-500/12 text-red-200 opacity-100"
                    : "border-transparent bg-transparent text-transparent opacity-0 pointer-events-none select-none"
                }`}
              >
                <AlertTriangle className="w-4 h-4 shrink-0 text-red-400" />
                <span className="leading-snug line-clamp-2">{err || "\u00A0"}</span>
              </div>
            </div>

            <GlassButton
              type="submit"
              variant="primary"
              className="w-full h-10"
              disabled={submitting || !password.trim()}
            >
              {submitting ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" />
                  正在登录...
                </>
              ) : (
                "登录管理后台"
              )}
            </GlassButton>
          </form>

          <p className="text-[11px] text-center text-[var(--text-muted)] leading-relaxed">
            登录后可在「系统设置 → HTTP / 协议与安全」中随时修改管理员密码
          </p>
        </GlassCard>
      </div>
    )
  }

  return <>{children}</>
}
