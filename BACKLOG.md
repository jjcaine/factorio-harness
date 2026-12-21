# Backlog

Things we've committed to doing, one line each: what, why, and "before X" when it blocks a step. Ideas we might never do stay in `NEXT.md` under "Parked". Remove an item when it's done (the devlog keeps the story).

## Before `mark`
- **One approval pending at a time, and the model can't move on until John answers.** Code Mode hands control back to the model after about 31s while `say` waits, so a second action's `approve?` prompt could share the terminal and John's `y` could approve the wrong one. (devlog 2026-12-20, "Built: `say`")
- **Move the approval gate out of the tools to one central place** (our own wrapper, or nanocode's `EffectGate`). A gate inside the tool can be skipped by a tool that forgets to ask, or one the harness writes itself.

## Checks still to do
- **Injection check in-game:** while connected, have `say` post a message with quotes and brackets (`he said "hi") game.print("X")`). Expect one `[agent]` line and no separate `X` line.
- **`say` edge cases not yet tested:** typing at a real keyboard; Ctrl-D at the approval prompt (should decline); the RCON server down while approving (should fail and log `ok: false`).
