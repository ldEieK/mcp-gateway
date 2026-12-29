"use client"

import { useEffect } from "react"

const EXTENSION_ATTRS = [
  "cz-shortcut-listen",
  "data-gr-ext-installed",
  "data-new-gr-c-s-check-loaded",
  "vsc-initialized",
]

export function HydrationFix() {
  useEffect(() => {
    const body = document.body
    if (!body) return
    for (const attr of EXTENSION_ATTRS) {
      body.removeAttribute(attr)
    }
  }, [])

  return null
}
