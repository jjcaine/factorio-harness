# NEXT

**Next action:** Play with the HUD open beside the game. Note what's missing or noisy, then pick the first agent tool (step 2).

## Build order

The order can change once we've played with each step.

- [ ] 1. **Live world.** Space Age server with enemies on. Go bridge plus a HUD showing the map, production, power, pollution and attacks.
- [ ] 2. **Agent in the HUD.** Chat with `nc` using the game tools.
- [ ] 3. **Watchers.** Production, power and defense (turret ammo, wall damage, attack direction).
- [ ] 4. **Agent responds to alerts.** Approve or reject its fixes in the HUD.
- [ ] 5. **Solved for good.** Fixes become playbooks; defense lines become blueprints.
- [ ] 6. **Several agents.** One per area or planet, sharing a task board.

## Parked

Ideas that came up mid-build. Not now.

- Live stream of the game plus the HUD.
- Other harnesses (QM, D-Gen) driving the same bridge over MCP.
- `nanoevolve` tuning our prompts and tools.

## Patterns found

One line each, for anything that would carry over to a non-game harness. These feed the blog posts.

- The cheapest observability is a diff: compare consecutive snapshots and you get a timeline with no model.
- The world's memory and the agent's memory are different stores with different owners.
- One owner per connection: a single goroutine holds the game connection and everyone else queues requests to it.
