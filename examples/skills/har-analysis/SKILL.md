---
name: har-analysis
version: 1.0.0
description: "HAR (.har) 抓包流量分析与 HTTP/HTTPS 接口逆向专用技能：凡涉及分析 .har 抓包文件、梳理 API 接口结构、追踪鉴权 Token/Cookie 生命周期、识别加密/签名参数、对比动态请求参数、重放请求或导出客户端调用代码，必须使用网关聚合的 har_* 系列 MCP 工具，禁止手写一次性脚本暴力读取庞大 HAR JSON。"
keywords: HAR,抓包,流量分析,接口逆向,API,Token,Cookie,签名,加密,重放,har_load_har
---

# HAR 抓包流量与接口逆向分析规范 (har-mcp)

## 核心原则

1. **强制走 `har_*` MCP 工具链**：凡用户要求分析 `.har` 抓包文件或排查抓包中的接口、登录态、签名、Cookie、慢请求，**必须使用本网关聚合的 `har_*`（共 17 个工具）**。`har-mcp` 采用流式解析与 SQLite 持久化缓存，可无内存峰值地处理 300MB+ 大体积抓包文件。
2. **禁止直接暴力读取原始 HAR**：严禁直接用文件读取工具或 `cat` / `jq` 将整个 `.har` 文件读入上下文，避免上下文溢出与遗漏关键关联字段。
3. **文件落盘位置约定**：`har_load_har` 运行在网关宿主机（`server-01`）上，接收宿主机本地绝对路径。
   - 若 `.har` 已在宿主机上，直接将绝对路径传给 `har_load_har`。
   - 若 `.har` 在其他远程服务器上，先通过网关 `ssh-skill` 下载至 `/opt/har-mcp/data/<文件名>.har`（同时遵守 `ssh-skill` 首次连接必存别名规范），再调用 `har_load_har`。

## 标准逆向分析工作流

### 第一步：会话检查与流式加载
1. 先调用 `har_list_sessions` 查看 SQLite 缓存中是否已加载目标抓包会话（返回 `sessionId`、请求总数、域名分布）。
2. 若尚未加载，调用 `har_load_har`（传入 `filePath`，如 `/opt/har-mcp/data/capture.har`），获取返回的 `sessionId`。

### 第二步：全局画像与业务链路还原
- **接口全景归纳**：调用 `har_analyze_api`（可按 `sessionId` 或 `domain` 过滤），快速提取去重后的 URL 模式（自动将数字 ID / UUID 归一化为 `{id}`）、请求方法、状态码与鉴权头概览。
- **业务时序与依赖**：调用 `har_analyze_flow`，自动识别前序响应字段向后续请求参数的传递依赖关系（如 pre-login -> login -> ticket -> 业务接口）。
- **性能与轮询检测**：调用 `har_analyze_timing`，定位慢请求（`slowThreshold`）、高频并发或心跳轮询接口。

### 第三步：鉴权、Cookie 与加密签名定位
- **鉴权机制分析**：调用 `har_analyze_auth` 自动梳理 Bearer JWT、OAuth 流程、自定义 Token 头及过期刷新规律。
- **Cookie 生命周期**：调用 `har_analyze_cookies` 追踪每个 Cookie 何时由 `Set-Cookie` 下发、何时被携带以及作用域属性。
- **加密/签名参数识别**：调用 `har_detect_encryption` 基于信息熵、定长特征与命名规律识别疑似签名（如 `sign`、`sig`、`digest`）或密文字段。
- **编码链式解码**：调用 `har_decode_value`（支持 `entryId` + `fieldPath` 或直接传 `rawValue`）自动完成 Base64、JWT、URL 编码、Hex、Unicode 的多层链式解码。

### 第四步：精准检索、参数对比与溯源
- **多条件筛选请求**：`har_query_entries`（按 `domain`、`method`、`statusCode`、`urlPattern`、`mimeType`、`search` 过滤）。
- **全文/正则搜包体**：`har_search_bodies`（支持 `request` / `response` / `both` 与 `regex: true`），快速定位特定错误码、业务字段或密钥关键字。
- **值跨请求溯源**：`har_trace_value` 输入任意 Token、nonce 或业务 ID，追踪它首次生成的位置及后续传播链路。
- **动静态参数对比**：对同一接口的多次请求调用 `har_diff_requests` 或 `har_extract_params_schema`，区分固定常量参数与每次变化的动态签名参数。
- **单条完整报文**：定位到关键请求后，调用 `har_get_entry_detail` 查看完整请求头、请求体与响应详情。

### 第五步：假设验证与代码导出
- **在线重放验证**：调用 `har_replay_request`（支持 `headerOverrides` 与 `bodyOverrides`）验证 Token 有效性或参数篡改影响。
- **导出可执行代码**：调用 `har_export_request` 一键生成 `curl`、`python`、`javascript` 或 `httpie` 调用代码交付给用户。
