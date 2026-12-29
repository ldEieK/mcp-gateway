"use client"

import { type ReactNode, useEffect, useState } from "react"
import { Search, Filter, Plus, ChevronDown, Check } from "lucide-react"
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
import { cn } from "@/lib/utils"

export interface FilterGroup {
  label: string
  options: string[]
}

interface ActionBarProps {
  searchPlaceholder: string
  searchValue: string
  onSearchChange: (value: string) => void
  filterGroups: FilterGroup[]
  selectedFilter?: string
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
  selectedFilter,
  onFilterSelect,
  extraActions,
  addButtonLabel,
  onAddClick,
}: ActionBarProps) {
  const [mounted, setMounted] = useState(false)
  const defaultOption = filterGroups[0]?.options[0] || "筛选"
  const [internalSelected, setInternalSelected] = useState<string>(defaultOption)

  useEffect(() => {
    setMounted(true)
  }, [])

  const activeValue = selectedFilter ?? internalSelected

  const handleSelect = (option: string) => {
    setInternalSelected(option)
    onFilterSelect?.(option)
  }

  const filterTrigger = (
    <button
      type="button"
      className={cn(
        "h-10 px-3.5 rounded-lg glass-input text-sm text-white",
        "border border-[rgba(255,255,255,var(--glass-border-opacity))]",
        "hover:border-[rgba(var(--theme-primary-rgb),0.45)] focus:outline-none focus:ring-1 focus:ring-[rgba(var(--theme-primary-rgb),0.55)]",
        "inline-flex items-center justify-between gap-2.5 min-w-[132px] max-w-[200px] transition-colors flex-shrink-0"
      )}
    >
      <span className="inline-flex items-center gap-2 min-w-0">
        <Filter className="w-3.5 h-3.5 text-theme shrink-0" />
        <span className="truncate">{activeValue || "筛选"}</span>
      </span>
      <ChevronDown className="w-4 h-4 opacity-60 shrink-0" />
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
            {filterGroups.length > 0 &&
              (mounted ? (
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>{filterTrigger}</DropdownMenuTrigger>
                  <DropdownMenuContent
                    align="start"
                    sideOffset={6}
                    className="glass-dropdown border border-[rgba(255,255,255,0.14)] shadow-2xl rounded-xl p-1 min-w-[180px]"
                  >
                    {filterGroups.map((group, groupIndex) => (
                      <div key={groupIndex}>
                        {groupIndex > 0 && (
                          <DropdownMenuSeparator className="my-1 bg-[rgba(255,255,255,0.08)]" />
                        )}
                        <DropdownMenuLabel className="px-3 py-1.5 text-[11px] font-medium text-[var(--text-muted)] tracking-wide">
                          {group.label}
                        </DropdownMenuLabel>
                        {group.options.map((option) => {
                          const isSelected = activeValue === option
                          return (
                            <DropdownMenuItem
                              key={option}
                              className={cn(
                                "rounded-lg py-2 pl-3 pr-2.5 text-sm cursor-pointer flex items-center justify-between gap-2 transition-colors",
                                isSelected
                                  ? "bg-[rgba(var(--theme-primary-rgb),0.16)] text-white font-medium"
                                  : "text-[var(--text-secondary)]",
                                "focus:bg-[rgba(var(--theme-primary-rgb),0.18)] focus:text-white"
                              )}
                              onClick={() => handleSelect(option)}
                            >
                              <span className="truncate">{option}</span>
                              {isSelected && <Check className="w-3.5 h-3.5 text-theme shrink-0" />}
                            </DropdownMenuItem>
                          )
                        })}
                      </div>
                    ))}
                  </DropdownMenuContent>
                </DropdownMenu>
              ) : (
                filterTrigger
              ))}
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
