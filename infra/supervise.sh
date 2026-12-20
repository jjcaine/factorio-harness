#!/bin/sh
# Runs the bridge inside its container and deploys approved builds.
#
# The bridge can't safely replace its own binary, so when a change is approved it
# writes $D/bridge.next and exits. This loop swaps the new binary in, waits for
# /healthz, then either pushes the approved commit to GitHub or puts the previous
# binary back. It lives in infra/, a protected path: the agent can't change how
# it gets deployed.
set -u
D=${DEPLOY_DIR:-/data/deploy}
A=${APPROVED_DIR:-/data/approved}
mkdir -p "$D/changes"
export GIT_TERMINAL_PROMPT=0
export GIT_SSH_COMMAND="ssh -i /secrets/deploy_key -o IdentitiesOnly=yes -o UserKnownHostsFile=$D/known_hosts -o StrictHostKeyChecking=accept-new"

[ -d "$A/.git" ] || git clone -q "$REPO_URL" "$A"
[ -n "${REPO_PUSH_URL:-}" ] && git -C "$A" remote set-url --push origin "$REPO_PUSH_URL"
[ -x "$D/bridge" ] || cp /opt/harness/bridge "$D/bridge"

note() {
  line="$(date -u +%FT%TZ) $*"
  echo "supervisor: $line"
  echo "$line" >> "$D/deploy.log"
  echo "$line" > "$D/last-deploy"
}

pid=""
trap '[ -n "$pid" ] && kill $pid 2>/dev/null; exit 0' TERM INT

while :; do
  trial=no
  if [ -f "$D/bridge.next" ]; then
    cp "$D/bridge" "$D/bridge.prev" && mv "$D/bridge.next" "$D/bridge" && chmod +x "$D/bridge" && trial=yes
    echo "supervisor: starting a new build"
  else
    git -C "$A" fetch -q origin && git -C "$A" merge -q --ff-only origin/main || true
  fi

  "$D/bridge" & pid=$!

  if [ "$trial" = yes ]; then
    healthy=no
    i=0
    while [ $i -lt 45 ]; do
      i=$((i + 1)); sleep 2
      kill -0 "$pid" 2>/dev/null || break
      if curl -fsS -o /dev/null http://127.0.0.1:8470/healthz; then healthy=yes; break; fi
    done
    what=$(git -C "$A" log -1 --format='%h %s')
    if [ "$healthy" = yes ]; then
      if [ "$(git -C "$A" rev-parse HEAD)" = "$(git -C "$A" rev-parse origin/main)" ]; then
        note "deployed a build of main ($what)"
      elif git -C "$A" push -q origin HEAD:main; then
        git -C "$A" fetch -q origin
        note "deployed and pushed: $what"
      else
        note "deployed $what, but the push to GitHub failed"
      fi
    else
      note "rolled back: $what failed its health check"
      kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
      cp "$D/bridge.prev" "$D/bridge"
      git -C "$A" reset -q --hard origin/main
      continue
    fi
  fi

  wait "$pid"
  echo "supervisor: bridge exited ($?), restarting in 2s"
  sleep 2
done
