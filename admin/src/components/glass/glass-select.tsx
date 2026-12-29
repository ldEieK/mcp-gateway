"use client"

import { useEffect, useState } from "react"
import { cn } from "@/lib/utils"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { ChevronDown, Inbox } from "lucide-react"

export interface GlassSelectOption {
  value: string
  label: string
  description?: string
}

interface GlassSelectProps {
  value: string
  onValueChange: (value: string) => void
  options: GlassSelectOption[]
  placeholder?: string
  emptyText?: string
  disabled?: boolean
  className?: string
}

export function GlassSelect({
  value,
  onValueChange,
  options,
  placeholder = "请选择...",
  emptyText = "暂无可选项，请先新增对应条目",
  disabled = false,
  className,
}: GlassSelectProps) {
  const [mounted, setMounted] = useState(false)

  useEffect(() => {
    setMounted(true)
  }, [])

  const hasOptions = options.length > 0
  const selectedOpt = hasOptions ? options.find((o) => o.value === value) : undefined
  const normalizedValue = selectedOpt ? value : undefined

  const triggerClass = cn(
    "w-full h-10 px-3.5 rounded-lg glass-input text-white text-sm",
    "border border-[rgba(255,255,255,var(--glass-border-opacity))]",
    "focus:ring-1 focus:ring-[rgba(var(--theme-primary-rgb),0.55)] focus:border-[rgba(var(--theme-primary-rgb),0.55)]",
    "data-[placeholder]:text-[var(--text-muted)]",
    !hasOptions && "opacity-75",
    className
  )

  if (!mounted) {
    return (
      <button
        type="button"
        disabled={disabled}
        className={cn(
          "flex items-center justify-between whitespace-nowrap",
          triggerClass,
          !selectedOpt && "text-[var(--text-muted)]"
        )}
      >
        <span className="truncate">
          {selectedOpt ? selectedOpt.label : hasOptions ? placeholder : emptyText}
        </span>
        <ChevronDown className="h-4 w-4 opacity-50 shrink-0" />
      </button>
    )
  }

  return (
    <Select value={normalizedValue} onValueChange={onValueChange} disabled={disabled}>
      <SelectTrigger className={triggerClass}>
        <SelectValue placeholder={hasOptions ? placeholder : emptyText} />
      </SelectTrigger>
      <SelectContent
        className="glass-dropdown border border-[rgba(255,255,255,0.14)] shadow-2xl rounded-xl p-1"
        position="popper"
        sideOffset={4}
      >
        {hasOptions ? (
          options.map((opt) => (
            <SelectItem
              key={opt.value}
              value={opt.value}
              description={opt.description}
              className="rounded-lg py-2 pl-3 pr-8 text-sm text-[var(--text-secondary)] focus:bg-[rgba(var(--theme-primary-rgb),0.16)] focus:text-white cursor-pointer"
            >
              {opt.label}
            </SelectItem>
          ))
        ) : (
          <div className="px-4 py-5 flex flex-col items-center justify-center gap-1.5 text-center select-none">
            <Inbox className="w-5 h-5 text-[var(--text-muted)]" />
            <span className="text-xs text-[var(--text-muted)]">{emptyText}</span>
          </div>
        )}
      </SelectContent>
    </Select>
  )
}
