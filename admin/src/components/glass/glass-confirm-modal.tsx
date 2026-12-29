"use client"

import { AlertTriangle } from "lucide-react"
import { GlassModal } from "./glass-modal"
import { GlassButton } from "./glass-button"

interface GlassConfirmModalProps {
  isOpen: boolean
  onClose: () => void
  onConfirm: () => void | Promise<void>
  title: string
  description: string
  confirmLabel?: string
  loading?: boolean
}

export function GlassConfirmModal({
  isOpen,
  onClose,
  onConfirm,
  title,
  description,
  confirmLabel = "确认删除",
  loading = false,
}: GlassConfirmModalProps) {
  return (
    <GlassModal
      isOpen={isOpen}
      onClose={onClose}
      title={title}
      size="sm"
      footer={
        <div className="flex justify-end gap-2.5">
          <GlassButton variant="ghost" size="sm" onClick={onClose} disabled={loading}>
            取消
          </GlassButton>
          <GlassButton variant="danger" size="sm" onClick={onConfirm} disabled={loading}>
            {loading ? "处理中..." : confirmLabel}
          </GlassButton>
        </div>
      }
    >
      <div className="flex items-start gap-3">
        <div className="w-9 h-9 rounded-xl bg-red-500/15 border border-red-500/30 flex items-center justify-center shrink-0 mt-0.5">
          <AlertTriangle className="w-4 h-4 text-red-400" />
        </div>
        <p className="text-sm text-[var(--text-secondary)] leading-relaxed">{description}</p>
      </div>
    </GlassModal>
  )
}
