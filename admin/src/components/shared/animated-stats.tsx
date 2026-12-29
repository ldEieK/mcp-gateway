"use client"

import { LucideIcon, ArrowUpRight } from "lucide-react"
import { GlassCard } from "@/components/glass/glass-card"
import { Button } from "@/components/ui/button"

export interface StatItem {
  icon: LucideIcon
  label?: string
  title?: string
  subtitle?: string
  value: string | number
  subStats?: { label: string; value: string | number }[]
}

interface AnimatedStatsProps {
  stats: StatItem[]
}

export function AnimatedStats({ stats }: AnimatedStatsProps) {
  return (
    <div className="grid grid-cols-2 md:grid-cols-4 gap-3 sm:gap-4 lg:gap-6 mt-6">
      {stats.map((stat, index) => {
        const Icon = stat.icon
        const heading = stat.label ?? stat.title ?? ""
        return (
          <div key={index}>
            <GlassCard className="relative overflow-hidden group h-full p-4 sm:p-5">
              <Button
                variant="glass-circle"
                size="icon-sm"
                className="absolute top-3 right-3 sm:top-4 sm:right-4 text-[var(--text-tertiary)] hover:text-white transition-all duration-200 group-hover:scale-110"
              >
                <ArrowUpRight className="w-3.5 h-3.5" />
              </Button>

              <div className="flex items-center gap-2 sm:gap-2.5 mb-2 pr-8">
                <div className="w-7 h-7 sm:w-8 sm:h-8 lg:w-9 lg:h-9 rounded-full glass flex items-center justify-center shrink-0">
                  <Icon className="w-3.5 h-3.5 sm:w-4 sm:h-4 text-theme" />
                </div>
                <p className="text-[var(--text-tertiary)] text-[11px] sm:text-xs lg:text-sm truncate">
                  {heading}
                </p>
              </div>

              <p className="text-xl sm:text-2xl lg:text-3xl font-bold text-white mb-2 ml-0.5 tabular-nums truncate">
                {stat.value}
              </p>

              {stat.subtitle && (
                <p className="text-xs text-[var(--text-muted)] truncate ml-0.5">{stat.subtitle}</p>
              )}

              {stat.subStats && (
                <div className="flex gap-3 sm:gap-4 lg:gap-6 pt-2 sm:pt-3 mt-2 border-t border-[rgba(255,255,255,var(--glass-border-opacity))]">
                  {stat.subStats.map((subStat, subIndex) => (
                    <div key={subIndex}>
                      <p className="text-[var(--text-muted)] text-[10px] lg:text-[11px] mb-0.5">
                        {subStat.label}
                      </p>
                      <p className="text-white font-semibold text-xs sm:text-sm lg:text-base">
                        {subStat.value}
                      </p>
                    </div>
                  ))}
                </div>
              )}
            </GlassCard>
          </div>
        )
      })}
    </div>
  )
}
