"use client"

import { ReactNode } from "react"
import { AnimatedStats, StatItem } from "./animated-stats"
import { ActionBar, FilterGroup } from "./action-bar"

interface PageLayoutProps {
  stats: StatItem[]
  searchPlaceholder: string
  searchValue: string
  onSearchChange: (value: string) => void
  filterGroups: FilterGroup[]
  selectedFilter?: string
  onFilterSelect?: (value: string) => void
  extraActions?: ReactNode
  addButtonLabel?: string
  onAddClick?: () => void
  children: ReactNode
}

export function PageLayout({
  stats,
  searchPlaceholder,
  searchValue,
  onSearchChange,
  filterGroups,
  selectedFilter,
  onFilterSelect,
  extraActions,
  addButtonLabel,
  onAddClick,
  children,
}: PageLayoutProps) {
  return (
    <div className="space-y-4 sm:space-y-6">
      <AnimatedStats stats={stats} />
      <ActionBar
        searchPlaceholder={searchPlaceholder}
        searchValue={searchValue}
        onSearchChange={onSearchChange}
        filterGroups={filterGroups}
        selectedFilter={selectedFilter}
        onFilterSelect={onFilterSelect}
        extraActions={extraActions}
        addButtonLabel={addButtonLabel}
        onAddClick={onAddClick}
      />
      <div>{children}</div>
    </div>
  )
}
