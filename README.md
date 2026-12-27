# factorio-harness

An AI agent you chat with while you play Factorio. It has its own character in your game, so it can walk around, mine and move items. It can also write its own tools, which run only after you approve them.

I'm building it in public to learn how agent harnesses work, one piece at a time. Factorio stands in for any live system an agent might help run. It's written in Rust, with [nanocode](https://github.com/nanocodexyz/nanocode) as a library.

**Status (2026-12-23): early.** Chat, the web page and the game tools work in a real game. The agent can get a body, mine ore and work a furnace; finding things and walking to them is new. It has written three of the tools in use: `nearby_resources`, `available_recipes` and `player_status`.

## What it can do

| | Tools | Asks you first? |
|---|---|---|
| **Read the game** | `evolution` (how strong the biters are), `nearby_resources` (the closest ore patches and water), `available_recipes` (what a player has unlocked), `player_status` (where a player is, and their health). The agent wrote the last three | No |
| **See through its own character** | `look` (what's in reach), `find` (where something is) | No |
| **Act with its own character** | `spawn_body` (appear next to you), `walk_to`, `mine`, `place`, `put` and `take` (move items into and out of buildings) | No. It can also pick up your buildings and take your items |
| **Talk to you in the game** | `mark` and `unmark` (map tags) | No, they can be undone |
| | `say` (post to game chat) | Yes, every time |
| **Remember between chats** | `save_note` and `delete_note` (short notes in `data/notes.md`, which you can edit too) | No |
| **Extend itself** | `api_docs` (search the official Factorio API), `propose_tool` (write a new game tool) | Yes, before each new version can run |

[`docs/tools.md`](docs/tools.md) always has the current list. Every game tool is one Lua file in `tools/`, whoever wrote it. The comments at the top say what it does, what each input means, what comes back, and whether it reads the game, acts on it, or asks you first.

Every message you send also carries a short snapshot of the game: where everyone is, what they carry, what's in reach, nearby enemies and research. `src/state.lua` decides what's in it. The first message of a chat also carries the agent's notes from earlier chats.

Every tool call and its result is printed in your terminal and shown on a local web page, along with what the model was sent. Game tool calls, proposals, approvals and changes to the notes are also logged to `data/actions.jsonl`.

## How it writes its own tools

1. You ask something it has no tool for, like "what's broken in my factory?"
2. It looks up the Factorio API and proposes a small Lua tool. The code is printed for you to read.
3. You can try the draft yourself from the web page, before approving it. It runs in your real game, so read the code first.
4. You type `/approve <name>`. The harness saves the tool in `tools/` and commits it to git.
5. The agent can now run it whenever it's useful. Any change to the code needs a new approval.

To delete a draft, type `/discard <name>`. To delete a tool, type `/remove <name>`: git keeps the old code. You can add a reason after the name, and the agent gets to read it. The web page has buttons for all three.

The model has no tool for any of these, so it can't approve its own work. **Read the Lua before you approve it:** approved tools can do anything to your save.

## Run it

You need Rust, a Claude Pro or Max plan, and a Factorio 2.1 server with RCON (its remote console) turned on. I run it with Space Age.

1. Create `.env.local` in the repo folder. Git ignores it.

   ```
   FACTORIO_RCON_ADDR=host:port
   FACTORIO_RCON_PASSWORD=...
   ```

2. Download the Factorio API docs, which `api_docs` searches. Use your own game version in the URL.

   ```
   curl --create-dirs -o data/docs/runtime-api.json https://lua-api.factorio.com/2.1.28/runtime-api.json
   ```

3. Sign in to Claude. In the repo folder, start nanocode's own CLI (from the [nanocode](https://github.com/nanocodexyz/nanocode) repo), type `/login claude`, and quit when it's done. The login is saved in `data/nanocode/`, which git ignores. The harness never uses Claude Code's own login.

   ```
   NANOCODE_HOME="$PWD/data/nanocode" nanocode --no-tempo-tools
   ```

4. Start chatting, in the terminal or at http://127.0.0.1:4747. An empty line in the terminal quits.

   ```
   cargo run
   cargo run -- "what's my evolution?"
   ```

The harness talks to the game through Lua console commands, and **those turn off achievements for the save.** The model is Claude Opus 5.5, and it counts against your Claude plan's limits. nanocode presents itself as Claude Code on this login, so using it may carry some risk for your account.

## Dev environment

The Rust version is set in one place, [`rust-toolchain.toml`](rust-toolchain.toml). There are two ways to get it:

- **With Nix:** `nix develop` opens a shell with that exact toolchain (cargo, clippy, rustfmt, rust-analyzer), built by [`flake.nix`](flake.nix) and pinned in `flake.lock`. With [direnv](https://direnv.net) and nix-direnv, run `direnv allow` once and the shell loads whenever you `cd` into the repo.
- **With rustup:** nothing to do. rustup reads `rust-toolchain.toml` and installs the same version the first time you run `cargo` here.

In VS Code, the [direnv extension](https://marketplace.visualstudio.com/items?itemName=mkhl.direnv) gives rust-analyzer and the debugger the same shell. `.vscode/settings.json` points the debugger at Apple's Command Line Tools, because on macOS the Nix shell's SDK doesn't include `debugserver`.

## How it fits together

```
you ──> main.rs (chat loop, adds the game state) ──> model, on your Claude plan
           │                                         │ calls tools
           │ /approve              ┌─────────────────┘
           │                       ├──> docs.rs ─────> Factorio API docs
           ▼                       ├──> self_tools.rs ──> drafts, waiting for you
        tools/*.lua ──> lua_tools.rs <──┘
                            │
                            ▼
                         rcon.rs ──> Factorio
```

| Path | What's there |
|---|---|
| `src/` | The agent and its web page (`page.html`). Each Rust file starts with a line saying what it's for |
| [`docs/tools.md`](docs/tools.md) | Every tool the agent has, generated from the code |
| `tools/` | The game tools, one Lua file each |
| `devlog/` | The story so far, day by day: what I built, decided and learned |
| [`NEXT.md`](NEXT.md) | What's done, what's next and what's parked |
