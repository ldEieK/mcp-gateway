"use client"

import { cn } from "@/lib/utils"
import { ArrowUpRight, type LucideIcon } from "lucide-react"
import { isValidElement, type ReactNode } from "react"
import { GlassCard } from "@/components/glass/glass-card"

export interface StatRowItem {
  title?: string
  label?: string
  value: string | number
  change?: string
  subtitle?: string
  changeType?: "positive" | "negative"
  icon: LucideIcon | ReactNode
  subStats?: { label: string; value: string | number }[]
}

interface StatsRowProps {
  stats: StatRowItem[]
  className?: string
}

export function StatsRow({ stats, className }: StatsRowProps) {
  return (
    <div className={cn("grid grid-cols-2 lg:grid-cols-4 gap-3 sm:gap-4 lg:gap-6", className)}>
      {stats.map((stat, index) => {
        const heading = stat.title ?? stat.label ?? ""
        const footText = stat.change ?? stat.subtitle
        const IconComp =
          typeof stat.icon === "function" ||
          (typeof stat.icon === "object" && stat.icon !== null && !isValidElement(stat.icon))
            ? (stat.icon as LucideIcon)
            : null

        return (
          <GlassCard key={index} className="relative overflow-hidden group p-4 sm:p-5">
            <div className="absolute top-3 right-3 sm:top-4 sm:right-4 w-7 h-7 sm:w-8 sm:h-8 rounded-full glass-button flex items-center justify-center pointer-events-none">
              <ArrowUpRight className="w-3.5 h-3.5 text-[var(--text-tertiary)] group-hover:text-white transition-colors" />
            </div>

            <div className="flex items-center gap-2 sm:gap-2.5 mb-2.5 pr-8">
              <div className="w-8 h-8 sm:w-9 sm:h-9 rounded-full glass flex items-center justify-center shrink-0">
                {IconComp ? (
                  <IconComp className="w-4 h-4 text-theme" />
                ) : (
                  (stat.icon as ReactNode)
                )}
              </div>
              <p className="text-[var(--text-tertiary)] text-xs sm:text-sm truncate">{heading}</p>
            </div>

            <p className="text-2xl sm:text-3xl font-bold text-white mb-2.5 tabular-nums truncate">
              {stat.value}
            </p>

            {footText && (
              <p
                className={cn(
                  "text-xs truncate",
                  stat.changeType === "negative"
                    ? "text-amber-300"
                    : "text-[var(--text-muted)]"
                )}
              >
                {footText}
              </p>
            )}

            {stat.subStats && (
              <div className="flex gap-4 sm:gap-6 pt-2.5 sm:pt-3 mt-2 border-t border-[rgba(255,255,255,var(--glass-border-opacity))]">
                {stat.subStats.map((subStat, subIndex) => (
                  <div key={subIndex} className="min-w-0">
                    <p className="text-[var(--text-muted)] text-[10px] sm:text-[11px] mb-0.5 truncate">
                      {subStat.label}
                    </p>
                    <p className="text-white font-semibold text-xs sm:text-sm tabular-nums truncate">
                      {subStat.value}
                    </p>
                  </div>
                ))}
              </div>
            )}
          </GlassCard>
        )
      })}
    </div>
  )
}
