"use client"

import * as SwitchPrimitive from "@radix-ui/react-switch"
import { cn } from "@/lib/utils"

interface GlassSwitchProps {
  checked: boolean
  onCheckedChange: (checked: boolean) => void
  label?: string
  description?: string
  disabled?: boolean
  compact?: boolean
  className?: string
}

export function GlassSwitch({
  checked,
  onCheckedChange,
  label,
  description,
  disabled = false,
  compact = false,
  className,
}: GlassSwitchProps) {
  const control = (
    <SwitchPrimitive.Root
      checked={checked}
      onCheckedChange={onCheckedChange}
      disabled={disabled}
      className={cn(
        "peer inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border border-white/15 p-0.5 transition-all",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[rgba(var(--theme-primary-rgb),0.6)]",
        "disabled:opacity-45 disabled:cursor-not-allowed",
        checked ? "bg-theme-gradient" : "mc-switch-off bg-white/15"
      )}
    >
      <SwitchPrimitive.Thumb
        className={cn(
          "pointer-events-none block h-4 w-4 rounded-full bg-white shadow-md transition-transform",
          checked ? "translate-x-5" : "translate-x-0.5"
        )}
      />
    </SwitchPrimitive.Root>
  )

  if (compact && !label && !description) {
    return <div className={cn("inline-flex items-center", className)}>{control}</div>
  }

  return (
    <label
      className={cn(
        "flex items-center justify-between gap-3 px-3.5 py-2.5 rounded-xl",
        "bg-[rgba(255,255,255,0.04)] border border-[rgba(255,255,255,var(--glass-border-opacity))]",
        "hover:bg-[rgba(255,255,255,0.07)] transition-colors",
        disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer",
        className
      )}
    >
      {(label || description) && (
        <div className="min-w-0">
          {label && <p className="text-sm font-medium text-white leading-tight">{label}</p>}
          {description && (
            <p className="text-xs text-[var(--text-muted)] mt-0.5 leading-snug">{description}</p>
          )}
        </div>
      )}
      {control}
    </label>
  )
}
