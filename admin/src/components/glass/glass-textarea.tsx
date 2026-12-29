"use client"

import { cn } from "@/lib/utils"
import { TextareaHTMLAttributes, forwardRef } from "react"

interface GlassTextareaProps extends TextareaHTMLAttributes<HTMLTextAreaElement> {
  mono?: boolean
}

const GlassTextarea = forwardRef<HTMLTextAreaElement, GlassTextareaProps>(
  ({ className, mono = false, ...props }, ref) => {
    return (
      <textarea
        ref={ref}
        className={cn(
          "w-full px-3.5 py-2.5 rounded-lg glass-input text-white placeholder:text-white/40 text-sm leading-relaxed",
          "resize-y [backdrop-filter:none] [-webkit-backdrop-filter:none]",
          "border border-[rgba(255,255,255,var(--glass-border-opacity))]",
          "focus:border-[rgba(var(--theme-primary-rgb),0.55)] focus:outline-none",
          mono && "font-mono text-xs leading-6",
          className
        )}
        {...props}
      />
    )
  }
)

GlassTextarea.displayName = "GlassTextarea"

export { GlassTextarea }
