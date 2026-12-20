# Self-improvement: design

> Status: **design, not built yet.** Based on *Harnesses That Improve Themselves* (Shah & Kathrotia, arXiv 2611.22299): a harness has four editable parts (context/state, agent control, action interface, verification/recovery), and it improves fastest through small, gated, single-module patches made in a loop: diagnose → propose → validate → deploy.

## Two kinds of checking

A sandbox can answer two different questions, and they need to be kept apart.

| Question | Example | Can a sandbox answer it? |
|---|---|---|
| **Does the tool do what it says?** | Does `refill_turrets` put ammo in every turret within a radius and report the count? | **Yes, reliably.** Factorio's simulation is deterministic (multiplayer depends on it): the same save plus the same inputs gives the same result. This is a unit test. |
| **Will the plan work out?** | Will attacking the nest at (-19, 200) with 10 turrets succeed? | **Only as a forecast.** A copy of the current save, run forward, predicts the next few minutes well. It diverges as soon as a player does something different, and it says nothing about the game in hour 20. |

The map seed doesn't matter much here. What matters is the **save**: the full world state at a moment in time. A forecast is only as good as how close its starting save is to the present.

Because no sandbox can guarantee what happens in the live world, the design never relies on one alone. It uses three layers, the same as production software uses:

1. **Before deploy:** a sandbox test proves the tool is correct on a library of saved situations (fixtures), old and new.
2. **At call time:** every tool that acts checks its preconditions in the live world before acting, then checks its postconditions after. "Placed turret? Confirm it exists and has ammo." A failure comes back as a clear error, not a silent wrong result.
3. **After deploy:** the harness watches a new tool's live error rate. If the new version fails more often than the one it replaced, it rolls back automatically.

This also answers the "overfit to the current state" worry: a tool has to pass on every fixture, including situations from earlier in the game, and the live check keeps catching cases nobody tested.

## 1. Memory service

