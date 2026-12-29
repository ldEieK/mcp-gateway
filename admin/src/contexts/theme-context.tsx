"use client"

import { createContext, useContext, useEffect, useState, ReactNode } from "react"

export type ThemeMode = "dark" | "light"
export type ThemeColor =
  | "slate"
  | "orange"
  | "indigo"
  | "purple"
  | "emerald"
  | "rose"
  | "amber"
  | "blue"
export type ThemeFont = "inter" | "poppins" | "roboto" | "montserrat" | "space-grotesk"
export type GlassPreset = "off" | "subtle" | "normal" | "strong" | "custom"
export type ThemePresetId =
  | "obsidian"
  | "midnight"
  | "daylight"
  | "sakura"
  | "mint"
  | "aurora"

export interface BackgroundGradientConfig {
  enabled: boolean
  baseFrom: string
  baseTo: string
  angle: number
  glow1Color: string
  glow2Color: string
  glow1Opacity: number
  glow2Opacity: number
}

export interface ThemePreset {
  id: ThemePresetId
  name: string
  tag: string
  description: string
  mode: ThemeMode
  themeColor: ThemeColor
  glassPreset: Exclude<GlassPreset, "custom">
  background: BackgroundGradientConfig
  previewAccent: string
}

export interface GlassSettings {
  preset: GlassPreset
  opacity: number
  blur: number
  borderOpacity: number
  saturation: number
  hoverOpacityAdd: number
  hoverBorderAdd: number
}

export interface ThemePresetOverride {
  themeColor?: ThemeColor
  background?: Partial<BackgroundGradientConfig>
  glass?: GlassSettings
}

export interface UIOpacitySettings {
  opacity5: number
  opacity10: number
  opacity15: number
  opacity20: number
  opacity40: number
  opacity60: number
  opacity80: number
}

export interface TextColorSettings {
  primary: number
  secondary: number
  tertiary: number
  muted: number
}

export interface BGGradientSettings {
  opacity1: number
  opacity2: number
  opacity3: number
}

export interface ScrollbarSettings {
  track: number
  thumb: number
  thumbHover: number
}

export interface ChartColorSettings {
  gridOpacity: number
  axisOpacity: number
  textOpacity: number
}

export const GLASS_PRESETS: Record<
  Exclude<GlassPreset, "custom">,
  Omit<GlassSettings, "preset">
> = {
  off: {
    opacity: 0,
    blur: 0,
    borderOpacity: 0.1,
    saturation: 100,
    hoverOpacityAdd: 0.02,
    hoverBorderAdd: 0.05,
  },
  subtle: {
    opacity: 0.06,
    blur: 16,
    borderOpacity: 0.1,
    saturation: 150,
    hoverOpacityAdd: 0.02,
    hoverBorderAdd: 0.05,
  },
  normal: {
    opacity: 0.12,
    blur: 24,
    borderOpacity: 0.18,
    saturation: 180,
    hoverOpacityAdd: 0.02,
    hoverBorderAdd: 0.05,
  },
  strong: {
    opacity: 0.18,
    blur: 32,
    borderOpacity: 0.25,
    saturation: 200,
    hoverOpacityAdd: 0.02,
    hoverBorderAdd: 0.05,
  },
}

