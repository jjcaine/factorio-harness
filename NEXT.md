**Next: rung 4+, chosen by John.** Play with `cargo run --example ask` in a side terminal; the next rung is the first question it can't answer. Changing the game is allowed later, but only through approved tools, and that needs a design first.

## Done
- Rung 1: `examples/rcon.rs`, a std-only RCON client. `cargo run --example rcon` printed `evolution factor: 0.064309998166895` (2026-12-20).
- Rung 2: `examples/ask.rs`, one read-only `evolution(planet)` tool. `cargo run --example ask -- "what's my evolution?"` answered "about 7.18%" (2026-12-20).
- Rung 3: `examples/ask.rs` is now a chat loop (one agent, remembers earlier turns). Sessions are stored in `data/nanocode/` via `.cargo/config.toml` (2026-12-20).

## Parked (not now)
- Resume a chat session across runs (`runtime.open_session(id)`, as in `examples/resume.rs`). Decide how to pick the session and when to start fresh; old answers go stale.
- Move the session store from `data/nanocode/gates.sqlite` to Postgres (via `.durability(...)` with its own store).
- Move from the Mac to Arca (v0's "nothing runs on John's Mac" rule). John's call, later.
- Before any self-modifying loop: the agent's session logs must sit outside its write scope, and the harness must never control its own permissions, grader or audit logs (*Harnesses That Improve Themselves*, arXiv 2611.22299).
- Live-streaming the game plus the agent's view; other harnesses driving the game over MCP; `nanoevolve` tuning prompts; the agent as an in-game character.