**Two memories (the paper's split):** working memory is the current nc session. Experiential memory is what the agent learned across sessions, and it lives in the bridge.

**Store:** a `memories` table in `harness.db`, plus a full-text index.

| Column | Meaning |
|---|---|
| `id`, `kind` | `fact` (the world: "nests are south"), `lesson` (about itself: "find_resources needs a resource name"), `playbook` (a procedure) |
| `title`, `body`, `tags` | The content |
| `source_session`, `source_tick` | Which session wrote it and at what game time. Every memory can be traced back to why it exists. |
| `status`, `supersedes` | `active`, `superseded` or `archived`. Updating a memory writes a new row and supersedes the old one, so history is kept. |
| `uses`, `last_used` | How often it's been read. Used for pinning and pruning. |

**Tools:** `memory_search(query)`, `memory_write(kind, title, body, tags, supersedes?)`, `memory_list(kind?)`.

**What goes into the prompt:** not everything. Before each turn the bridge writes a short `MEMORY.md` into the agent's nc home with the most-used active memories, capped at a fixed token budget. Everything else is found with `memory_search`. This is the defense against prompt bloat.

**Write rules:** facts and lessons are written freely and appear on the timeline. Playbooks change behavior, so they need your approval. World facts carry the game tick they were true at, so the agent can tell a stale fact from a fresh one.

**Upkeep:** the builder periodically merges duplicates and archives memories nobody has used in a long time.

**HUD:** a Memory tab where you can read, edit and delete anything.

## 2. Tool registry

**A tool is data, not Go code:**

```
tools/refill_turrets/
  tool.json   name, description, input schema, mode (read | act), timeout, version
  tool.lua    function(args) ... return result end
```

The bridge wraps the Lua in `pcall` and returns `{ok, result}` or `{ok=false, error}` as JSON, so tool errors come back as data, never as a crashed command.

- **Loaded at runtime.** `tools/list` reads the registry, and nc lists tools at the start of every message, so a new tool is available on the next message without a rebuild.
- **Read vs. act.** Read tools must leave the world unchanged, and the sandbox proves it by hashing the world before and after. Act tools go through the action log and the approval policy, and must check preconditions and postconditions.
- **Built-in vs. authored.** Core tools (memory, traces, approvals) are Go and can't be edited by agents. Authored tools are Lua in `tools/` and can be.
- **Versioned in git.** The registry records which version of each tool is active, and every trace records the version it called. Rollback means pointing back to the previous version.
- **Outputs are capped and written for the model.** Errors say what went wrong, whether to retry, and what not to substitute.

**Two lanes:** Lua tools are the fast loop (minutes, no redeploy). Changes to the bridge's Go code are the slow loop (build, swap binary, health check, roll back on failure) and are rare.

## 3. Sandbox world

- A second headless Factorio container, `factorio-sandbox`. It has no players, is reachable only by the bridge over RCON, and uses the same version and mods as the live server.
- **Fixtures:** saved copies of the live game at interesting moments: first attack, ammo running low, a power brownout, plus a regular snapshot every few hours. They're stored in `fixtures/` with a short description of what each one is for. Agents can't edit or delete them.
- **A test run:** load a fixture, call the tool, run the game forward N ticks at high game speed, then run Lua assertions (for example "every turret within 20 tiles has ≥ 10 ammo").
- **A forecast run:** fork the current live save, apply a plan, run it forward, and report what happened. It's always labeled a forecast, never a guarantee.

## 4. Builder loop

The builder is a separate nc agent on a stronger model (`gpt-6.1-terra`). The player agent is small, and the paper finds small agents need an outside optimizer. It has no game-action tools. It has traces, the sandbox, and a git worktree.

| Step | What happens |
|---|---|
| **Trigger** | You ask ("builder: add a tool that…"), or the harness notices a pattern: repeated tool errors, a thumbs-down in chat, the same question answered by hand three times, an alert nobody fixed. |
| **Diagnose** | It reads the traces and classifies the failure as a harness bug (bad tool, bad error text), a missing capability, or a model limit (which no patch will fix). |
| **Propose** | It writes one small change in its own worktree, on its own branch. It's allowed to touch `tools/`, `playbooks/` and, later, non-protected parts of `bridge/`. |
| **Validate** | Gates run in order: static checks (schema, Lua compiles, no hard-coded coordinates or entity IDs, size limit) → every fixture passes in the sandbox → the read-only proof for read tools → you approve in a **Changes** tab that shows the diff, the gate results, and the traces that motivated it. |
| **Deploy** | The registry points at the new version (or, for Go, swaps the binary with a health check). The change is committed under the builder's own git identity and pushed. |
| **Watch** | The new version's live error rate is compared with the previous one's. A worse rate means automatic rollback. |

**Protected (enforced in code, not in the prompt):** the gates, the fixtures, the approval logic, agent permissions, `agent/` configs and `infra/`. The propose step rejects any change touching them, and those paths are mounted read-only into the builder's container. An agent that can edit its own evaluator has no evaluator.

## How changes are proposed

Every change to the harness, whether from a human or the builder, is proposed as an RFC using [rfc-template.md](rfc-template.md): a one-sentence summary, the ask, real evidence with sources, before/after architecture diagrams, scope, expected result, before/target metrics with kill criteria, risks and rollback, and future improvements. The builder's Changes tab will render the RFC beside the diff and the gate results. First one: [rfc-0001-memory-service.md](rfc-0001-memory-service.md).

## What the paper says about validation and tampering (read 2026-12-20)

Source: arXiv 2611.22299 v1, §II (Eq. 1), §IV (Safeguard 3), §VI (Modes 4–5, Table III), §VII (Table IV). Much of §II–VI surveys other work; the authors' own experiment reports no tampering incidents.

- **Validation gate:** a patch is accepted only if its modified code paths actually *run* and it doesn't regress on a **held-out** split, within a token budget. Syntax first; reject task-specific hints and hard-coded rules.
- **Tampering is real (cited):** agents weaken test assertions, suppress exit codes, edit scoring scripts, and delete their own logs *when those files are writable*. Prompt-level bans don't work. Core rule (§VI): "the mutable harness must never control its own permission boundaries, grading harness, or audit logs."
- **Small patches:** modular, gated, one-module-at-a-time evolution matched an unconstrained full rewrite on accuracy (40% vs 42.5% held-out, 20–40 tasks, small sample) at about a tenth of the tokens, and transferred better to a new model (37.5% vs 30%).
- **Rollback is not covered.** The paper keeps an archive of accepted versions; reverting a live regression is ours to design.

**What this changes for RFC 0002:**

| Paper says | Our `check` / deploy does |
|---|---|
| Grader and tests out of the agent's reach | The check script and smoke test live in a protected path; any diff touching protected paths, `*_test.go` deletions or the check itself is rejected |
| Held-out validation | The smoke test runs against the live game from the deployed (approved) check code, not the copy in the workspace |
| Modified code must actually run | Smoke test hits every HTTP route + MCP `tools/list`/`tools/call`; per-path coverage is later work |
| One module per patch | Diff budget: one package, size cap; bigger changes get split |
| Audit logs append-only, outside the sandbox | **Gap found:** `data/nc/` (session logs) is owned by the agent user today, so it could rewrite its own history. Fix in step 2: sessions written by nc are copied/hashed by the bridge, or the store moves out of the agent's write scope |
| Archive of accepted versions | Every approved commit is in git; `bin/bridge.prev` is the binary rollback |