export const THEME_PRESETS: ThemePreset[] = [
  {
    id: "obsidian",
    name: "深邃暖橘",
    tag: "经典暗色",
    description: "沉稳炭黑渐变配暖橘微光，默认高质感暗色体验",
    mode: "dark",
    themeColor: "orange",
    glassPreset: "subtle",
    background: {
      enabled: true,
      baseFrom: "#090a0d",
      baseTo: "#18120e",
      angle: 135,
      glow1Color: "#d99869",
      glow2Color: "#7c5238",
      glow1Opacity: 0.14,
      glow2Opacity: 0.1,
    },
    previewAccent: "#d99869",
  },
  {
    id: "midnight",
    name: "通透星夜",
    tag: "亮暗通透",
    description: "清亮柔和的深蓝星幕渐变，强磨砂层次清晰",
    mode: "dark",
    themeColor: "blue",
    glassPreset: "normal",
    background: {
      enabled: true,
      baseFrom: "#0e172a",
      baseTo: "#1d2c4a",
      angle: 145,
      glow1Color: "#64a4f0",
      glow2Color: "#6366f1",
      glow1Opacity: 0.18,
      glow2Opacity: 0.14,
    },
    previewAccent: "#64a4f0",
  },
  {
    id: "daylight",
    name: "清晨明亮",
    tag: "浅色明亮",
    description: "通透晴空浅蓝渐变画布，悬浮深墨清晰不融合",
    mode: "light",
    themeColor: "blue",
    glassPreset: "normal",
    background: {
      enabled: true,
      baseFrom: "#f4f8ff",
      baseTo: "#e3edfc",
      angle: 135,
      glow1Color: "#60a5fa",
      glow2Color: "#a5b4fc",
      glow1Opacity: 0.22,
      glow2Opacity: 0.16,
    },
    previewAccent: "#3b82f6",
  },
  {
    id: "sakura",
    name: "蜜桃可爱",
    tag: "可爱粉嫩",
    description: "奶油樱花粉与蜜桃柔光渐变，轻柔可爱的马卡龙质感",
    mode: "light",
    themeColor: "rose",
    glassPreset: "normal",
    background: {
      enabled: true,
      baseFrom: "#fff5f8",
      baseTo: "#fde2ec",
      angle: 135,
      glow1Color: "#f472b6",
      glow2Color: "#fbbf24",
      glow1Opacity: 0.2,
      glow2Opacity: 0.14,
    },
    previewAccent: "#ec6f94",
  },
  {
    id: "mint",
    name: "薄荷森系",
    tag: "清新浅色",
    description: "薄荷乳白与森系青翠渐变，清爽通透护眼",
    mode: "light",
    themeColor: "emerald",
    glassPreset: "normal",
    background: {
      enabled: true,
      baseFrom: "#f1fbf7",
      baseTo: "#d9f3e7",
      angle: 135,
      glow1Color: "#34d399",
      glow2Color: "#38bdf8",
      glow1Opacity: 0.2,
      glow2Opacity: 0.14,
    },
    previewAccent: "#2ea880",
  },
  {
    id: "aurora",
    name: "极光紫魅",
    tag: "暗紫琉璃",
    description: "深邃极光靛紫渐变配薰衣草与天青双光晕",
    mode: "dark",
    themeColor: "purple",
    glassPreset: "strong",
    background: {
      enabled: true,
      baseFrom: "#100e20",
      baseTo: "#24193d",
      angle: 140,
      glow1Color: "#a855f7",
      glow2Color: "#38bdf8",
      glow1Opacity: 0.22,
      glow2Opacity: 0.14,
    },
    previewAccent: "#b58cf0",
  },
]

export const GRADIENT_SWATCHES_LIGHT: {
  name: string
  baseFrom: string
  baseTo: string
  glow1Color: string
  glow2Color: string
}[] = [
  { name: "晴空微蓝", baseFrom: "#f4f8ff", baseTo: "#e3edfc", glow1Color: "#60a5fa", glow2Color: "#a5b4fc" },
  { name: "蜜桃奶油", baseFrom: "#fff5f8", baseTo: "#fde2ec", glow1Color: "#f472b6", glow2Color: "#fbbf24" },
  { name: "薄荷清风", baseFrom: "#f1fbf7", baseTo: "#d9f3e7", glow1Color: "#34d399", glow2Color: "#38bdf8" },
  { name: "暖阳杏白", baseFrom: "#fffaf2", baseTo: "#f8ebd6", glow1Color: "#f59e0b", glow2Color: "#fb7185" },
  { name: "薰衣草雾", baseFrom: "#f7f5ff", baseTo: "#e9e3fd", glow1Color: "#a78bfa", glow2Color: "#60a5fa" },
  { name: "极简云灰", baseFrom: "#f8fafc", baseTo: "#e8edf5", glow1Color: "#94a3b8", glow2Color: "#60a5fa" },
]

export const GRADIENT_SWATCHES_DARK: {
  name: string
  baseFrom: string
  baseTo: string
  glow1Color: string
  glow2Color: string
}[] = [
  { name: "炭黑暖橘", baseFrom: "#090a0d", baseTo: "#18120e", glow1Color: "#d99869", glow2Color: "#7c5238" },
  { name: "星夜深蓝", baseFrom: "#0e172a", baseTo: "#1d2c4a", glow1Color: "#64a4f0", glow2Color: "#6366f1" },
  { name: "极光紫魅", baseFrom: "#100e20", baseTo: "#24193d", glow1Color: "#a855f7", glow2Color: "#38bdf8" },
  { name: "深林翡翠", baseFrom: "#081412", baseTo: "#112824", glow1Color: "#10b981", glow2Color: "#06b6d4" },
  { name: "绯红暗夜", baseFrom: "#140b10", baseTo: "#27141f", glow1Color: "#f43f5e", glow2Color: "#f59e0b" },
  { name: "石墨纯暗", baseFrom: "#0a0a0c", baseTo: "#16181e", glow1Color: "#94a3b8", glow2Color: "#64748b" },
]

