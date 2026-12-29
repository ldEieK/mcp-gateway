"use client"

import { type ReactNode, useEffect, useState } from "react"
import { Search, Filter, Plus } from "lucide-react"
import { GlassCard } from "@/components/glass/glass-card"
import { GlassInput } from "@/components/glass/glass-input"
import { GlassButton } from "@/components/glass/glass-button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"

export interface FilterGroup {
  label: string
  options: string[]
}

interface ActionBarProps {
  searchPlaceholder: string
  searchValue: string
  onSearchChange: (value: string) => void
  filterGroups: FilterGroup[]
  onFilterSelect?: (value: string) => void
  extraActions?: ReactNode
  addButtonLabel?: string
  onAddClick?: () => void
}

export function ActionBar({
  searchPlaceholder,
  searchValue,
  onSearchChange,
  filterGroups,
  onFilterSelect,
  extraActions,
  addButtonLabel,
  onAddClick,
}: ActionBarProps) {
  const [mounted, setMounted] = useState(false)

  useEffect(() => {
    setMounted(true)
  }, [])

  const filterBtn = (
    <button
      type="button"
      className="flex items-center gap-2 px-3 sm:px-4 py-2 rounded-lg glass-button text-[var(--text-secondary)] hover:text-white transition-colors flex-shrink-0"
    >
      <Filter className="w-4 h-4" />
      <span className="hidden sm:inline">筛选</span>
    </button>
  )

  return (
    <div>
      <GlassCard className="p-4">
        <div className="flex flex-col sm:flex-row gap-3 sm:gap-4 items-stretch sm:items-center justify-between">
          <div className="flex items-center gap-2.5 sm:gap-3 w-full sm:w-auto min-w-0">
            <div className="relative flex-1 sm:w-80 min-w-0">
              <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-[var(--text-muted)]" />
              <GlassInput
                placeholder={searchPlaceholder}
                className="pl-10"
                value={searchValue}
                onChange={(e) => onSearchChange(e.target.value)}
              />
            </div>
            {mounted ? (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>{filterBtn}</DropdownMenuTrigger>
                <DropdownMenuContent className="glass-dropdown border-[rgba(255,255,255,var(--glass-border-opacity))]">
                  {filterGroups.map((group, groupIndex) => (
                    <div key={groupIndex}>
                      {groupIndex > 0 && (
                        <DropdownMenuSeparator className="bg-[rgba(255,255,255,var(--ui-opacity-10))]" />
                      )}
                      <DropdownMenuLabel className="text-[var(--text-tertiary)]">
                        {group.label}
                      </DropdownMenuLabel>
                      <DropdownMenuSeparator className="bg-[rgba(255,255,255,var(--ui-opacity-10))]" />
                      {group.options.map((option) => (
                        <DropdownMenuItem
                          key={option}
                          className="text-[var(--text-secondary)] focus:bg-[rgba(255,255,255,var(--ui-opacity-10))] focus:text-white cursor-pointer"
                          onClick={() => onFilterSelect?.(option)}
                        >
                          {option}
                        </DropdownMenuItem>
                      ))}
                    </div>
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
            ) : (
              filterBtn
            )}
          </div>
          {(extraActions || (addButtonLabel && onAddClick)) && (
            <div className="flex items-center justify-end gap-2 shrink-0 flex-wrap">
              {extraActions}
              {addButtonLabel && onAddClick && (
                <GlassButton variant="primary" onClick={onAddClick} className="whitespace-nowrap">
                  <Plus className="w-4 h-4 shrink-0" />
                  {addButtonLabel}
                </GlassButton>
              )}
            </div>
          )}
        </div>
      </GlassCard>
    </div>
  )
}
