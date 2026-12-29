"use client"

import { useEffect } from "react"
import { CheckCircle2, AlertTriangle, Info, X } from "lucide-react"

interface GlassToastProps {
  message: string | null
  onClose: () => void
  tone?: "success" | "error" | "info"
  durationMs?: number
}

export function GlassToast({
  message,
  onClose,
  tone,
  durationMs = 4200,
}: GlassToastProps) {
  useEffect(() => {
    if (!message || durationMs <= 0) return
    const timer = setTimeout(onClose, durationMs)
    return () => clearTimeout(timer)
  }, [message, durationMs, onClose])

  if (!message) return null

  const resolvedTone =
    tone ??
    (message.includes("失败") || message.includes("异常") || message.includes("错误") || message.includes("无效") || message.includes("冲突")
      ? "error"
      : "success")

  const styleMap = {
    success: "mc-toast-success border-emerald-500/45 bg-[#101c17] text-emerald-100",
    error: "mc-toast-error border-red-500/45 bg-[#201214] text-red-100",
    info: "mc-toast-info border-sky-500/45 bg-[#111924] text-sky-100",
  }

  const Icon =
    resolvedTone === "error" ? AlertTriangle : resolvedTone === "info" ? Info : CheckCircle2

  return (
    <div
      role="status"
      aria-live="polite"
      className="fixed top-4 left-4 right-4 sm:left-auto sm:right-6 sm:top-5 z-[180] flex justify-end pointer-events-none"
    >
      <div
        className={`pointer-events-auto max-w-md w-full sm:w-auto flex items-start gap-2.5 px-4 py-3 rounded-2xl border shadow-2xl text-sm animate-scale-in transition-all duration-200 ${styleMap[resolvedTone]}`}
      >
        <Icon className="w-4 h-4 mt-0.5 shrink-0" />
        <span className="flex-1 leading-snug break-words">{message}</span>
        <button
          type="button"
          onClick={onClose}
          aria-label="关闭提示"
          className="p-0.5 rounded-md opacity-70 hover:opacity-100 transition-opacity shrink-0"
        >
          <X className="w-4 h-4" />
        </button>
      </div>
    </div>
  )
}
