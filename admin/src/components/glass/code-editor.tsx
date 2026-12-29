"use client"

import { cn } from "@/lib/utils"
import { Check, Copy, Download, Maximize2, Minimize2 } from "lucide-react"
import { KeyboardEvent, useRef, useState } from "react"

interface CodeEditorProps {
  value: string
  onChange: (value: string) => void
  language?: "python" | "json"
  placeholder?: string
  minHeight?: string
  filename?: string
  className?: string
}

export function CodeEditor({
  value,
  onChange,
  language = "python",
  placeholder,
  minHeight = "320px",
  filename,
  className,
}: CodeEditorProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null)
  const gutterRef = useRef<HTMLDivElement>(null)
  const [expanded, setExpanded] = useState(false)
  const [copied, setCopied] = useState(false)

  const lines = value.split("\n")
  const lineCount = Math.max(lines.length, 1)

  const syncScroll = () => {
    if (textareaRef.current && gutterRef.current) {
      gutterRef.current.scrollTop = textareaRef.current.scrollTop
    }
  }

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    const el = e.currentTarget
    const start = el.selectionStart
    const end = el.selectionEnd

    if (e.key === "Tab") {
      e.preventDefault()
      if (e.shiftKey) {
        const lineStart = value.lastIndexOf("\n", start - 1) + 1
        if (value.slice(lineStart, lineStart + 4) === "    ") {
          const next = value.slice(0, lineStart) + value.slice(lineStart + 4)
          onChange(next)
          requestAnimationFrame(() => {
            el.selectionStart = Math.max(lineStart, start - 4)
            el.selectionEnd = Math.max(lineStart, end - 4)
          })
        }
      } else {
        const next = value.slice(0, start) + "    " + value.slice(end)
        onChange(next)
        requestAnimationFrame(() => {
          el.selectionStart = start + 4
          el.selectionEnd = start + 4
        })
      }
      return
    }

    if (e.key === "Enter") {
      const lineStart = value.lastIndexOf("\n", start - 1) + 1
      const currentLine = value.slice(lineStart, start)
      const indentMatch = currentLine.match(/^(\s*)/)
      let indent = indentMatch ? indentMatch[1] : ""
      if (language === "python" && currentLine.trimEnd().endsWith(":")) {
        indent += "    "
      }
      if (indent.length > 0) {
        e.preventDefault()
        const next = value.slice(0, start) + "\n" + indent + value.slice(end)
        onChange(next)
        requestAnimationFrame(() => {
          const pos = start + 1 + indent.length
          el.selectionStart = pos
          el.selectionEnd = pos
        })
      }
    }
  }

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(value)
      setCopied(true)
      setTimeout(() => setCopied(false), 1600)
    } catch {
      // ignore
    }
  }

  const handleDownload = () => {
    const blob = new Blob([value], { type: "text/plain;charset=utf-8" })
    const url = URL.createObjectURL(blob)
    const a = document.createElement("a")
    a.href = url
    a.download = filename || (language === "python" ? "script.py" : "config.json")
    a.click()
    URL.revokeObjectURL(url)
  }

  return (
    <div
      className={cn(
        "mc-code-surface rounded-xl overflow-hidden border border-[rgba(255,255,255,0.12)] bg-[#0b0d12]",
        className
      )}
    >
      <div className="flex items-center justify-between px-3 py-2 bg-white/[0.03] border-b border-white/[0.07] text-xs">
        <div className="flex items-center gap-2 text-[var(--text-muted)] font-mono">
          <span className="px-1.5 py-0.5 rounded bg-white/10 text-[10px] uppercase text-white/80">
            {language === "python" ? "Python 3.13" : "JSON"}
          </span>
          {filename && <span className="text-white/70">{filename}</span>}
          <span>· {lineCount} 行 · {value.length} 字符</span>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={handleCopy}
            className="px-2 py-1 rounded hover:bg-white/10 text-[var(--text-tertiary)] hover:text-white flex items-center gap-1 transition-colors"
            title="复制源码"
          >
            {copied ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Copy className="w-3.5 h-3.5" />}
            <span>{copied ? "已复制" : "复制"}</span>
          </button>
          <button
            type="button"
            onClick={handleDownload}
            className="px-2 py-1 rounded hover:bg-white/10 text-[var(--text-tertiary)] hover:text-white flex items-center gap-1 transition-colors"
            title="下载文件"
          >
            <Download className="w-3.5 h-3.5" />
            <span>导出</span>
          </button>
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            className="p-1 rounded hover:bg-white/10 text-[var(--text-tertiary)] hover:text-white transition-colors"
            title={expanded ? "还原高度" : "展开高度"}
          >
            {expanded ? <Minimize2 className="w-3.5 h-3.5" /> : <Maximize2 className="w-3.5 h-3.5" />}
          </button>
        </div>
      </div>

      <div
        className="relative flex font-mono text-xs leading-6"
        style={{ height: expanded ? "520px" : minHeight }}
      >
        <div
          ref={gutterRef}
          aria-hidden="true"
          className="w-11 shrink-0 py-3 pr-2.5 text-right select-none overflow-hidden bg-white/[0.02] border-r border-white/[0.06] text-white/30 tabular-nums"
        >
          {Array.from({ length: lineCount }).map((_, idx) => (
            <div key={idx}>{idx + 1}</div>
          ))}
        </div>

        <textarea
          ref={textareaRef}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onScroll={syncScroll}
          onKeyDown={handleKeyDown}
          spellCheck={false}
          placeholder={placeholder}
          className="flex-1 h-full w-full resize-none bg-transparent py-3 px-3.5 text-emerald-100 placeholder:text-white/25 focus:outline-none whitespace-pre overflow-auto"
        />
      </div>
    </div>
  )
}

