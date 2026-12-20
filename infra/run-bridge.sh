#!/bin/sh
# Starts the bridge (with its supervisor) and the agent's hand. Run on the host
# that runs the Factorio container.
#
# Layout under $ROOT:
#   bin/bridge, bin/nc   binaries (bridge built from bridge/; nc = release nanocode-cli-7fa4301,
#                        x86_64 sha256 of .gz c39e0f16...). bin/bridge only seeds the first run;
#                        after that the supervisor runs data/deploy/bridge.
#   repo/                a checkout of this repo: agent instructions + MCP config (agent/)
#   data/                harness.db (+ export), nc/ (agent sessions), approved/ (clone of main the
#                        bridge serves docs from and commits approved changes in), builder/ (the
#                        agent's copy, mounted into the hand), deploy/ (binaries, deploy log,
#                        archived patches), gocache/
#   secrets/rconpw       RCON password, mode 600
#   secrets/agent.env    OPENROUTER_API_KEY=...
#   secrets/deploy_key   SSH key allowed to push to the repo (supervisor only)
#
# Two containers:
#   factorio-bridge  the bridge, the agent's brain (nc exec), the gate and the supervisor
#   factorio-hand    the agent's hands: every shell command and file edit runs here, in a
#                    copy of the repo. No secrets mounted. It shares the bridge's network
#                    namespace because this nc build's hand only listens on loopback.
set -eu
ROOT=${ROOT:?set ROOT}
BIND_IP=${BIND_IP:-127.0.0.1}
# Approve/Reject are accepted only from this range (where your browser is), never from the agent.
APPROVE_FROM=${APPROVE_FROM:?set APPROVE_FROM to the CIDR your browser connects from}
REPO_URL=${REPO_URL:-https://github.com/jjcaine/factorio-harness.git}
REPO_PUSH_URL=${REPO_PUSH_URL:-git@github.com:jjcaine/factorio-harness.git}
TOKEN=$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')
mkdir -p "$ROOT/data/builder" "$ROOT/data/deploy" "$ROOT/data/gocache"
chown 1000 "$ROOT/data/builder"

docker rm -f factorio-hand factorio-bridge >/dev/null 2>&1 || true
# A manual deploy (this script) installs bin/bridge; approved changes replace it later.
# Copy only after the old container is gone (a running binary can't be overwritten).
cp "$ROOT/bin/bridge" "$ROOT/data/deploy/bridge"
docker run -d --name factorio-bridge --restart unless-stopped --network factorio-net \
  --env-file "$ROOT/secrets/agent.env" \
  -e RCON_ADDR=factorio:27015 -e RCON_PASSWORD_FILE=/secrets/rconpw \
  -e LISTEN_ADDR=0.0.0.0:8470 -e DB_PATH=/data/harness.db \
  -e REPO_URL="$REPO_URL" -e REPO_PUSH_URL="$REPO_PUSH_URL" \
  -e APPROVE_FROM="$APPROVE_FROM" \
  -e APPROVED_DIR=/data/approved -e BUILDER_DIR=/data/builder -e DEPLOY_DIR=/data/deploy \
  -e GOPATH=/data/gocache/go -e GOCACHE=/data/gocache/build -e GOFLAGS=-modcacherw \
  -e NC_BIN=/opt/harness/nc -e NC_HOME=/data/nc -e NC_WORKDIR=/data/workspace -e NC_UID=1000 \
  -e NC_RUNNER_CONNECT=ws://127.0.0.1:7777 -e NC_RUNNER_TOKEN="$TOKEN" \
  -e NC_MODEL="${NC_MODEL:-gpt-6-luna}" -e MCP_DEBUG="${MCP_DEBUG:-}" \
  -e BACKUP_STATE_DIR=/backup-state \
  -p "$BIND_IP:8470:8470" \
  -v "$ROOT/bin:/opt/harness:ro" \
  -v "$ROOT/data:/data" \
  -v "$ROOT/repo/agent/AGENTS.md:/data/nc/AGENTS.md:ro" \
  -v "$ROOT/repo/agent/mcp.json:/data/nc/mcp.json:ro" \
  -v "$ROOT/secrets/rconpw:/secrets/rconpw:ro" \
  -v "$ROOT/secrets/deploy_key:/secrets/deploy_key:ro" \
  ${BACKUP_STATE_HOST:+-v "$BACKUP_STATE_HOST:/backup-state:ro"} \
  factorio-bridge:latest

docker run -d --name factorio-hand --restart unless-stopped --network container:factorio-bridge \
  --user 1000 -e HOME=/tmp -e GOPATH=/tmp/go -e GOCACHE=/tmp/gocache \
  -v "$ROOT/bin/nc:/opt/nc:ro" -v "$ROOT/data/builder:/work" \
  --entrypoint /opt/nc factorio-bridge:latest \
  hand --listen 127.0.0.1:7777 --token "$TOKEN" --name harness-hand -C /work
