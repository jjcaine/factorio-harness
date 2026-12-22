# Backlog

Things we've committed to doing, one line each: what, why, and "before X" when it blocks a step. Ideas we might never do stay in `NEXT.md` under "Parked". Remove an item when it's done (the devlog keeps the story).

## Checks still to do
- **Injection check in-game:** while connected, have `say` post a message with quotes and brackets (`he said "hi") game.print("X")`). Expect one `[agent]` line and no separate `X` line.
- **`say` edge cases not yet tested:** typing at a real keyboard; Ctrl-D at the approval prompt (should decline); the RCON server down while approving (should fail and log `ok: false`).
