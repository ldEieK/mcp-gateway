#!/usr/bin/env bash
set -euo pipefail

mkdir -p "${DATA_DIR:-/opt/mcp-gateway/data}"

# Start Rust MCP Gateway backend
/opt/mcp-gateway/bin/mcp-gateway-server &
BACKEND_PID=$!

# Start Next.js Admin Console
cd /opt/mcp-gateway/admin
PORT="${ADMIN_PORT:-18882}" HOSTNAME="127.0.0.1" BACKEND_URL="${BACKEND_URL:-http://127.0.0.1:18881}" \
  npx next start -H 127.0.0.1 -p "${ADMIN_PORT:-18882}" &
ADMIN_PID=$!

# Start Nginx in foreground
nginx -g "daemon off;" &
NGINX_PID=$!

cleanup() {
  kill -TERM "$NGINX_PID" "$ADMIN_PID" "$BACKEND_PID" 2>/dev/null || true
  wait || true
}
trap cleanup SIGTERM SIGINT

wait -n "$BACKEND_PID" "$ADMIN_PID" "$NGINX_PID"
EXIT_CODE=$?
cleanup
exit "$EXIT_CODE"
