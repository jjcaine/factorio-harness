#!/bin/sh
# One-time setup of the builder workspace: a writable clone of this repo that the
# agent changes, separate from the read-only deployed checkout in $ROOT/repo.
# Safe to re-run: it does nothing if the workspace already exists.
#
#   ROOT=/path/to/factorio-harness sh infra/setup-builder.sh
#
# The clone belongs to the agent user (uid 1000) and works on a `builder` branch.
# It has no push credentials: approved changes are committed and pushed by the
# bridge (RFC 0002, step 4), never by the agent itself.
set -eu
ROOT=${ROOT:?set ROOT}
WS="$ROOT/data/builder"
AGENT_UID=${AGENT_UID:-1000}
if [ -d "$WS/.git" ]; then
  echo "builder workspace already exists: $WS"
  exit 0
fi
git clone --quiet "$(git -C "$ROOT/repo" remote get-url origin)" "$WS"
git -C "$WS" checkout --quiet -b builder
git -C "$WS" config user.name "harness-builder"
git -C "$WS" config user.email "builder@factorio-harness.invalid"
mkdir -p "$ROOT/data/gocache"
chown -R "$AGENT_UID" "$WS" "$ROOT/data/gocache"
echo "builder workspace ready: $WS (branch builder)"
