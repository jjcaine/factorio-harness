#!/bin/sh
# Dumb prototype: nanocode's brain/hand split, in two containers.
#
#   HAND  container: has the files and runs every command. No API key.
#   BRAIN container: has the API key and talks to the model. Its tools run on the hand.
#
# They share one network namespace (--network container:proto-hand) only because
# this nc build's hand listens on loopback. Nothing else is shared.
#
#   ROOT=/path/to/factorio-harness sh proto/hand/run.sh
set -eu
ROOT=${ROOT:?set ROOT}
TOKEN=$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')
docker rm -f proto-hand proto-brain >/dev/null 2>&1 || true

# 1. The hand: an empty work dir with one file in it, no secrets.
docker run -d --name proto-hand --user 1000 --network factorio-net --entrypoint sh \
  -v "$ROOT/bin/nc:/nc:ro" factorio-bridge:latest -c "
    mkdir -p /tmp/work && echo 'hello from the HAND container' > /tmp/work/where-am-i.txt
    HOME=/tmp exec /nc hand --listen 127.0.0.1:7777 --token $TOKEN -C /tmp/work" >/dev/null
sleep 2

# 2. The brain: has the API key, runs one prompt, every tool goes to the hand.
echo 'Run these shell commands and show me the raw output of each:
1) cat where-am-i.txt
2) env | grep -c OPENROUTER || true
3) echo "written by the agent" > proof.txt && ls' |
docker run -i --rm --name proto-brain --user 1000 --network container:proto-hand \
  --env-file "$ROOT/secrets/agent.env" -e HOME=/tmp --entrypoint /nc \
  -v "$ROOT/bin/nc:/nc:ro" factorio-bridge:latest \
  exec -m gpt-6-luna -t low --gateway openrouter --no-tempo-tools \
  --runner-connect ws://127.0.0.1:7777 --runner-token "$TOKEN" --runner-mode replace

# 3. Prove where the file landed.
echo "--- proof.txt inside the HAND:";  docker exec proto-hand cat /tmp/work/proof.txt || echo "(not there)"
echo "--- hand log:"; docker logs proto-hand 2>&1 | tail -5
docker rm -f proto-hand >/dev/null
