**Next: at http://127.0.0.1:4747, ask "craft a stone furnace and place it near you". The agent should `take` stone from the chest, `craft` and `place`. If that works, `/discard craft_recipe` (the agent's own draft, which crafts with a human's character).**

## Done
- Rung 1: `examples/rcon.rs`, a std-only RCON client. `cargo run --example rcon` printed `evolution factor: 0.064309998166895` (2026-12-20).
- Rung 2: `examples/ask.rs`, one read-only `evolution(planet)` tool. `cargo run --example ask -- "what's my evolution?"` answered "about 7.18%" (2026-12-20).
- Rung 3: `examples/ask.rs` is now a chat loop (one agent, remembers earlier turns). Sessions are stored in `data/nanocode/` via `.cargo/config.toml` (2026-12-20).
- First action: `say(message)` posts to game chat after John types `y`; every proposal is logged to `data/actions.jsonl` (2026-12-20).
- Undo: `position()`, `mark(planet, x, y, text)` and `unmark(id)` in `examples/ask.rs`. No approval, because a tag can be removed. John marked and unmarked "Oh hi mark" through the chat (2026-12-22).
- Self-made tools: the agent looks up the Factorio API (`api_docs`), proposes a Lua tool (`propose_tool`), and can run it (`run_tool`) only after a human types `/approve <name>`, which commits it to `tools/`. Tested without the model; not yet tried in a real chat (2026-12-22).
- Refactor: `examples/ask.rs` became the main program, split by job into `src/`. Start it with `cargo run`. Older entries above still say `examples/ask.rs` (2026-12-22).
- Docs for humans: `docs/tools.md` is generated from the tool definitions (`cargo run -- --docs`, and after every `/approve`); the architecture overview is at the top of `src/main.rs` (2026-12-22).
- One kind of game tool: each is a Lua file in `tools/` with its description, inputs and access at the top. `list_tools` and `run_tool` are gone; approved tools appear to the model mid-chat (2026-12-22).
- Removed `examples/`: the agent no longer used it. It's at the tag `nanocode-tour`, including `brain.rs` and `hand.rs` (running tools on another machine) (2026-12-22).
- Web page at http://127.0.0.1:4747: chat, a timeline of what the model is sent, says and calls, the tools and the waiting drafts. John tried it and called it "really primitive, but that's all we need for right now" (2026-12-23).
- Run form: click a tool or a draft on the web page to run it yourself, without the model. "Send to agent" puts the result and the code in the chat box. Tested in the game with throwaway drafts; not yet with a real one (2026-12-23).
- The chat pane formats the model's Markdown, with a small formatter in `src/page.html` and no library. Tested on all 37 past messages (2026-12-23).
- Tool files explain each input and say what comes back (`-- returns:`). The model reads all of it, and new proposals without it are refused. Our five tools are updated; the agent has re-proposed `available_recipes`, with good explanations (2026-12-23).
- `/discard <name>` deletes a draft and `/remove <name>` deletes a tool, with an optional reason the agent gets to read. The web page has buttons that fill in the command. Tested in a clone; not yet in a real chat (2026-12-23).
- Game state push: every message to the model starts with a short snapshot of the game (`src/state.lua`), shown in the terminal and on the web page. Tested against the live game with a stand-in player; not yet with a real player online or a real model answer (2026-12-23).
- Primitives, rung 1: `spawn_body`, `mine`, `place`, `put` and `take`, written by hand as examples. The agent has its own character, and the game state shows its body, inventory and the buildings it can reach. Tested in the live game by running the Lua directly. The model has used `spawn_body` and `mine`; not yet the others (2026-12-23).
- `look`: what's around the agent's body now, with coordinates, contents and status. Added because on its first real run the model mined 10 ore, then couldn't find the furnace: the game state was from before it had a body (2026-12-23).
- Primitives, rung 2: `find` (coordinates of anything within 250 tiles) and `walk_to`. A tool that needs game time prints `NOT DONE` and the harness runs it again until it's finished (`send_to_game` in `src/lua_tools.rs`). Tested in the live game, including getting stuck at water; not yet by the model (2026-12-23).
- Primitives, rung 3: `craft`. Waits like `walk_to`, up to 20 seconds, then cancels what's left. Tested in the live game by running the Lua directly, with the time limit tested at 3 seconds; not yet through the harness or by the model (2026-12-23).

