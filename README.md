# factorio-harness

Building an agent harness in public, using a game of Factorio as the problem it has to manage.

Factorio (Space Age, with enemies) works well as a stand-in for any real system. Production has to keep running, there's an outside threat to defend against, the operation grows past what one person can keep track of, and every problem you solve shows up again later at a bigger scale. The game is just the example. What we're actually building is the harness around it, and those patterns carry over to a personal assistant, an ops team or a company.

## What's in the harness

| Part | What it does here |
|---|---|
| **Interface** | A HUD web app: chat with the agents, approve their actions, see what they're doing |
| **Game bridge** | A Go service that talks to the Factorio server over RCON and exposes the game over MCP and HTTP, so any harness can drive it |
| **Observability, game** | A live map, production rates, power, pollution, attacks |
| **Observability, harness** | What each agent saw, decided and did, and why |
| **Watchers** | Plain-code rules with no LLM that raise alerts |
| **Closed loop** | An alert wakes an agent. It diagnoses the problem, proposes a fix, and a human approves or rejects it |
| **Solve once** | Fixes that get approved turn into playbooks, so a problem that comes back costs no model calls |
| **Scale** | Several agents, each owning an area or a planet, coordinating on a shared board |

The agents run on [nanocode](https://github.com/nanocodexyz/nanocode) (`nc`), using the cheapest models that can do the job.

## Layout

```
bridge/   Go service: RCON client, poller, watchers, MCP + HTTP API, serves the HUD
mod/      Lua: the in-game side
hud/      The web UI
infra/    Factorio server (docker compose)
devlog/   One entry per day: what we built, what broke, what we learned
docs/     Patterns worth keeping
NEXT.md   The next action, always at the top
```

## Status

Day 1. See [`devlog/`](devlog/) and [`NEXT.md`](NEXT.md).
