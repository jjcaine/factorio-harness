# NEXT

**Next action:** John reviews RFC 0001 (memory service) in the HUD Docs tab and approves or marks it up. Then: measure the recall baseline (expected 0/10), build, re-measure (target ≥ 8/10).

## Where we left off (2026-12-19)

- **Running on the home server:** Factorio (Space Age, enemies on), the bridge, the HUD (Play/Chat, Docs, System tabs). The agent chats with live read-only game tools on `gpt-6-luna`, nc build `nanocode-cli-7fa4301`.
- **Game:** ~40 min in. One burner drill, one furnace, one chest. Goal: red science, plus a few gun turrets on the south side; the nearest nest is ~170 tiles south.
- **Designed, not built:** memory service (RFC 0001), tool registry, sandbox world, builder loop (`docs/self-improvement.md`).
- **Open threads:** the agent can't act in the game yet. In chat John asked about mining as a scalable service, letting the agent move and craft (its own player character?), and how it could safely change the harness. All of these go through the builder loop and later RFCs.
- **Not done yet:** read the paper's validation and evaluator-tampering sections before building the builder loop.

## Build order

The order can change once we've played with each step.

- [x] 1. **Live world.** Space Age server with enemies on. Go bridge plus a HUD showing the map, production, power, pollution and attacks.
- [x] 2. **Agent in the HUD.** Chat with `nc` using read-only game tools. (Action tools still to come.)
- [ ] 2a. **Self-improvement foundations** (from `docs/self-improvement.md`): memory service (RFC 0001) → tool registry → sandbox world → builder loop. The agent's first action tools come out of the builder loop.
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
- One owner per connection: a single goroutine holds the game connection and everyone else queues requests to it.
