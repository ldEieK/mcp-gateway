"use client"

import { useState, useEffect } from "react"
import { PieChart, Pie, Cell, ResponsiveContainer, Tooltip, Label } from "recharts"
import { useTheme } from "@/contexts/theme-context"

function useIsMobile(breakpoint = 768) {
  const [isMobile, setIsMobile] = useState(false)

  useEffect(() => {
    const checkMobile = () => setIsMobile(window.innerWidth < breakpoint)
    checkMobile()
    window.addEventListener("resize", checkMobile)
    return () => window.removeEventListener("resize", checkMobile)
  }, [breakpoint])

  return isMobile
}

interface DataPoint {
  name: string
  value: number
  color?: string
}

interface DonutChartProps {
  data: DataPoint[]
  innerRadius?: number
  outerRadius?: number
  centerLabel?: string
  centerValue?: string
  valueSuffix?: string
}

const CustomTooltip = ({
  active,
  payload,
  valueSuffix = "",
}: {
  active?: boolean
  payload?: { name: string; value: number }[]
  valueSuffix?: string
}) => {
  if (active && payload && payload.length) {
    return (
      <div className="glass-dropdown px-3 py-2 rounded-xl border border-white/[0.12] shadow-xl">
        <p className="text-white font-medium text-xs">{payload[0].name}</p>
        <p className="text-[var(--text-tertiary)] text-xs font-mono mt-0.5">
          {payload[0].value}
          {valueSuffix}
        </p>
      </div>
    )
  }
  return null
}

export function DonutChart({
  data,
  innerRadius = 54,
  outerRadius = 78,
  centerLabel,
  centerValue = "0",
  valueSuffix = "",
}: DonutChartProps) {
  const { colors, themeMode } = useTheme()
  const isMobile = useIsMobile()
  const chartPalette = [
    colors.chartColors.primary,
    colors.chartColors.secondary,
    colors.chartColors.tertiary,
    colors.gradientTo,
    colors.chartColors.primary + "cc",
    colors.chartColors.secondary + "cc",
  ]

  const responsiveInnerRadius = isMobile ? Math.min(innerRadius, 45) : innerRadius
  const responsiveOuterRadius = isMobile ? Math.min(outerRadius, 68) : outerRadius
  const primaryTextFill = themeMode === "light" ? "#151c2c" : "#ffffff"
  const subTextFill = themeMode === "light" ? "rgba(21,28,44,0.58)" : "rgba(255,255,255,0.55)"

  return (
    <ResponsiveContainer width="100%" height="100%">
      <PieChart>
        <Pie
          data={data}
          cx="50%"
          cy="50%"
          innerRadius={responsiveInnerRadius}
          outerRadius={responsiveOuterRadius}
          paddingAngle={data.length > 1 ? (isMobile ? 2 : 3) : 0}
          dataKey="value"
          animationDuration={700}
          animationEasing="ease-out"
          stroke={themeMode === "light" ? "rgba(255,255,255,0.85)" : "rgba(0,0,0,0.35)"}
          strokeWidth={1}
        >
          {data.map((entry, index) => (
            <Cell
              key={`cell-${index}`}
              fill={entry.color || chartPalette[index % chartPalette.length]}
            />
          ))}
          <Label
            content={({ viewBox }) => {
              const vb = viewBox as { cx?: number; cy?: number } | undefined
              const cx = vb?.cx ?? 0
              const cy = vb?.cy ?? 0
              return (
                <g>
                  <text
                    x={cx}
                    y={centerLabel ? cy - 5 : cy + 6}
                    textAnchor="middle"
                    dominantBaseline="central"
                    fill={primaryTextFill}
                    style={{
                      fontSize: isMobile ? "19px" : "23px",
                      fontWeight: 700,
                    }}
                  >
                    {centerValue}
                  </text>
                  {centerLabel && (
                    <text
                      x={cx}
                      y={cy + 15}
                      textAnchor="middle"
                      dominantBaseline="central"
                      fill={subTextFill}
                      style={{
                        fontSize: "11px",
                        fontWeight: 500,
                      }}
                    >
                      {centerLabel}
                    </text>
                  )}
                </g>
              )
            }}
          />
        </Pie>
        <Tooltip content={<CustomTooltip valueSuffix={valueSuffix} />} cursor={false} />
      </PieChart>
    </ResponsiveContainer>
  )
}
