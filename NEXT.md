# NEXT

**Next action:** John approves the first agent-made change (System tab "version" row) in the HUD Changes tab. That is the first live test of deploy + rollback. Then ask the agent, in the HUD, for its next improvement (candidates: take the hand offline, add a smoke test to the gate).

**Today's goal (2026-12-20):** work in the harness, on the harness. Done when John asks the builder for a change in the HUD, sees the diff and check results, clicks Approve, and it goes live with health check + rollback, with no Hermes in the loop. Built as a thin loop: one agent, shell in a hand container ✅ · gate (protected paths, gofmt/vet/build) ✅ · Changes tab ✅ · supervisor deploy + rollback ✅ (untested until the first approve).

## Where we left off (2026-12-20)

**The key realization:** nanocode already gives us about half of a harness that can improve itself. The smallest set that lets this harness work on itself is four pieces, and they're all ours to build. Once they exist, memory, the tool registry and the sandbox stop being hand-built and become RFCs the harness builds itself.

| Primitive | nanocode provides (verified 2026-12-20) | We build |
|---|---|---|
| Agent loop | model + tool calls, retries, context compaction | – |
| Session log + resume | durable sessions, `-r`, `nc sessions` (the agent can read its own past chats with its shell) | search across sessions, distilled memory (RFC 0001) |
| Standing instructions | `AGENTS.md` every session | its content |
| Procedures | skills from `.agents/skills/` every session | a propose + approve path for skills |
| Edit + shell | `apply_patch`, `exec_command`, background jobs | a **writable** repo copy (today it's read-only) |
| Subagents | spawn / wait / message / close | – |
| Tool plugging | MCP client via `mcp.json` | the tools (the bridge) |
| Own UI | `nc` terminal UI | – |
| **Not in nc** | no fact memory, no pre-tool hooks or approvals, no per-tool metrics, no sandbox | memory, gates, traces, sandbox |

**RFC 0002 scope (the bootstrap):**
1. A writable git worktree of the repo plus the Go toolchain inside the bridge container.
2. A `check` command: gofmt, go vet, build, a smoke test against the live game; refuses protected paths (gates, approval code, `agent/`, `infra/`).
3. Deploy with a health check and automatic rollback to the previous binary.
4. A HUD **Changes** tab: the RFC, the diff and the check results, with Approve / Reject. Approved changes are committed under the builder's own git identity and pushed.
5. A **builder** chat mode on a stronger model (`gpt-6.1-terra`), separate from the player agent (`gpt-6-luna`).

Decided: bootstrap before memory, so the harness builds its own memory and John can work in it directly (HUD chat or `nc` in the container) without Hermes.

**State:**
- Running: Factorio (Space Age, enemies on), the bridge, the HUD (Play/Chat, Docs, System). Agent chat with read-only game tools works.
- Game: ~2h in, barely started (1 burner drill, 1 furnace). Evolution 2.75%. Nearest nest ~170 tiles south.
- RFC 0001 (memory) is back in **draft**: its evidence was corrected (transcripts do carry over; distilled memory doesn't).
- Still to do before the builder loop proper: read the paper's validation and evaluator-tampering sections (arXiv 2611.22299).

## Build order

The order can change once we've played with each step.

- [x] 1. **Live world.** Space Age server with enemies on. Go bridge plus a HUD showing the map, production, power, pollution and attacks.
- [x] 2. **Agent in the HUD.** Chat with `nc` using read-only game tools. (Action tools still to come.)
- [x] 2a. **The change loop:** the agent edits in its hand → Changes tab → Approve → gate → deploy with rollback.
- [ ] 2b. **Self-improvement foundations** (from `docs/self-improvement.md`): memory service (RFC 0001) → tool registry → sandbox world → builder loop. The agent's first action tools come out of the builder loop.
- [ ] 3. **Watchers.** Production, power and defense (turret ammo, wall damage, attack direction).
- [ ] 4. **Agent responds to alerts.** Approve or reject its fixes in the HUD.
- [ ] 5. **Solved for good.** Fixes become playbooks; defense lines become blueprints.
- [ ] 6. **Several agents.** One per area or planet, sharing a task board.

## Parked

Ideas that came up mid-build. Not now.

- Live stream of the game plus the HUD.
- Other harnesses (QM, D-Gen) driving the same bridge over MCP.
- `nanoevolve` tuning our prompts and tools.
- The agent as its own player character in the game (move, craft), versus acting through scripts.

## Patterns found

One line each, for anything that would carry over to a non-game harness. These feed the blog posts.

- The cheapest observability is a diff: compare consecutive snapshots and you get a timeline with no model.
- The world's memory and the agent's memory are different stores with different owners.
- Docs served by the system itself, beside live numbers from it, stay true longer than a wiki.
- Give the agent one door into the world (MCP through the bridge) and log every knock.
- The agent edits a copy, never the running harness: copy → checks → human approval → swap, with rollback.
- A sandbox tests tools, not plans; plans get a forecast label.
- Every change starts as an RFC with real evidence, a measured baseline and kill criteria.
- A tool says how fresh its data is and refuses when it's stale; silent stale data is worse than an error.
- Separate "where the agent writes" from "what goes live." Get approval + rollback right and the sandbox can start crude; tighten it as the stakes rise.
- Protect paths twice: where the files live (read-only mount) and where changes are judged (the diff). Either alone has a hole.
- Keep the build log inside the thing being built (HUD Journal tab).
- One owner per connection: a single goroutine holds the game connection and everyone else queues requests to it.