export function hexToRgbString(hex: string): string {
  const clean = (hex || "").replace("#", "").trim()
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16)
    const g = parseInt(clean[1] + clean[1], 16)
    const b = parseInt(clean[2] + clean[2], 16)
    if (!Number.isNaN(r) && !Number.isNaN(g) && !Number.isNaN(b)) return `${r}, ${g}, ${b}`
  }
  if (clean.length === 6) {
    const r = parseInt(clean.slice(0, 2), 16)
    const g = parseInt(clean.slice(2, 4), 16)
    const b = parseInt(clean.slice(4, 6), 16)
    if (!Number.isNaN(r) && !Number.isNaN(g) && !Number.isNaN(b)) return `${r}, ${g}, ${b}`
  }
  return "148, 162, 180"
}

export function buildBackgroundImageCss(bg: BackgroundGradientConfig): string {
  if (!bg.enabled) return "none"
  const g1 = hexToRgbString(bg.glow1Color)
  const g2 = hexToRgbString(bg.glow2Color)
  const o1 = Math.max(0, Math.min(0.6, bg.glow1Opacity))
  const o2 = Math.max(0, Math.min(0.6, bg.glow2Opacity))
  const angle = Number.isFinite(bg.angle) ? Math.round(bg.angle) : 135
  return [
    `radial-gradient(ellipse 75% 70% at 15% 18%, rgba(${g1}, ${o1}) 0%, transparent 58%)`,
    `radial-gradient(ellipse 68% 65% at 85% 84%, rgba(${g2}, ${o2}) 0%, transparent 58%)`,
    `linear-gradient(${angle}deg, ${bg.baseFrom} 0%, ${bg.baseTo} 100%)`,
  ].join(", ")
}

const DEFAULT_UI_OPACITY: UIOpacitySettings = {
  opacity5: 0.05,
  opacity10: 0.1,
  opacity15: 0.15,
  opacity20: 0.2,
  opacity40: 0.4,
  opacity60: 0.6,
  opacity80: 0.8,
}

const DEFAULT_TEXT_COLORS: TextColorSettings = {
  primary: 1.0,
  secondary: 0.8,
  tertiary: 0.6,
  muted: 0.4,
}

const DEFAULT_BG_GRADIENT: BGGradientSettings = {
  opacity1: 0.12,
  opacity2: 0.1,
  opacity3: 0.04,
}

const DEFAULT_SCROLLBAR: ScrollbarSettings = {
  track: 0.05,
  thumb: 0.15,
  thumbHover: 0.25,
}

const DEFAULT_CHART_COLORS: ChartColorSettings = {
  gridOpacity: 0.05,
  axisOpacity: 0.1,
  textOpacity: 0.5,
}

interface ThemeColors {
  primary: string
  primaryRgb: string
  gradientFrom: string
  gradientTo: string
  lightText: string
  name: string
  chartColors: {
    primary: string
    secondary: string
    tertiary: string
  }
}

interface FontConfig {
  name: string
  fontFamily: string
  googleFont: string
}

