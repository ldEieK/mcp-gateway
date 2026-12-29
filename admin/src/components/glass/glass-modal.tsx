"use client"

import { cn } from "@/lib/utils"
import { X } from "lucide-react"
import { HTMLAttributes, ReactNode, forwardRef, useEffect } from "react"

interface GlassModalProps extends HTMLAttributes<HTMLDivElement> {
  isOpen: boolean
  onClose: () => void
  title?: string
  subtitle?: string
  /** 固定在标题栏下方的副头部（如多步骤/多标签切换条），切换标签或滚动正文时位置始终锁定 */
  subHeader?: ReactNode
  footer?: ReactNode
  size?: "sm" | "md" | "lg" | "xl" | "2xl" | "3xl" | "4xl" | "5xl" | "6xl" | "7xl"
  /** 固定高度档位，避免切换标签页或动态显隐表单项时弹窗上下跳动 */
  height?: "auto" | "md" | "lg" | "xl"
  /** 是否允许点击遮罩空白处关闭弹窗。表单/编辑弹窗默认 false，防止误点丢失输入。 */
  closeOnBackdrop?: boolean
  /** 是否允许按 Esc 键关闭弹窗。表单/编辑弹窗默认 false，防止误按丢失输入。 */
  closeOnEscape?: boolean
}

const SIZE_CLASSES: Record<NonNullable<GlassModalProps["size"]>, string> = {
  sm: "max-w-sm",
  md: "max-w-md",
  lg: "max-w-lg",
  xl: "max-w-xl",
  "2xl": "max-w-2xl",
  "3xl": "max-w-3xl",
  "4xl": "max-w-4xl",
  "5xl": "max-w-5xl",
  "6xl": "max-w-6xl",
  "7xl": "max-w-[1360px]",
}

const HEIGHT_CLASSES: Record<NonNullable<GlassModalProps["height"]>, string> = {
  auto: "max-h-[90vh]",
  md: "h-[min(560px,86vh)] max-h-[90vh]",
  lg: "h-[min(660px,88vh)] max-h-[90vh]",
  xl: "h-[min(740px,88vh)] max-h-[90vh]",
}

const GlassModal = forwardRef<HTMLDivElement, GlassModalProps>(
  (
    {
      className,
      isOpen,
      onClose,
      title,
      subtitle,
      subHeader,
      footer,
      size = "md",
      height = "auto",
      closeOnBackdrop = false,
      closeOnEscape = false,
      children,
      ...props
    },
    ref
  ) => {
    useEffect(() => {
      if (!isOpen || !closeOnEscape) return
      const onKey = (e: KeyboardEvent) => {
        if (e.key === "Escape") onClose()
      }
      window.addEventListener("keydown", onKey)
      return () => window.removeEventListener("keydown", onKey)
    }, [isOpen, closeOnEscape, onClose])

    if (!isOpen) return null

    return (
      <div className="fixed inset-0 z-[90] flex items-center justify-center p-3 sm:p-5">
        <div
          className="absolute inset-0 bg-black/70 backdrop-blur-md"
          onClick={closeOnBackdrop ? onClose : undefined}
        />

        <div
          ref={ref}
          className={cn(
            "relative z-10 w-full flex flex-col rounded-2xl border border-[rgba(255,255,255,0.14)] shadow-2xl animate-scale-in overflow-hidden",
            "mc-surface-modal bg-[#121216]/95 backdrop-blur-xl",
            SIZE_CLASSES[size],
            HEIGHT_CLASSES[height],
            className
          )}
          {...props}
        >
          {title && (
            <div className="flex items-start justify-between gap-4 px-5 sm:px-6 py-4 border-b border-[rgba(255,255,255,0.08)] shrink-0">
              <div className="min-w-0">
                <h2 className="text-base sm:text-lg font-semibold text-white truncate">{title}</h2>
                {subtitle && (
                  <p className="text-[13px] text-[var(--text-tertiary)] mt-0.5 leading-relaxed">
                    {subtitle}
                  </p>
                )}
              </div>
              <button
                type="button"
                onClick={onClose}
                aria-label="关闭弹窗"
                className="p-1.5 rounded-lg text-[var(--text-tertiary)] hover:text-white hover:bg-white/10 active:scale-90 transition-all shrink-0 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
          )}

          {subHeader && (
            <div className="px-5 sm:px-6 py-3 border-b border-[rgba(255,255,255,0.07)] shrink-0">
              {subHeader}
            </div>
          )}

          <div className="flex-1 min-h-0 overflow-y-auto px-5 sm:px-6 py-4">{children}</div>

          {footer && (
            <div className="mc-surface-footer px-5 sm:px-6 py-3.5 border-t border-[rgba(255,255,255,0.08)] bg-black/20 shrink-0">
              {footer}
            </div>
          )}
        </div>
      </div>
    )
  }
)

GlassModal.displayName = "GlassModal"

export { GlassModal }
