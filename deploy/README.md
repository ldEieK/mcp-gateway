# MCP Gateway Docker 部署指南

本目录包含 MCP Gateway & Agent Skills Center 的全部容器化部署配置：

- `Dockerfile`：多阶段构建（Rust 服务端 + Next.js 管理后台 + Nginx + Python 3 运行时）
- `docker-compose.yml`：开箱即用的单容器编排配置（默认拉取 GHCR 镜像，也支持本地构建）
- `nginx.conf` / `entrypoint.sh`：容器内反向代理与进程启动脚本
- `.env.example`：环境变量模板

## 方式一：直接拉取镜像部署（推荐）

```bash
cd deploy
cp .env.example .env
# 按需修改 .env 中的 PUBLIC_BASE_URL、ADMIN_PASSWORD、MASTER_KEY
docker compose pull
docker compose up -d
```

## 方式二：从源码本地构建并启动

```bash
cd deploy
cp .env.example .env
docker compose up -d --build
```

启动后访问 `http://<服务器IP>:8080` 进入管理后台，MCP 协议入口为 `http://<服务器IP>:8080/mcp`。