const themeColorMap: Record<ThemeColor, ThemeColors> = {
  slate: {
    primary: "215 25% 63%",
    primaryRgb: "148, 162, 180",
    gradientFrom: "#94a2b4",
    gradientTo: "#7a8a9e",
    lightText: "#475569",
    name: "Slate",
    chartColors: { primary: "#64748b", secondary: "#8b7fa8", tertiary: "#648b80" },
  },
  orange: {
    primary: "25 70% 63%",
    primaryRgb: "217, 152, 105",
    gradientFrom: "#d99869",
    gradientTo: "#c78555",
    lightText: "#c2591a",
    name: "Peach",
    chartColors: { primary: "#d98245", secondary: "#c79b68", tertiary: "#b87a8c" },
  },
  indigo: {
    primary: "239 50% 68%",
    primaryRgb: "130, 134, 212",
    gradientFrom: "#868ad4",
    gradientTo: "#6f73c4",
    lightText: "#4f46e5",
    name: "Lavender",
    chartColors: { primary: "#6366f1", secondary: "#a87cc2", tertiary: "#649ab8" },
  },
  purple: {
    primary: "270 55% 68%",
    primaryRgb: "181, 140, 240",
    gradientFrom: "#b58cf0",
    gradientTo: "#966de0",
    lightText: "#7c3aed",
    name: "Lilac",
    chartColors: { primary: "#9333ea", secondary: "#c87fa5", tertiary: "#6492c8" },
  },
  emerald: {
    primary: "160 55% 48%",
    primaryRgb: "46, 168, 128",
    gradientFrom: "#38bd91",
    gradientTo: "#249c74",
    lightText: "#047857",
    name: "Mint",
    chartColors: { primary: "#10b981", secondary: "#38bdf8", tertiary: "#8b5cf6" },
  },
  rose: {
    primary: "342 76% 68%",
    primaryRgb: "236, 111, 148",
    gradientFrom: "#f27fa4",
    gradientTo: "#df5c85",
    lightText: "#be185d",
    name: "Sakura",
    chartColors: { primary: "#ec4899", secondary: "#f59e0b", tertiary: "#a855f7" },
  },
  amber: {
    primary: "45 55% 63%",
    primaryRgb: "198, 165, 95",
    gradientFrom: "#d4ab58",
    gradientTo: "#ba9142",
    lightText: "#b45309",
    name: "Sand",
    chartColors: { primary: "#d97706", secondary: "#a18a64", tertiary: "#649eb8" },
  },
  blue: {
    primary: "212 76% 58%",
    primaryRgb: "66, 138, 232",
    gradientFrom: "#569bf2",
    gradientTo: "#3a7bd5",
    lightText: "#1d4ed8",
    name: "Sky",
    chartColors: { primary: "#3b82f6", secondary: "#6366f1", tertiary: "#ec4899" },
  },
}

const fontMap: Record<ThemeFont, FontConfig> = {
  inter: {
    name: "Inter",
    fontFamily: "'Inter', sans-serif",
    googleFont: "Inter:wght@300;400;500;600;700",
  },
  poppins: {
    name: "Poppins",
    fontFamily: "'Poppins', sans-serif",
    googleFont: "Poppins:wght@300;400;500;600;700",
  },
  roboto: {
    name: "Roboto",
    fontFamily: "'Roboto', sans-serif",
    googleFont: "Roboto:wght@300;400;500;700",
  },
  montserrat: {
    name: "Montserrat",
    fontFamily: "'Montserrat', sans-serif",
    googleFont: "Montserrat:wght@300;400;500;600;700",
  },
  "space-grotesk": {
    name: "Space Grotesk",
    fontFamily: "'Space Grotesk', sans-serif",
    googleFont: "Space+Grotesk:wght@300;400;500;600;700",
  },
}

const OVERRIDES_KEY = "theme-overrides-v1"

function getPresetById(id: string | null | undefined): ThemePreset {
  return THEME_PRESETS.find((p) => p.id === id) || THEME_PRESETS[0]
}

function resolvePresetState(preset: ThemePreset, override?: ThemePresetOverride) {
  const themeColor: ThemeColor =
    override?.themeColor && themeColorMap[override.themeColor]
      ? override.themeColor
      : preset.themeColor
  const background: BackgroundGradientConfig = {
    ...preset.background,
    ...(override?.background || {}),
  }
  const glass: GlassSettings = override?.glass
    ? {
        ...GLASS_PRESETS[preset.glassPreset],
        ...override.glass,
        preset: override.glass.preset || preset.glassPreset,
      }
    : {
        preset: preset.glassPreset,
        ...GLASS_PRESETS[preset.glassPreset],
      }
  return { themeColor, background, glass }
}

