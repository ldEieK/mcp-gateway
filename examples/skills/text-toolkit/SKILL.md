---
name: text-toolkit
description: "标准 Agent Skills 示例技能包：提供结构化文本字数、词频与 Markdown 摘要统计辅助脚本与规范说明。"
license: MIT
compatibility: "Python >= 3.9"
---

# Text Toolkit Skill

当需要统计长文本或 Markdown 文档的字数、行数、标题层级与高频词时使用本技能。

## 步骤

1. 查阅 `references/usage.md` 了解输出 JSON 结构。
2. 如需精确统计，可在受控运行环境中调用 `scripts/word_stats.py --text "..."`。
