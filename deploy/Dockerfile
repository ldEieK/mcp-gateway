# syntax=docker/dockerfile:1.7

# -----------------------------------------------------------------------------
# Stage 1: Build Rust MCP Gateway & Skills Center server
# -----------------------------------------------------------------------------
FROM rust:1.85-bookworm AS rust-builder

WORKDIR /build/server
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

COPY server/Cargo.toml server/Cargo.lock* ./
COPY server/src ./src

RUN cargo build --release && strip target/release/mcp-gateway-server

# -----------------------------------------------------------------------------
# Stage 2: Build Next.js 16 Admin Console
# -----------------------------------------------------------------------------
FROM node:22-bookworm-slim AS admin-builder

WORKDIR /build/admin
COPY admin/package.json admin/package-lock.json* ./
RUN npm ci || npm install
COPY admin/ ./
ENV NEXT_TELEMETRY_DISABLED=1
RUN npm run admin:build

# -----------------------------------------------------------------------------
# Stage 3: Unified Runtime Image (Rust Backend + Next.js Admin + Nginx + Python3)
# -----------------------------------------------------------------------------
FROM node:22-bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    git \
    nginx \
    python3 \
    python3-pip \
    python3-venv \
    && rm -rf /var/lib/apt/lists/* \
    && rm -f /etc/nginx/sites-enabled/default

WORKDIR /opt/mcp-gateway

COPY --from=rust-builder /build/server/target/release/mcp-gateway-server /opt/mcp-gateway/bin/mcp-gateway-server
COPY --from=admin-builder /build/admin /opt/mcp-gateway/admin
COPY deploy/nginx.conf /etc/nginx/conf.d/default.conf
COPY deploy/entrypoint.sh /opt/mcp-gateway/entrypoint.sh
RUN chmod +x /opt/mcp-gateway/bin/mcp-gateway-server /opt/mcp-gateway/entrypoint.sh \
    && mkdir -p /opt/mcp-gateway/data

ENV SERVER_HOST=127.0.0.1 \
    SERVER_PORT=18881 \
    ADMIN_PORT=18882 \
    BACKEND_URL=http://127.0.0.1:18881 \
    DATA_DIR=/opt/mcp-gateway/data \
    PUBLIC_BASE_URL=http://127.0.0.1:8080 \
    NEXT_TELEMETRY_DISABLED=1 \
    NODE_ENV=production

VOLUME ["/opt/mcp-gateway/data"]
EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1

ENTRYPOINT ["/opt/mcp-gateway/entrypoint.sh"]
