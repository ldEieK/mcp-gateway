# MCP Gateway & Agent Skills Center

可自托管、可跨环境迁移的 **MCP 聚合网关**与 **Agent Skills 开放技能中心**。后端基于 **Rust (Tokio + Axum + SQLite)** 构建，前端管理台基于提供的 **Next.js 16 + React 19 + Tailwind CSS** 毛玻璃模板纯净重构，技能脚本运行环境限定并深度支持 **Python 3**。

## 核心特性

1. **多协议状态机 MCP 聚合入口 (`/mcp` & `/sse`)**
   - 原生并列支持市面主流 5 套 MCP 协议修订版（`2026-07-28`、`2025-11-25`、`2025-06-18`、`2025-03-26`、`2024-11-05`），按客户端 `initialize` 握手动态一对一协商协议版本、绑定真实服务端会话（`Mcp-Session-Id`），并按协商出的协议严格隔离响应结构、批处理策略与扩展方法。
   - 同时支持 **Streamable HTTP** (`POST/GET/DELETE /mcp`) 与 **Classic HTTP+SSE** (`GET /sse` + `POST /mcp/messages?sessionId=...`) 双传输形态。
   - 下游后端支持 `http`（Streamable HTTP）、`sse`（HTTP+SSE）与本地 `stdio` 三种传输，默认 `auto` 自动完成下游协议版本握手与会话缓存复用。
   - 自动按 `{backend_id}_{original_tool_name}` 生成稳定命名空间前缀，管理接口 (`/api/admin/*`) 与 MCP 协议入口严格分离。
2. **Agent Skills 开放规范技能中心**
   - 遵循 [Agent Skills Specification](https://agentskills.io/specification)，保留原始 `SKILL.md`、`scripts/`、`references/`、`assets/` 目录结构。
   - 支持 **本地文件夹（含多技能目录批量识别）**、**单文件 `SKILL.md` / `.zip` 归档（含路径穿越与符号链接拦截）** 及 **GitHub 仓库（指定分支 / Tag / Commit / 子目录，支持上游变更 Diff 对比更新）** 三类导入方式。
   - 对外提供 `/.well-known/agent-skills/index.json` 与 `/api/public/skills` 技能发现索引及标准技能包 `.zip` 下载，支持 `public` / `authorized` / `private` 三级发布权限，绝不泄露管理元数据或仓库凭证。
3. **Python 3 技能依赖分析与受控运行环境**
   - 导入时通过零执行 `ast.parse` 语法树扫描 + `requirements.txt` / `pyproject.toml` 解析，自动区分 **标准库**、**已满足依赖**、**缺失依赖**、**版本冲突** 与 **动态导入局限提示**；无脚本的纯文档技能绝不创建虚拟环境。
   - 采用 **默认共享基础环境 (`shared`) + 冲突按需独立虚拟环境 (`isolated`)** 策略；依赖安装过程以持久化后台任务实时流式展示 `pip` 输出，失败任务绝不标记为成功，独立环境失败自动清理残余目录。
   - 技能导入与浏览绝不自动执行脚本；显式脚本运行入口实施规范化目录边界校验、环境变量密钥剥离、超时终止与输出字节上限。
4. **纯 HTTP 友好、分权认证与迁移备份**
   - 支持内网或反代后纯 HTTP 启动，同时在界面清晰提示公网明文传输风险与 Nginx TLS 反代配置；实施 Origin 校验与 DNS Rebinding 防护。
   - 客户端 API Token 采用 SHA-256 哈希落库，支持 `mcp:call`、`skills:read`、`admin:*` 分域授权；工具调用与审计日志自动对敏感字段脱敏。
   - 支持全量 / 仅配置 / 仅技能库导出为含 `manifest.json` 与 SHA-256 摘要的迁移 `.zip` 包（默认剔除明文密钥与不可跨平台虚拟环境二进制），恢复前提供冲突与重绑密钥预检清单。

## 快速启动

### 1. 启动 Rust 网关后端 (`127.0.0.1:8080`)

```bash
cd server && cargo run
```

### 2. 启动 Next.js 管理台 (`127.0.0.1:3000`)

```bash
cd admin && npm install && npm run admin:dev
```

## 目录结构

- `server/` — Rust 网关后端源码（协议层 `api/mcp.rs`、技能分发层 `api/skills_public.rs`、管理 API `api/admin.rs`、核心服务 `service/`、SQLite 存储与迁移 `storage/`）
- `admin/` — Next.js 16 毛玻璃管理控制台（仪表盘、MCP 后端、工具总览、技能中心、Python 环境、持久化任务中心、访问控制、系统设置与备份迁移）
- `examples/skills/text-toolkit/` — 符合 Agent Skills 开放规范的内置示例技能包
- `docs/mcp_gateway_project_plan.md` — 产品与研发规划基线文档
