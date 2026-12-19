# NEXT

**Next action:** Chat with the agent while playing. Note where it's wrong or useless, then pick its first action tool (behind an approve button).

## Build order

The order can change once we've played with each step.

- [x] 1. **Live world.** Space Age server with enemies on. Go bridge plus a HUD showing the map, production, power, pollution and attacks.
- [x] 2. **Agent in the HUD.** Chat with `nc` using read-only game tools. (Action tools still to come.)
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
- Docs served by the system itself, beside live numbers from it, stay true longer than a wiki.
- Give the agent one door into the world (MCP through the bridge) and log every knock.
- One owner per connection: a single goroutine holds the game connection and everyone else queues requests to it.
