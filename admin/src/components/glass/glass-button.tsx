"use client"

import { cn } from "@/lib/utils"
import { ButtonHTMLAttributes, forwardRef } from "react"

interface GlassButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: "default" | "primary" | "danger" | "ghost"
  size?: "sm" | "md" | "lg"
}

const GlassButton = forwardRef<HTMLButtonElement, GlassButtonProps>(
  ({ className, variant = "default", size = "md", children, ...props }, ref) => {
    return (
      <button
        ref={ref}
        className={cn(
          "rounded-lg font-medium transition-all duration-150 flex items-center justify-center gap-2 cursor-pointer select-none",
          "active:scale-[0.97] active:brightness-95",
          "disabled:opacity-45 disabled:pointer-events-none",
          variant === "default" && "glass-button text-[var(--text-primary)]",
          variant === "primary" && "btn-primary",
          variant === "danger" &&
            "btn-danger bg-red-500/90 hover:bg-red-600 text-white border border-red-400/40",
          variant === "ghost" &&
            "bg-transparent hover:bg-[var(--surface-hover)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)]",
          size === "sm" && "px-3 py-1.5 text-sm",
          size === "md" && "px-4 py-2 text-sm",
          size === "lg" && "px-6 py-3 text-base",
          className
        )}
        {...props}
      >
        {children}
      </button>
    )
  }
)

GlassButton.displayName = "GlassButton"

export { GlassButton }
