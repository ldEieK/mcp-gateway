# MCP Gateway & Agent Skills Center — 项目研发与 UI 交互规范 (Project Prompt)

本文件为 `mcp-gateway` 仓库的项目级 AI 研发提示词与架构约束规范，修改前后端代码时必须严格遵循。

## 1. 核心架构与下游提示词无损透传规范
- **工具与提示命名空间**：下游 MCP 后端（`http` / `sse` / `stdio`）的工具与附带 Prompt 模板统一按 `{backend_id}_{original_name}` 暴露，杜绝多后端重名冲突。
- **下游原有提示词完整透传**：
  - 握手与同步时必须完整捕获下游自带的 `serverInfo`、`initialize.result.instructions`、`prompts/list`、`resources/list`、`resources/templates/list` 及 SEP-2640 `skills/list`。
  - 开启透传（`passthrough_instructions = true`，默认开启）时，必须将下游**原有的** `instructions` 与多个附带 `Prompts` 原样透传给前端客户端（同时支持 `initialize.instructions`、`prompts/list` + `prompts/get` 原生协议以及 `prompts_list` + `prompts_get` 桥接工具），并自动将下游文本中的裸工具名（含 `_` 的后端自有工具）对齐为 `{backend_id}_{tool}` 前缀。网关管理员的 `usage_hint` 仅作为可选补充项，留空不影响下游原有提示透传。

## 2. 管理台 UI / UX 强制设计规范

### 2.1 弹窗（Modal）与侧边抽屉（Drawer）承载边界（严禁拥挤弹窗）
- **居中弹窗（`GlassModal`）适用上限**：仅用于删除/变更确认框，或 `<= 4` 个简单输入项、单屏无需复杂滚动即可展示完毕的轻量弹窗。
- **复杂表单与详情必须重构为侧边抽屉（`GlassDrawer`）**：
  - 凡是新增/编辑复杂实体（如 MCP 后端配置）、包含动态增删键值行（HTTP 请求头、环境变量）、多区块配置、长列表/代码/提示词详情预览，**只要一个弹窗一屏展示不下或视觉拥挤，必须使用或重构为右侧宽幅展开抽屉（`GlassDrawer` `size="lg"` 或 `size="xl"`，`52vw`~`66vw` 全高布局）**。
  - 承载表单输入的 `GlassDrawer` / `GlassModal` 必须设置 `closeOnBackdrop={false}`，防止点击外部遮罩误关导致输入丢失。
  - 抽屉内部按 `1 / 2 / 3` 逻辑卡片清晰分区，低频调试预览（如原始 JSON 预览）默认折叠收起，保持界面清爽易写。

### 2.2 中英文混排字体与表格排版规范
- **严禁中文套用 `font-mono`**：全局保持无衬线 UI 字体栈（`'Inter', 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', sans-serif`）。任何包含中文的元素（如 `{n} 个工具`、`{n} 个提示模板`、表头、状态徽标）严禁使用 `font-mono`；仅纯 ASCII 标识符/路径/耗时可单独包裹 `<span className="font-mono">`，数字对齐使用 `tabular-nums`。
- **表格列宽与对齐**：调用追踪等紧凑表格中，「状态 / 延迟」与「时间」等短内容列应采用合理紧凑列宽并居中对齐（`text-center`），状态徽标与耗时数字紧凑相邻，避免列间产生大块空白断层，同时与滚动条保留呼吸留白。
- **零布局跳动（Zero Layout Shift）**：刷新列表或打开下拉框时保持容器高度与滚动条槽位稳定，不插入会导致整页上下跳动的顶部异步横幅。

## 3. 构建与验证命令
- **Rust 后端 (`server/`)**：`cargo build --release`
- **Next.js 16 管理台 (`admin/`)**：`BACKEND_URL=http://127.0.0.1:18881 npm run admin:build`