interface ThemeContextType {
  themeMode: ThemeMode
  setThemeMode: (mode: ThemeMode) => void
  activePreset: ThemePresetId
  activePresetMeta: ThemePreset
  applyPreset: (presetId: ThemePresetId) => void
  availablePresets: ThemePreset[]
  isCurrentThemeCustomized: boolean
  isPresetCustomized: (presetId: ThemePresetId) => boolean
  getPresetBackground: (presetId: ThemePresetId) => BackgroundGradientConfig
  resetCurrentTheme: () => void
  resetAllThemes: () => void
  backgroundGradient: BackgroundGradientConfig
  updateBackgroundGradient: (patch: Partial<BackgroundGradientConfig>) => void
  themeColor: ThemeColor
  setThemeColor: (color: ThemeColor) => void
  colors: ThemeColors
  availableColors: { key: ThemeColor; colors: ThemeColors }[]
  themeFont: ThemeFont
  setThemeFont: (font: ThemeFont) => void
  fontConfig: FontConfig
  availableFonts: { key: ThemeFont; config: FontConfig }[]
  backgroundColor: string
  setBackgroundColor: (color: string) => void
  glassSettings: GlassSettings
  setGlassPreset: (preset: GlassPreset) => void
  setGlassCustomValue: (key: keyof Omit<GlassSettings, "preset">, value: number) => void
  resetGlassToPreset: (preset: Exclude<GlassPreset, "custom">) => void
  uiOpacity: UIOpacitySettings
  setUIOpacity: (key: keyof UIOpacitySettings, value: number) => void
  resetUIOpacity: () => void
  textColors: TextColorSettings
  setTextColor: (key: keyof TextColorSettings, value: number) => void
  resetTextColors: () => void
  bgGradient: BGGradientSettings
  setBgGradient: (key: keyof BGGradientSettings, value: number) => void
  resetBgGradient: () => void
  scrollbar: ScrollbarSettings
  setScrollbar: (key: keyof ScrollbarSettings, value: number) => void
  resetScrollbar: () => void
  chartColors: ChartColorSettings
  setChartColor: (key: keyof ChartColorSettings, value: number) => void
  resetChartColors: () => void
}

