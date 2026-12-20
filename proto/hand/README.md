# Prototype: nanocode's brain / hand split

The smallest possible demo of how `nc` separates **thinking** from **doing**.

```mermaid
sequenceDiagram
  participant B as BRAIN container<br/>(has the API key)
  participant M as model (OpenRouter)
  participant H as HAND container<br/>(has the files, no key)
  H->>H: nc hand --listen 127.0.0.1:7777
  B->>H: nc exec --runner-connect ws://…:7777 --runner-mode replace
  B->>M: prompt
  M-->>B: "call exec_command: cat where-am-i.txt"
  B->>H: run it
  H-->>B: "hello from the HAND container"
  B->>M: tool result
  M-->>B: final answer
```

Two flags do it all:

- `nc hand --listen ADDR --token T`: this machine becomes the agent's hands.
- `nc exec --runner-connect ws://ADDR --runner-token T --runner-mode replace`: every tool call (shell, file edits) runs on the hand, none on the brain.

Run: `ROOT=/path/to/factorio-harness sh proto/hand/run.sh`

## What it printed (2026-12-20, Arca, pinned nc 7fa4301, gpt-6-luna)

| Command the agent ran | Output | What it proves |
|---|---|---|
| `cat where-am-i.txt` | `hello from the HAND container` | commands run in the hand |
| `env \| grep -c OPENROUTER` | `0` | the hand never sees the API key |
| `echo … > proof.txt && ls` | file created; `docker exec proto-hand cat /tmp/work/proof.txt` → `written by the agent` | edits land in the hand, not the brain |

## Open question for the real design

This nc build's hand only listens on loopback, so the two containers share one network namespace. That means the hand has the brain's network too (internet, the game's network). For the builder we want the hand **offline**, so we need either a relay between two separate networks or a firewall rule on the shared one.
