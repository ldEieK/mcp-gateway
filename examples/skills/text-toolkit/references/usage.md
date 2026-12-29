# Text Toolkit 参数与输出说明

- 脚本路径：`scripts/word_stats.py`
- 依赖范围：仅使用 Python 3 标准库（`argparse`, `collections`, `json`, `re`）。
- 输出格式：UTF-8 JSON，包含 `char_count`、`line_count`、`token_estimate`、`heading_count` 与 `top_terms`。
