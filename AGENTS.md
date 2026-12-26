# factorio-harness

An agent harness that plays Factorio (Space Age, enemies on) alongside John, built in public in Rust with [nanocode](https://github.com/nanocodexyz/nanocode) used as a library. The game stands in for any system a harness might run. The point is to learn harness primitives one at a time; the patterns become blog posts.

**Start every session by reading `NEXT.md`.** Its top line is the next action.

## How to work with John (this matters more than anything else here)

- **John directs. Never build ahead of him.** Change only what he asked for. If you spot a problem, including an urgent one like a secret about to be committed, say so at the top of your reply and ask. Don't fix it unasked. v0 was torn down because the agent built faster than he could follow.
- **One rung at a time** (see the ladder below). Each rung is small enough to read in one sitting, and it ends with something he can use while playing. Ideas that come up mid-build go on the parked list in `NEXT.md`, not into the code.
- **If a step adds a moving part** (a service, container, database, protocol or dependency), ask first. For design choices, show 2–3 options as a small table with a recommendation, then wait for his pick.
- **He's new to Rust.** Explain the syntax he's looking at, briefly, as it comes up. Keep code plain: standard library first, explicit over clever.
- **Make the agent visible.** Print every tool call, its input and its result.
- **Test before handing over,** and say what you didn't test (for example, runs that cost money).
- **Not a course:** no quizzes, reading lists or "labs". He asks when he has questions.
- **The model is Claude Opus 5.5 on John's second Claude Max account,** through nanocode's own Claude login (his decision, 2026-12-24: a capable model first). The login is in `data/nanocode/claude.json`. Never fall back to Claude Code's login, which is his main account.
- **The repo is public.** Never commit secrets, the RCON password, server IPs (`100.64.*`), tailnet hostnames or personal domains. Those live in the gitignored `PRIVATE.md` and `.env.local`.
- **Devlog** per day in `devlog/YYYY-MM-DD.md`: Built / Learned / Patterns / Open questions, plus "My takeaway (John)" in his words.

## The ladder

Rungs 1–3 (an RCON client, one tool, a chat loop) are done, and so is the loop that lets the agent write its own tools. `NEXT.md` has the full list under "Done".

From here, **John picks each rung**, usually from something the agent couldn't do while he was playing. First ask who should build it:

| What's missing | Who builds it |
|---|---|
| A game tool: something to read or do in Factorio | The agent, with `propose_tool`. John reviews it and types `/approve`. Don't write it for the agent unless John asks |
| The harness: chat, approval, logging, docs, how tools are loaded | John and you, in `src/` |
| The agent writes poor tools, or doesn't try | John and you: improve what it's told (the `propose_tool` description) or what it can look up (`api_docs`), rather than fixing its Lua by hand |

Long-term direction, for context only, and not to build toward unprompted: the agent proposing changes to the harness itself (human approves, with rollback) → watchers that use no model → several agents. John also wants to work out strategy with the agent, and later use its own strategies as an eval. The full story is in `devlog/` and the tag `v0-archive`. Port pieces from v0 only when a rung needs them; never revive it wholesale.

## Layout

- `src/`: the agent. `cargo run` starts the chat.
  - `main.rs`: startup, the chat loop. `setup.rs`: executor, `.env.local`, Claude client, small helpers.
  - `rcon.rs`: talking to the game. `docs.rs`: `api_docs`.
  - `state.rs` and `state.lua`: the game state sent to the model with every message.
  - `notes.rs`: the agent's notes in `data/notes.md`, sent with the first message of a chat.
  - `lua_tools.rs`: turns each file in `tools/` into a tool the model can call. `self_tools.rs`: proposing new ones, and `/approve`, `/discard` and `/remove`.
  - `input.rs`: one queue for what a human types. `web.rs` and `page.html`: the web page at http://127.0.0.1:4747.
  - `audit.rs`: the action log. `tools_page.rs`: writes `docs/tools.md`.
- `docs/tools.md`: every tool the agent has. Generated: run `cargo run -- --docs` after changing a tool, never edit by hand.
- `tools/`: every game tool, one Lua file each, whoever wrote it. The comments at the top give its description, inputs, what it returns, and access (`read`, `act` or `ask`). The agent's own need `/approve`. The primitives (`spawn_body`, `look`, `find`, `walk_to`, `mine`, `place`, `put`, `take`) act through the agent's own character, kept in the game's `storage.agent_body`.
- The nanocode tour John ran (`examples/`: tools, events, resume, code mode, chat, remote hands) is at the tag `nanocode-tour`.
- `devlog/`: the daily story.
- `.env.local` (gitignored): `NANOCODE_RUNNER_TOKEN`, `FACTORIO_RCON_ADDR`, `FACTORIO_RCON_PASSWORD`.

## Gotchas already hit

**nanocode**
- `nc` on macOS is netcat. The CLI is `~/.cargo/bin/nanocode`.
- `#[tokio::main]` fails (`TokioRuntimeUnavailable`). nanocode runs its own executor; use `setup::exec`.
- `Error: NotPresent` means an env var is missing from `.env.local`.
- The docs lag the code. Check the source under `~/.cargo/git/checkouts/nanocode-*/` and the repo's own examples. Builds change fast, so pin a commit before relying on a feature.
- Through OpenRouter, only the built-in OpenAI models work (`Model::Luna` is the cheapest).
- CLI: pass `--no-tempo-tools`, or the agent gets ~100 paid gateway tools. MCP tools are deferred behind `tool_search`.
- Hands: a library-built hand has no `psh` shell, so use the CLI as the hand. `--runner-mode replace` drops MCP tools.

**Factorio / RCON**
- `/sc <lua>` runs Lua; return data with `rcon.print(...)`, using `helpers.table_to_json(...)` for tables.
- A Lua error comes back as normal text, not a failure, so check for `Cannot execute command`.
- `table_to_json` writes an empty list as `{}`. Parse leniently and test with no players online.
- `game.planets` is userdata: iterate with `pairs`, not `table_size`.
- One RCON call is one instant of game time. A tool that needs time prints `NOT DONE` and is run again (see `src/lua_tools.rs`); each round trip takes about 0.3 seconds.
- +y points **south**. Compute compass directions in the tool, not in the model.
- Tools should report how fresh their data is and refuse stale data.
- Read tools stay read-only. Any action that changes the game must be explicit and visible to John.