interface CodeViewerProps {
  code: string
  language?: "python" | "json" | "text"
  filename?: string
  maxHeight?: string
  className?: string
}

export function CodeViewer({
  code,
  language = "python",
  filename,
  maxHeight = "400px",
  className,
}: CodeViewerProps) {
  const [copied, setCopied] = useState(false)
  const lines = (code || "").split("\n")

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(code)
      setCopied(true)
      setTimeout(() => setCopied(false), 1600)
    } catch {
      // ignore
    }
  }

  const handleDownload = () => {
    const blob = new Blob([code], { type: "text/plain;charset=utf-8" })
    const url = URL.createObjectURL(blob)
    const a = document.createElement("a")
    a.href = url
    a.download = filename || (language === "python" ? "script.py" : "data.json")
    a.click()
    URL.revokeObjectURL(url)
  }

  return (
    <div
      className={cn(
        "mc-code-surface rounded-xl overflow-hidden border border-[rgba(255,255,255,0.1)] bg-[#0b0d12]",
        className
      )}
    >
      <div className="flex items-center justify-between px-3 py-2 bg-white/[0.03] border-b border-white/[0.07] text-xs">
        <div className="flex items-center gap-2 text-[var(--text-muted)] font-mono">
          <span className="px-1.5 py-0.5 rounded bg-white/10 text-[10px] uppercase text-white/80">
            {language}
          </span>
          {filename && <span className="text-white/80">{filename}</span>}
          <span>· {lines.length} 行</span>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={handleCopy}
            className="px-2 py-1 rounded hover:bg-white/10 text-[var(--text-tertiary)] hover:text-white flex items-center gap-1 transition-colors"
          >
            {copied ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Copy className="w-3.5 h-3.5" />}
            <span>{copied ? "已复制" : "复制"}</span>
          </button>
          {filename && (
            <button
              type="button"
              onClick={handleDownload}
              className="px-2 py-1 rounded hover:bg-white/10 text-[var(--text-tertiary)] hover:text-white flex items-center gap-1 transition-colors"
            >
              <Download className="w-3.5 h-3.5" />
              <span>下载</span>
            </button>
          )}
        </div>
      </div>

      <div className="overflow-auto font-mono text-xs leading-6 py-2.5" style={{ maxHeight }}>
        {lines.map((line, idx) => (
          <div key={idx} className="flex px-3 hover:bg-white/[0.03]">
            <span className="w-9 shrink-0 pr-3 text-right select-none text-white/25 tabular-nums">
              {idx + 1}
            </span>
            <span className="text-emerald-100 whitespace-pre">{line || " "}</span>
          </div>
        ))}
      </div>
    </div>
  )
}
