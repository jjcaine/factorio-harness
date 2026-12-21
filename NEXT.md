**Next: build the first action, `say(message)`, as designed in `devlog/2026-12-20.md` ("Design: the first action"). Start by testing whether Code Mode's 10-second yield lets the model carry on before John answers y/n.** Then `mark(x, y, text)` with a position read tool, to design undo and move the gate to one central place.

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
