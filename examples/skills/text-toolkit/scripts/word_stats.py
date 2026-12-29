#!/usr/bin/env python3
"""Deterministic text & Markdown statistics helper for the text-toolkit Agent Skill."""

import argparse
import collections
import json
import re


def analyze_text(text: str) -> dict:
    lines = text.splitlines()
    words = re.findall(r"[A-Za-z0-9_]+|[\u4e00-\u9fff]", text)
    headings = [ln.strip() for ln in lines if ln.lstrip().startswith("#")]
    freq = collections.Counter(w.lower() for w in words if len(w.strip()) > 1).most_common(10)
    return {
        "char_count": len(text),
        "line_count": len(lines),
        "token_estimate": len(words),
        "heading_count": len(headings),
        "top_terms": [{"term": k, "count": v} for k, v in freq],
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Analyze text statistics")
    parser.add_argument("--text", default="", help="Inline text to analyze")
    args = parser.parse_args()
    content = args.text or "MCP Gateway & Agent Skills Center sample text.\n# Heading\nRust + Python 3."
    print(json.dumps(analyze_text(content), ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
