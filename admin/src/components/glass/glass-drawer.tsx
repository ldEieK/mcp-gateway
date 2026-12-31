"use client"

import { cn } from "@/lib/utils"
import { X } from "lucide-react"
import { ReactNode, useEffect, useState } from "react"

interface GlassDrawerProps {
  isOpen: boolean
  onClose: () => void
  title: string
  subtitle?: string
  badge?: ReactNode
  footer?: ReactNode
  size?: "md" | "lg" | "xl"
  closeOnBackdrop?: boolean
  closeOnEscape?: boolean
  zIndexClass?: string
  children: ReactNode
}

const WIDTH_MAP = {
  md: "sm:w-[480px] sm:max-w-[92vw]",
  lg: "sm:w-[52vw] sm:min-w-[580px] sm:max-w-[1160px]",
  xl: "sm:w-[66vw] sm:min-w-[780px] sm:max-w-[1640px]",
}

const TRANSITION_MS = 210

export function GlassDrawer({
  isOpen,
  onClose,
  title,
  subtitle,
  badge,
  footer,
  size = "lg",
  closeOnBackdrop = true,
  closeOnEscape = true,
  zIndexClass = "z-[95]",
  children,
}: GlassDrawerProps) {
  const [mounted, setMounted] = useState(isOpen)
  const [visible, setVisible] = useState(false)
  const [settled, setSettled] = useState(isOpen)

  useEffect(() => {
    if (isOpen) {
      setMounted(true)
      setSettled(false)
      let raf2 = 0
      let settleTimer = 0 as unknown as ReturnType<typeof setTimeout>
      const raf1 = requestAnimationFrame(() => {
        raf2 = requestAnimationFrame(() => {
          setVisible(true)
          settleTimer = setTimeout(() => setSettled(true), TRANSITION_MS + 20)
        })
      })
      return () => {
        cancelAnimationFrame(raf1)
        cancelAnimationFrame(raf2)
        clearTimeout(settleTimer)
      }
    } else {
      setSettled(false)
      setVisible(false)
      const timer = setTimeout(() => setMounted(false), TRANSITION_MS)
      return () => clearTimeout(timer)
    }
  }, [isOpen])

  useEffect(() => {
    if (!isOpen || !closeOnEscape) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose()
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [isOpen, closeOnEscape, onClose])

  if (!mounted) return null

  return (
    <div className={cn("fixed inset-0 flex justify-end overflow-hidden", zIndexClass)}>
      <div
        className={cn(
          "absolute inset-0 bg-black/65 backdrop-blur-sm transition-opacity duration-200 ease-out",
          visible ? "opacity-100" : "opacity-0 pointer-events-none"
        )}
        onClick={closeOnBackdrop ? onClose : undefined}
      />

      <div
        className={cn(
          "relative z-10 w-full h-dvh max-h-dvh flex flex-col border-l border-[rgba(255,255,255,0.14)]",
          "mc-surface-drawer bg-[#101014] shadow-2xl",
          !settled && "will-change-transform transition-transform duration-200 ease-out",
          !settled && (visible ? "translate-x-0" : "translate-x-full"),
          WIDTH_MAP[size]
        )}
      >
        <div className="px-6 py-4 border-b border-[rgba(255,255,255,0.08)] bg-[#101014] flex items-start justify-between gap-4 shrink-0">
          <div className="min-w-0">
            <div className="flex items-center gap-2.5 flex-wrap">
              <h2 className="text-lg font-semibold text-white truncate">{title}</h2>
              {badge}
            </div>
            {subtitle && (
              <p className="text-[13px] text-[var(--text-tertiary)] mt-1 truncate">{subtitle}</p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="关闭抽屉"
            className="p-1.5 rounded-lg text-[var(--text-tertiary)] hover:text-white hover:bg-white/10 transition-colors shrink-0"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <div className="flex-1 min-h-0 overflow-y-auto px-6 py-5 space-y-5 text-sm leading-relaxed">
          {children}
        </div>

        {footer && (
          <div className="mc-surface-footer px-6 py-3.5 border-t border-[rgba(255,255,255,0.08)] bg-[#0c0d11] flex items-center justify-end gap-2.5 shrink-0">
            {footer}
          </div>
        )}
      </div>
    </div>
  )
}