## Parked (not now)
- Waiting drafts: `gather_iron_ore` works, but `ground_remaining` means loose items on the ground, not ore left in the patch.
- After each action, send the model only what changed (inventory, ore), measured by the harness and not by the tool.
- `craft` gives up after 20 seconds (`LONGEST` in `tools/craft.lua`), and the harness after 30 (`send_to_game`). Fine early on; probably too short past the early game, for big batches and slow recipes.
- `set_recipe`, once the agent has an assembler. Mining at real hand speed. After that: how to save a sequence as a tool, since one Lua call can't wait for game time to pass.
- The server's `far-reach` mod gives players 123 extra tiles of reach. The agent's character has the normal reach (10, or 2.7 for ore).
- The agent testing its own drafts (`try_draft`).
- `walk_to` goes in a straight line. Pathfinding (`LuaSurface.request_path`) answers through an event, which needs more thought.
- If the harness quits in the middle of a walk, the character keeps walking until something stops it.
- `propose_tool` doesn't tell the agent about `NOT DONE` yet, so its own tools can't wait for game time.
- A separate test save for trying drafts. Today they run in the real game, and `read` is only the draft's own claim.
- The agent can't read the source of existing tools, so in a new chat it can't easily fix one it wrote earlier.
- nanocode also gives the agent sub-agent tools (`spawn_agent` and others) we never asked for. Find out whether they can be turned off.
- Strategy: John develops it with the agent; later the agent works out its own, which could serve as an eval (the game keeps score: science per minute, time to the next research, deaths).
- If `gpt-6-luna` writes poor Lua, use a stronger model just for writing tools.
- Tests (2026-12-22). Start with `lua_escape`, `parse` and `check` in `src/`: free, no game needed. Game tools can now be tested live by calling `run` in `src/lua_tools.rs`, without the model.
- A tool that lists the agent's tags: after a restart the model no longer knows their ids, so it can't `unmark` them.
- The central approval gate (punted 2026-12-22, until it bites us): move approval out of the tools to one place, with one approval pending at a time (Code Mode hands control back after ~31s while `say` waits). Cheapest way in: our own `gated(tool)` wrapper plus a lock. nanocode's "holds" are the only option where the model truly waits, but they aren't exported from the `nanocode` crate.
- Resume a chat session across runs (`runtime.open_session(id)`, as in `examples/resume.rs` at the tag `nanocode-tour`). Decide how to pick the session and when to start fresh; old answers go stale.
- Move the session store from `data/nanocode/gates.sqlite` to Postgres (via `.durability(...)` with its own store).
- Move from the Mac to Arca (v0's "nothing runs on John's Mac" rule). John's call, later.
- The reviewer (on branch `reviewer`, shelved 2026-12-22): a personal tool, not part of the harness. Open: the prompt gives `reject` for an unplanned dependency (should be `needs eyes`); build output shows `/private<checkout>` on macOS; `nanocode-observability` should move to `[dev-dependencies]`.
- When a builder exists: its proposals must bring their own evidence (test output, a run transcript) for the reviewer to check against the diff, and their builds need a sandbox (devlog 2026-12-21, decisions 9 and 10).
- Before any self-modifying loop: the agent's session logs must sit outside its write scope, and the harness must never control its own permissions, grader or audit logs (*Harnesses That Improve Themselves*, arXiv 2611.22299).
- Live-streaming the game plus the agent's view; other harnesses driving the game over MCP; `nanoevolve` tuning prompts; the agent as an in-game character.
