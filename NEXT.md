**Next: rung 3. A chat loop around `examples/ask.rs`, so John has a side terminal to chat with while playing.** John chooses how to build it (he types / Claude writes and they read / a mix).

## Done
- Rung 1: `examples/rcon.rs`, a std-only RCON client. `cargo run --example rcon` printed `evolution factor: 0.064309998166895` (2026-12-20).
- Rung 2: `examples/ask.rs`, one read-only `evolution(planet)` tool. `cargo run --example ask -- "what's my evolution?"` answered "about 7.18%" (2026-12-20).

## Parked (not now)
- Move from the Mac to Arca (v0's "nothing runs on John's Mac" rule). John's call, later.
- Before any self-modifying loop: the agent's session logs must sit outside its write scope, and the harness must never control its own permissions, grader or audit logs (*Harnesses That Improve Themselves*, arXiv 2611.22299).
- Live-streaming the game plus the agent's view; other harnesses driving the game over MCP; `nanoevolve` tuning prompts; the agent as an in-game character.
