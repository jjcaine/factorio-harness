#!/bin/sh
# Starts the bridge container. Run on the host that runs the Factorio container.
# Layout under $ROOT:
#   bin/bridge, bin/nc          binaries (bridge built from bridge/; nc = release nanocode-cli-7fa4301, x86_64 sha256 of .gz c39e0f16...)
#   repo/                       a checkout of this repo (docs + agent instructions)
#   data/                       harness.db (+ export), nc/ (agent home: sessions), workspace/ (agent cwd),
#                               builder/ (writable clone the agent changes; see setup-builder.sh), gocache/
# The agent's instructions and MCP config come from repo/agent/ (mounted into its nc home).
#   secrets/rconpw              RCON password, mode 600, root-only
#   secrets/agent.env           OPENROUTER_API_KEY=...
set -eu
ROOT=${ROOT:?set ROOT}
# Paths inside the builder workspace the agent may read but never write: its own
# permissions and config (agent/) and the deployment (infra/). Enforced by the mount,
# not by a prompt. Keep in sync with protectedPaths in bridge/builder.go.
PROTECTED="agent infra"
ro=""
for p in $PROTECTED; do ro="$ro -v $ROOT/data/builder/$p:/data/builder/$p:ro"; done
BIND_IP=${BIND_IP:-127.0.0.1}
docker rm -f factorio-bridge >/dev/null 2>&1 || true
docker run -d --name factorio-bridge --restart unless-stopped --network factorio-net \
  --env-file "$ROOT/secrets/agent.env" \
  -e RCON_ADDR=factorio:27015 -e RCON_PASSWORD_FILE=/secrets/rconpw \
  -e LISTEN_ADDR=0.0.0.0:8470 -e DB_PATH=/data/harness.db \
  -e REPO_DIR=/repo -e BUILDER_DIR=/data/builder \
  -e GOPATH=/data/gocache/go -e GOCACHE=/data/gocache/build -e GOFLAGS=-modcacherw \
  -e NC_BIN=/opt/harness/nc -e NC_HOME=/data/nc -e NC_WORKDIR=/data/workspace -e NC_UID=1000 \
  -e NC_MODEL="${NC_MODEL:-gpt-6-luna}" -e MCP_DEBUG="${MCP_DEBUG:-}" \
  -e BACKUP_STATE_DIR=/backup-state \
  -p "$BIND_IP:8470:8470" \
  -v "$ROOT/bin:/opt/harness:ro" \
  -v "$ROOT/repo:/repo:ro" \
  -v "$ROOT/data:/data" \
  $ro \
  -v "$ROOT/repo/agent/AGENTS.md:/data/nc/AGENTS.md:ro" \
  -v "$ROOT/repo/agent/mcp.json:/data/nc/mcp.json:ro" \
  -v "$ROOT/secrets/rconpw:/secrets/rconpw:ro" \
  ${BACKUP_STATE_HOST:+-v "$BACKUP_STATE_HOST:/backup-state:ro"} \
  factorio-bridge:latest