const ThemeContext = createContext<ThemeContextType | undefined>(undefined)

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [activePreset, setActivePreset] = useState<ThemePresetId>("obsidian")
  const [overrides, setOverrides] = useState<Partial<Record<ThemePresetId, ThemePresetOverride>>>({})
  const [themeFont, setThemeFontState] = useState<ThemeFont>("inter")
  const [uiOpacity, setUIOpacityState] = useState<UIOpacitySettings>(DEFAULT_UI_OPACITY)
  const [textColors, setTextColorsState] = useState<TextColorSettings>(DEFAULT_TEXT_COLORS)
  const [bgGradient, setBgGradientState] = useState<BGGradientSettings>(DEFAULT_BG_GRADIENT)
  const [scrollbar, setScrollbarState] = useState<ScrollbarSettings>(DEFAULT_SCROLLBAR)
  const [chartColors, setChartColorsState] = useState<ChartColorSettings>(DEFAULT_CHART_COLORS)
  const [mounted, setMounted] = useState(false)

  useEffect(() => {
    setMounted(true)
    const savedPresetRaw = localStorage.getItem("theme-preset")
    const validPreset = THEME_PRESETS.find((p) => p.id === savedPresetRaw)?.id || "obsidian"
    setActivePreset(validPreset)

    const savedOverridesRaw = localStorage.getItem(OVERRIDES_KEY)
    if (savedOverridesRaw) {
      try {
        const parsed = JSON.parse(savedOverridesRaw)
        if (parsed && typeof parsed === "object") {
          setOverrides(parsed)
        }
      } catch {
        // ignore invalid json
      }
    }

    const savedFont = localStorage.getItem("theme-font") as ThemeFont | null
    if (savedFont && fontMap[savedFont]) {
      setThemeFontState(savedFont)
    }
    const savedUIOpacity = localStorage.getItem("theme-ui-opacity")
    if (savedUIOpacity) {
      try {
        setUIOpacityState(JSON.parse(savedUIOpacity))
      } catch {
        // ignore
      }
    }
    const savedTextColors = localStorage.getItem("theme-text-colors")
    if (savedTextColors) {
      try {
        setTextColorsState(JSON.parse(savedTextColors))
      } catch {
        // ignore
      }
    }
    const savedBgGradient = localStorage.getItem("theme-bg-gradient")
    if (savedBgGradient) {
      try {
        setBgGradientState(JSON.parse(savedBgGradient))
      } catch {
        // ignore
      }
    }
    const savedScrollbar = localStorage.getItem("theme-scrollbar")
    if (savedScrollbar) {
      try {
        setScrollbarState(JSON.parse(savedScrollbar))
      } catch {
        // ignore
      }
    }
    const savedChartColors = localStorage.getItem("theme-chart-colors")
    if (savedChartColors) {
      try {
        setChartColorsState(JSON.parse(savedChartColors))
      } catch {
        // ignore
      }
    }
  }, [])

  const activePresetMeta = getPresetById(activePreset)
  const currentOverride = overrides[activePreset]
  const resolved = resolvePresetState(activePresetMeta, currentOverride)
  const themeMode: ThemeMode = activePresetMeta.mode
  const themeColor: ThemeColor = resolved.themeColor
  const backgroundGradient: BackgroundGradientConfig = resolved.background
  const glassSettings: GlassSettings = resolved.glass
  const backgroundColor = backgroundGradient.baseFrom
  const colors = themeColorMap[themeColor]

  // Persist overrides map
  useEffect(() => {
    if (!mounted) return
    try {
      localStorage.setItem(OVERRIDES_KEY, JSON.stringify(overrides))
    } catch {
      // ignore
    }
  }, [overrides, mounted])

  // Apply theme mode, preset, colors, and configurable background gradient
  useEffect(() => {
    if (!mounted) return
    const root = document.documentElement
    root.dataset.themeMode = themeMode
    root.dataset.themePreset = activePreset
    root.style.colorScheme = themeMode

    root.style.setProperty("--theme-primary", colors.primary)
    root.style.setProperty("--theme-primary-rgb", colors.primaryRgb)
    root.style.setProperty("--theme-gradient-from", colors.gradientFrom)
    root.style.setProperty("--theme-gradient-to", colors.gradientTo)
    root.style.setProperty(
      "--theme-text-color",
      themeMode === "light" ? colors.lightText : colors.gradientFrom
    )

    root.style.setProperty("--theme-bg-color", backgroundGradient.baseFrom)
    root.style.setProperty("--theme-bg-image", buildBackgroundImageCss(backgroundGradient))

    if (themeMode === "light") {
      root.style.setProperty("--text-primary", "rgba(15, 23, 42, 0.96)")
      root.style.setProperty("--text-secondary", "rgba(30, 41, 59, 0.88)")
      root.style.setProperty("--text-tertiary", "rgba(51, 65, 85, 0.78)")
      root.style.setProperty("--text-muted", "rgba(71, 85, 105, 0.72)")
      root.style.setProperty("--surface-hover", "rgba(15, 23, 42, 0.06)")
      root.style.setProperty("--surface-hover-strong", "rgba(15, 23, 42, 0.11)")
      root.style.setProperty("--surface-border-hover", "rgba(15, 23, 42, 0.18)")
    } else {
      root.style.setProperty("--text-primary", `rgba(255, 255, 255, ${textColors.primary})`)
      root.style.setProperty("--text-secondary", `rgba(255, 255, 255, ${textColors.secondary})`)
      root.style.setProperty("--text-tertiary", `rgba(255, 255, 255, ${textColors.tertiary})`)
      root.style.setProperty("--text-muted", `rgba(255, 255, 255, ${textColors.muted})`)
      root.style.setProperty("--surface-hover", "rgba(255, 255, 255, 0.08)")
      root.style.setProperty("--surface-hover-strong", "rgba(255, 255, 255, 0.14)")
      root.style.setProperty("--surface-border-hover", "rgba(255, 255, 255, 0.22)")
    }

    root.style.setProperty("--glass-opacity", glassSettings.opacity.toString())
    root.style.setProperty("--glass-blur", `${glassSettings.blur}px`)
    root.style.setProperty("--glass-border-opacity", glassSettings.borderOpacity.toString())
    root.style.setProperty("--glass-saturation", `${glassSettings.saturation}%`)
    root.style.setProperty("--glass-hover-opacity-add", glassSettings.hoverOpacityAdd.toString())
    root.style.setProperty("--glass-hover-border-add", glassSettings.hoverBorderAdd.toString())

    // 同步快照供 ThemeScript 首屏渲染前零闪烁恢复
    localStorage.setItem("theme-mode", themeMode)
    localStorage.setItem("theme-preset", activePreset)
    localStorage.setItem("theme-color", themeColor)
    localStorage.setItem("theme-bg-color", backgroundGradient.baseFrom)
    localStorage.setItem("theme-bg-config", JSON.stringify(backgroundGradient))
    localStorage.setItem("theme-glass", JSON.stringify(glassSettings))
    localStorage.setItem("theme-text-colors", JSON.stringify(textColors))
  }, [activePreset, themeMode, themeColor, colors, backgroundGradient, glassSettings, textColors, mounted])

  useEffect(() => {
    if (!mounted) return
    const font = fontMap[themeFont]
    const root = document.documentElement
    if (themeFont !== "inter") {
      const linkId = "google-font-link"
      let link = document.getElementById(linkId) as HTMLLinkElement
      if (!link) {
        link = document.createElement("link")
        link.id = linkId
        link.rel = "stylesheet"
        document.head.appendChild(link)
      }
      link.href = `https://fonts.googleapis.com/css2?family=${font.googleFont}&display=swap`
    }
    root.style.setProperty("--font-family", font.fontFamily)
    document.body.style.fontFamily = font.fontFamily
    localStorage.setItem("theme-font", themeFont)
  }, [themeFont, mounted])

  useEffect(() => {
    if (!mounted) return
    const root = document.documentElement
    root.style.setProperty("--ui-opacity-5", uiOpacity.opacity5.toString())
    root.style.setProperty("--ui-opacity-10", uiOpacity.opacity10.toString())
    root.style.setProperty("--ui-opacity-15", uiOpacity.opacity15.toString())
    root.style.setProperty("--ui-opacity-20", uiOpacity.opacity20.toString())
    root.style.setProperty("--ui-opacity-40", uiOpacity.opacity40.toString())
    root.style.setProperty("--ui-opacity-60", uiOpacity.opacity60.toString())
    root.style.setProperty("--ui-opacity-80", uiOpacity.opacity80.toString())
    localStorage.setItem("theme-ui-opacity", JSON.stringify(uiOpacity))
  }, [uiOpacity, mounted])

  useEffect(() => {
    if (!mounted) return
    const root = document.documentElement
    root.style.setProperty("--bg-gradient-opacity-1", bgGradient.opacity1.toString())
    root.style.setProperty("--bg-gradient-opacity-2", bgGradient.opacity2.toString())
    root.style.setProperty("--bg-gradient-opacity-3", bgGradient.opacity3.toString())
    localStorage.setItem("theme-bg-gradient", JSON.stringify(bgGradient))
  }, [bgGradient, mounted])

  useEffect(() => {
    if (!mounted) return
    const root = document.documentElement
    root.style.setProperty("--scrollbar-track", scrollbar.track.toString())
    root.style.setProperty("--scrollbar-thumb", scrollbar.thumb.toString())
    root.style.setProperty("--scrollbar-thumb-hover", scrollbar.thumbHover.toString())
    localStorage.setItem("theme-scrollbar", JSON.stringify(scrollbar))
  }, [scrollbar, mounted])

  useEffect(() => {
    if (!mounted) return
    const root = document.documentElement
    root.style.setProperty("--chart-grid-opacity", chartColors.gridOpacity.toString())
    root.style.setProperty("--chart-axis-opacity", chartColors.axisOpacity.toString())
    root.style.setProperty("--chart-text-opacity", chartColors.textOpacity.toString())
    localStorage.setItem("theme-chart-colors", JSON.stringify(chartColors))
  }, [chartColors, mounted])

  const patchCurrentOverride = (
    updater: (prev: ThemePresetOverride) => ThemePresetOverride
  ) => {
    setOverrides((prev) => ({
      ...prev,
      [activePreset]: updater(prev[activePreset] || {}),
    }))
  }

  const applyPreset = (presetId: ThemePresetId) => {
    setActivePreset(presetId)
  }

  const setThemeMode = (mode: ThemeMode) => {
    const target = THEME_PRESETS.find((p) => p.mode === mode)
    if (target) setActivePreset(target.id)
  }

  const updateBackgroundGradient = (patch: Partial<BackgroundGradientConfig>) => {
    patchCurrentOverride((prev) => ({
      ...prev,
      background: {
        ...activePresetMeta.background,
        ...(prev.background || {}),
        ...patch,
      },
    }))
  }

  const setThemeColor = (color: ThemeColor) => {
    patchCurrentOverride((prev) => ({
      ...prev,
      themeColor: color,
    }))
  }

  const setBackgroundColor = (color: string) => {
    updateBackgroundGradient({ baseFrom: color })
  }

  const setGlassPreset = (preset: GlassPreset) => {
    patchCurrentOverride((prev) => ({
      ...prev,
      glass:
        preset === "custom"
          ? { ...glassSettings, preset: "custom" }
          : { preset, ...GLASS_PRESETS[preset] },
    }))
  }

  const setGlassCustomValue = (key: keyof Omit<GlassSettings, "preset">, value: number) => {
    patchCurrentOverride((prev) => ({
      ...prev,
      glass: {
        ...glassSettings,
        preset: "custom",
        [key]: value,
      },
    }))
  }

  const resetGlassToPreset = (preset: Exclude<GlassPreset, "custom">) => {
    setGlassPreset(preset)
  }

  const resetCurrentTheme = () => {
    setOverrides((prev) => {
      const next = { ...prev }
      delete next[activePreset]
      return next
    })
  }

  const resetAllThemes = () => {
    setOverrides({})
    setActivePreset("obsidian")
    setThemeFontState("inter")
    setUIOpacityState(DEFAULT_UI_OPACITY)
    setTextColorsState(DEFAULT_TEXT_COLORS)
    setBgGradientState(DEFAULT_BG_GRADIENT)
    setScrollbarState(DEFAULT_SCROLLBAR)
    setChartColorsState(DEFAULT_CHART_COLORS)
  }

  const isPresetCustomized = (presetId: ThemePresetId) => {
    const ov = overrides[presetId]
    return Boolean(ov && (ov.themeColor || ov.background || ov.glass))
  }

  const getPresetBackground = (presetId: ThemePresetId): BackgroundGradientConfig => {
    const preset = getPresetById(presetId)
    return {
      ...preset.background,
      ...(overrides[presetId]?.background || {}),
    }
  }

  const setThemeFont = (font: ThemeFont) => setThemeFontState(font)
  const setUIOpacity = (key: keyof UIOpacitySettings, value: number) =>
    setUIOpacityState((prev) => ({ ...prev, [key]: value }))
  const resetUIOpacity = () => setUIOpacityState(DEFAULT_UI_OPACITY)
  const setTextColor = (key: keyof TextColorSettings, value: number) =>
    setTextColorsState((prev) => ({ ...prev, [key]: value }))
  const resetTextColors = () => setTextColorsState(DEFAULT_TEXT_COLORS)
  const setBgGradient = (key: keyof BGGradientSettings, value: number) =>
    setBgGradientState((prev) => ({ ...prev, [key]: value }))
  const resetBgGradient = () => setBgGradientState(DEFAULT_BG_GRADIENT)
  const setScrollbar = (key: keyof ScrollbarSettings, value: number) =>
    setScrollbarState((prev) => ({ ...prev, [key]: value }))
  const resetScrollbar = () => setScrollbarState(DEFAULT_SCROLLBAR)
  const setChartColor = (key: keyof ChartColorSettings, value: number) =>
    setChartColorsState((prev) => ({ ...prev, [key]: value }))
  const resetChartColors = () => setChartColorsState(DEFAULT_CHART_COLORS)

  const availableColors = Object.entries(themeColorMap).map(([key, c]) => ({
    key: key as ThemeColor,
    colors: c,
  }))

  const availableFonts = Object.entries(fontMap).map(([key, config]) => ({
    key: key as ThemeFont,
    config,
  }))

  return (
    <ThemeContext.Provider
      value={{
        themeMode,
        setThemeMode,
        activePreset,
        activePresetMeta,
        applyPreset,
        availablePresets: THEME_PRESETS,
        isCurrentThemeCustomized: isPresetCustomized(activePreset),
        isPresetCustomized,
        getPresetBackground,
        resetCurrentTheme,
        resetAllThemes,
        backgroundGradient,
        updateBackgroundGradient,
        themeColor,
        setThemeColor,
        colors,
        availableColors,
        themeFont,
        setThemeFont,
        fontConfig: fontMap[themeFont],
        availableFonts,
        backgroundColor,
        setBackgroundColor,
        glassSettings,
        setGlassPreset,
        setGlassCustomValue,
        resetGlassToPreset,
        uiOpacity,
        setUIOpacity,
        resetUIOpacity,
        textColors,
        setTextColor,
        resetTextColors,
        bgGradient,
        setBgGradient,
        resetBgGradient,
        scrollbar,
        setScrollbar,
        resetScrollbar,
        chartColors,
        setChartColor,
        resetChartColors,
      }}
    >
      {children}
    </ThemeContext.Provider>
  )
}

export function useTheme() {
  const context = useContext(ThemeContext)
  if (context === undefined) {
    throw new Error("useTheme must be used within a ThemeProvider")
  }
  return context
}
