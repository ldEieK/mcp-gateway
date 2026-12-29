"use client"

import { cn } from "@/lib/utils"
import { Loader2 } from "lucide-react"
import { ReactNode } from "react"

export interface Column<T> {
  key: string
  header: string
  render?: (item: T, index: number) => ReactNode
  className?: string
}

interface DataTableProps<T> {
  columns: Column<T>[]
  data: T[]
  onRowClick?: (item: T) => void
  emptyText?: string
  loading?: boolean
  loadingText?: string
  fixedLayout?: boolean
}

export function DataTable<T extends { id: number | string }>({
  columns,
  data,
  onRowClick,
  emptyText = "暂无数据",
  loading = false,
  loadingText = "正在同步列表数据...",
  fixedLayout = true,
}: DataTableProps<T>) {
  const actionsColumn = columns.find((c) => c.key === "actions")
  const dataColumns = columns.filter((c) => c.key !== "actions")

  const loadingOverlay = loading ? (
    <div
      role="status"
      aria-live="polite"
      className="absolute inset-0 z-20 rounded-xl bg-black/25 backdrop-blur-[1.5px] flex items-center justify-center pointer-events-auto transition-opacity duration-150"
    >
      <div className="mc-surface-modal px-5 py-3 rounded-2xl bg-[#11131a]/92 border border-white/15 shadow-2xl flex items-center gap-3">
        <div className="w-7 h-7 rounded-full bg-[rgba(var(--theme-primary-rgb),0.16)] border border-[rgba(var(--theme-primary-rgb),0.34)] flex items-center justify-center shrink-0">
          <Loader2 className="w-4 h-4 text-theme animate-spin" />
        </div>
        <span className="text-xs sm:text-sm font-medium text-white whitespace-nowrap">
          {loadingText}
        </span>
      </div>
    </div>
  ) : null

  if (data.length === 0) {
    return (
      <div className="relative glass-table rounded-xl h-[204px] px-5 flex items-center justify-center text-center overflow-hidden">
        <span
          className={cn(
            "text-sm text-[var(--text-muted)] max-w-lg leading-relaxed transition-opacity duration-150",
            loading && "opacity-30"
          )}
        >
          {emptyText}
        </span>
        {loadingOverlay}
      </div>
    )
  }

  return (
    <div className="relative">
      {loadingOverlay}

      <div className="hidden md:block glass-table rounded-xl overflow-x-auto">
        <table className={cn("w-full", fixedLayout ? "table-fixed" : "table-auto")}>
          <thead>
            <tr>
              {columns.map((column, index) => (
                <th
                  key={column.key}
                  className={cn(
                    "text-left px-3.5 sm:px-4 py-3 text-xs font-medium text-[var(--text-tertiary)] whitespace-nowrap align-middle",
                    index === 0 && !column.className && "w-[26%]",
                    column.key === "actions" && !column.className && "w-[160px] text-right",
                    column.className
                  )}
                >
                  {column.header}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {data.map((item, rowIndex) => (
              <tr
                key={item.id}
                onClick={() => onRowClick?.(item)}
                className={cn(
                  "border-t border-[rgba(255,255,255,var(--glass-border-opacity))] transition-colors",
                  onRowClick && "cursor-pointer hover:bg-[rgba(255,255,255,var(--ui-opacity-5))]"
                )}
              >
                {columns.map((column) => (
                  <td
                    key={column.key}
                    onClick={column.key === "actions" ? (e) => e.stopPropagation() : undefined}
                    className={cn(
                      "px-3.5 sm:px-4 py-3 text-xs sm:text-sm text-[var(--text-secondary)] align-middle truncate",
                      column.key === "actions" && "text-right overflow-visible",
                      column.className
                    )}
                  >
                    {column.render
                      ? column.render(item, rowIndex)
                      : ((item as Record<string, unknown>)[column.key] as ReactNode)}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="md:hidden space-y-3">
        {data.map((item, rowIndex) => (
          <div
            key={item.id}
            onClick={() => onRowClick?.(item)}
            className={cn("glass-card p-4", onRowClick && "cursor-pointer")}
          >
            <div className="min-w-0 mb-3">
              {dataColumns[0]?.render
                ? dataColumns[0].render(item, rowIndex)
                : ((item as Record<string, unknown>)[dataColumns[0]?.key] as ReactNode)}
            </div>

            {dataColumns.length > 1 && (
              <div className="grid grid-cols-2 gap-2.5">
                {dataColumns.slice(1).map((column) => (
                  <div key={column.key} className="min-w-0">
                    <span className="text-[var(--text-muted)] text-[10px] block mb-1">
                      {column.header}
                    </span>
                    <div className="text-xs break-words">
                      {column.render
                        ? column.render(item, rowIndex)
                        : ((item as Record<string, unknown>)[column.key] as ReactNode)}
                    </div>
                  </div>
                ))}
              </div>
            )}

            {actionsColumn?.render && (
              <div
                onClick={(e) => e.stopPropagation()}
                className="mt-3 pt-2.5 border-t border-[rgba(255,255,255,var(--glass-border-opacity))] flex items-center justify-end"
              >
                {actionsColumn.render(item, rowIndex)}
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  )
}
