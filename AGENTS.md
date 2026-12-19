# AGENTS.md

Instructions for any coding agent (nanocode, Claude Code, Codex) working in this repo.

## What this is

A public build of an agent harness that plays Factorio (Space Age, enemies on) alongside a human. The game is a stand-in; the harness patterns are the point. Read `README.md`, then `NEXT.md` (the top line is the current task).

## Rules

- **Public repo.** Never commit secrets, API keys, RCON passwords, server addresses, tailnet hostnames or personal details. Config comes from env vars; `.env*` is gitignored. Put an example in `.env.example`.
- **Go for the bridge** (`bridge/`). Standard library first. One goroutine per job (RCON session, poller, watcher, HTTP server), talking over channels. The author is new to Go: keep code plain, and prefer explicit code over clever code.
- **Lua only for what has to run inside the game** (`mod/`). Keep game logic in Go where possible.
- **Watchers never call a model.** If a rule can be code, it's code.
- **Cheapest model that does the job.** Reach for a stronger model only for diagnosis and planning.
- **Any action that changes the game** (placing, mining, deconstructing) goes through the bridge's action log so the HUD can show it and a human can review it.
- Small commits: `type(scope): summary`, then why.
- At the end of a session: update `NEXT.md` (top line = next action) and append to today's `devlog/` entry.
- **Changes to the harness's architecture start as an RFC** in `docs/rfc-NNNN-<slug>.md`, from `docs/rfc-template.md`. Evidence must be real data with sources; every RFC names a metric with a before value, a target and kill criteria.
