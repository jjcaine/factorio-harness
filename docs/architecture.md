# Architecture

> Keep this file true. When a change alters a box or an arrow below, update the diagram in the same commit. The HUD's **Docs** tab renders this file straight from the deployed checkout, and the **System** tab shows the live numbers (database size, row counts, last backup) next to it.

## The pieces

| Piece | What it is | Runs where |
|---|---|---|
| **Factorio server** | Headless Factorio 2.1, Space Age, enemies on | Container `factorio` on the home server |
| **Bridge** | One Go program (`bridge/`): RCON client, poller, event diff, SQLite store, HTTP API, MCP server, agent runner, and it serves the HUD | Container `factorio-bridge`, next to the game |
| **HUD** | One web page (`bridge/hud/index.html`), embedded in the bridge binary | Your browser |
| **Agent** | [nanocode](https://github.com/nanocodexyz/nanocode) (`nc exec`), started by the bridge once per chat message | Subprocess inside the bridge container |
| **Builder workspace** | A writable clone of this repo on a `builder` branch where an agent changes the harness. `agent/` and `infra/` are mounted read-only inside it. Nothing in it goes live without check + approval + deploy (RFC 0002) | `data/builder` in the bridge container |
| **Model** | A cheap model through OpenRouter (default `gpt-6-luna`) | OpenRouter |

## Data flow

```mermaid
flowchart LR
  subgraph server[home server]
    game[(Factorio server)]
    subgraph bridge[bridge container]
      rcon[RCON client<br/>one goroutine owns the socket]
      poll[poller<br/>snapshot every 2s<br/>ores every 5m]
      hub[hub<br/>latest state, 1h history,<br/>diff → events]
      store[store<br/>one goroutine owns SQLite]
      api[HTTP: HUD, /api/*, SSE stream]
      mcp[MCP server /mcp<br/>read-only game tools]
      runner[agent runner<br/>spawns nc exec]
      nc[nc exec<br/>agent loop + session log]
      ws[builder workspace<br/>writable clone, branch builder<br/>agent/ infra/ read-only]
    end
    repo[(deployed checkout<br/>read-only: docs, devlog, agent config)]
    db[(harness.db<br/>events, samples, snapshots)]
    export[(harness.db.export<br/>hourly consistent copy)]
    ncs[(nc sessions<br/>append-only logs)]
    backup[[nightly restic backup<br/>local + offsite]]
  end
  you([you: game client + browser])
  model([OpenRouter model])

  game <-- Lua over RCON --> rcon
  poll --> rcon
  poll --> hub
  hub --> store --> db
  store -- VACUUM INTO, hourly --> export
  hub --> api
  api <-- SSE + JSON --> you
  you -- chat --> api --> runner --> nc
  nc <--> model
  nc -- tool calls --> mcp --> hub
  nc --> ncs
  export --> backup
  ncs --> backup
  you <-- plays --> game
  repo -- Docs + Journal tabs --> api
  nc -. edits .-> ws
```

**How to read it:** the game never talks to anything but the bridge. The bridge polls the game, keeps state in memory, and writes history to SQLite. The HUD gets everything over one live stream. When you chat, the bridge starts `nc`, and `nc` looks at the game only through the bridge's MCP tools. It never gets the RCON password, so everything the agent looks at or does goes through one place the HUD can show.

## Two memories, two owners

| Memory | Owner | Holds | Format |
|---|---|---|---|
| World history | Bridge | What happened in the game: events, numbers every 2s, a full snapshot every minute | SQLite (`harness.db`) |
| Agent history | nc | Every chat session: prompts, replies, tool calls | nc's append-only session logs (`nc/sessions/`) |

Neither copies the other. To replay "what was the agent looking at," line up an nc session's timestamps with the bridge's snapshots from the same minutes.

## Not losing data

See [data.md](data.md).



## Agent tools (MCP)

All read-only for now. Anything that changes the game will go through an approval step in the HUD first.

| Tool | Returns |
|---|---|
| `game_overview` | A compact text summary of the factory: production, power, pollution, evolution, defense, nearest nests |
| `game_events` | The recent event timeline, optionally filtered by kind |
| `find_resources` | Ore patches near a point, nearest first |
| `harness_status` | The harness itself: uptime, DB size and rows, last backup, agent session store |

Any MCP client can connect to `http://<bridge>/mcp`, so another harness can drive the same game.
