# factorio-harness

An AI agent you chat with while you play Factorio. It can look at your game, mark things on your map, and write its own tools, which run only after you approve them.

I'm building it in public to learn how agent harnesses work, one piece at a time. Factorio stands in for any live system an agent might help run. It's written in Rust, with [nanocode](https://github.com/nanocodexyz/nanocode) as a library.

**Status (2026-12-22): early.** Chat and the built-in tools work in a real game. The self-made tools are new: I've tested the parts, but the model hasn't written one in a real chat yet.

## What it can do

| | Tools | Needs approval? |
|---|---|---|
| **Read the game** | `evolution` (how strong the biters are), `position` (where online players are standing) | No |
| **Act in the game** | `mark` and `unmark` (map tags) | No, they can be undone |
| | `say` (post to game chat) | Yes, every time |
| **Extend itself** | `api_docs` (search the official Factorio API), `propose_tool`, `list_tools`, `run_tool` | Yes, once for each version of a tool |

Every tool call and its result is printed in your terminal. Actions, proposals and approvals are also logged to `data/actions.jsonl`.

## How it writes its own tools

1. You ask something it has no tool for, like "what's broken in my factory?"
2. It looks up the Factorio API and proposes a small Lua tool. The code is printed for you to read.
3. You type `/approve <name>`. The harness saves the tool in `tools/` and commits it to git.
4. The agent can now run it whenever it's useful. Any change to the code needs a new approval.

The model has no tool for approving, so it can't approve its own work. **Read the Lua before you approve it:** approved tools can do anything to your save.

## Run it

You need Rust, an [OpenRouter](https://openrouter.ai) API key, and a Factorio 2.1 server with RCON (its remote console) turned on. I run it with Space Age.

1. Create `.env.local` in the repo folder. Git ignores it.

   ```
   OPENROUTER_API_KEY=...
   FACTORIO_RCON_ADDR=host:port
   FACTORIO_RCON_PASSWORD=...
   ```

2. Download the Factorio API docs, which `api_docs` searches. Use your own game version in the URL.

   ```
   curl --create-dirs -o data/docs/runtime-api.json https://lua-api.factorio.com/2.1.28/runtime-api.json
   ```

3. Start chatting. An empty line quits.

   ```
   cargo run
   cargo run -- "what's my evolution?"
   ```

The harness talks to the game through Lua console commands, and **those turn off achievements for the save.** The model is `gpt-6-luna`, paid for through your OpenRouter key.

## How it fits together

```
you ──> main.rs (chat loop) ──> model, through OpenRouter
             │                     │ calls tools
             │ /approve            ▼
             │          game_tools.rs   self_tools.rs   docs.rs
             ▼                 │              │
          tools/*.lua ─────────┼──────────────┤
                               ▼              ▼
                            rcon.rs ──> Factorio
```

| Path | What's there |
|---|---|
| `src/` | The agent. Each file starts with a line saying what it's for |
| [`docs/tools.md`](docs/tools.md) | Every tool the agent has, generated from the code |
| `tools/` | Lua tools the agent wrote and a human approved. Appears with the first one |
| `examples/` | A tour of nanocode's features, one small program each |
| `devlog/` | The story so far, day by day: what I built, decided and learned |
| [`NEXT.md`](NEXT.md) | What's done, what's next and what's parked |

## The first attempt

This is the second version. The first grew faster than I could follow, so I archived it at tag [`v0-archive`](https://github.com/jjcaine/factorio-harness/tree/v0-archive) and started over on 2026-12-20. Now each piece goes in only when I ask for it.
