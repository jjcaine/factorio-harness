# factorio-harness

An agent harness that plays Factorio (Space Age, enemies on) alongside John, built in public in Rust with [nanocode](https://github.com/nanocodexyz/nanocode) used as a library. The game stands in for any system a harness might run. The point is to learn harness primitives one at a time; the patterns become blog posts.

**Start every session by reading `NEXT.md`.** Its top line is the next action.

## How to work with John (this matters more than anything else here)

- **John directs. Never build ahead of him.** Change only what he asked for. If you spot a problem, including an urgent one like a secret about to be committed, say so at the top of your reply and ask. Don't fix it unasked. v0 was torn down because the agent built faster than he could follow.
- **One rung at a time** (see the ladder below). Each rung is a single readable file, and it ends with something he can use while playing. Ideas that come up mid-build go on the parked list in `NEXT.md`, not into the code.
- **If a step adds a moving part** (a service, container, database, protocol or dependency), ask first. For design choices, show 2–3 options as a small table with a recommendation, then wait for his pick.
- **He's new to Rust.** Explain the syntax he's looking at, briefly, as it comes up. Keep code plain: standard library first, explicit over clever.
- **Make the agent visible.** Print every tool call, its input and its result.
- **Test before handing over,** and say what you didn't test (for example, runs that cost money).
- **Not a course:** no quizzes, reading lists or "labs". He asks when he has questions.
- **Cheapest model that does the job,** on OpenRouter API keys (`gpt-6-luna`). Never his Claude or ChatGPT subscription.
- **The repo is public.** Never commit secrets, the RCON password, server IPs (`100.64.*`), tailnet hostnames or personal domains. Those live in the gitignored `PRIVATE.md` and `.env.local`.
- **Devlog** per day in `devlog/YYYY-MM-DD.md`: Built / Learned / Patterns / Open questions, plus "My takeaway (John)" in his words.

## The ladder

| Rung | Build | What it gives in play |
|---|---|---|
| 1 | `examples/rcon.rs`: a plain RCON client (std only, no model) | Prints the evolution factor |
| 2 | Wrap `rcon()` as one `#[nanocode::tool]`, printing calls like `examples/brain.rs` | Ask "what's my evolution?" in plain English |
| 3 | A chat loop around it | A side terminal to chat with while playing |
| 4+ | Chosen by John when he hits a question the agent can't answer | — |

Long-term direction, for context only, and not to build toward unprompted: read-only game tools → actions → the harness proposing changes to itself (human approves, with rollback) → watchers that use no model → several agents. The full story is in `devlog/` and the tag `v0-archive`. Port pieces from v0 only when a rung needs them; never revive it wholesale.

## Layout

- `src/`: the agent. `cargo run` starts the chat.
  - `main.rs`: startup, the chat loop, `/approve`. `setup.rs`: executor, `.env.local`, OpenRouter client, small helpers.
  - `rcon.rs`: talking to the game. `docs.rs`: `api_docs`.
  - `lua_tools.rs`: turns each file in `tools/` into a tool the model can call. `self_tools.rs`: proposing and approving new ones.
  - `audit.rs`: the action log. `tools_page.rs`: writes `docs/tools.md`.
- `docs/tools.md`: every tool the agent has. Generated: run `cargo run -- --docs` after changing a tool, never edit by hand.
- `tools/`: every game tool, one Lua file each, whoever wrote it. The comments at the top give its description, inputs and access (`read`, `act` or `ask`). The agent's own need `/approve`.
- `examples/`: the nanocode tour John ran: `tools`, `events`, `resume`, `code_mode`, `chat`, `brain`/`hand` (remote hands). `examples/common/mod.rs` holds the shared setup: the executor, `.env.local` loading and the OpenRouter client.
- `devlog/`: the daily story.
- `.env.local` (gitignored): `OPENROUTER_API_KEY`, `NANOCODE_RUNNER_TOKEN`, `FACTORIO_RCON_ADDR`, `FACTORIO_RCON_PASSWORD`.

## Gotchas already hit

**nanocode**
- `nc` on macOS is netcat. The CLI is `~/.cargo/bin/nanocode`.
- `#[tokio::main]` fails (`TokioRuntimeUnavailable`). nanocode runs its own executor; use `setup::exec` (`common::exec` in the examples).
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
- +y points **south**. Compute compass directions in the tool, not in the model.
- Tools should report how fresh their data is and refuse stale data.
- Read tools stay read-only. Any action that changes the game must be explicit and visible to John.
