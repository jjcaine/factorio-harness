---
rfc: 0001
title: Give the agent a memory that survives between chats
status: draft (revised 2026-12-20: evidence corrected)
author: Penelope (by hand; the builder loop doesn't exist yet)
date: 2026-12-19
touches: [context-state]
size: M
decision_by: John
---

# RFC 0001: Give the agent a memory that survives between chats

> **One sentence:** add a small memory service to the bridge so the agent can save what it learns (facts about the world, lessons about itself, procedures) and find it again in a later chat, instead of starting from zero every time.

## The ask

Approve adding one SQLite table and three tools (`memory_write`, `memory_search`, `memory_list`) to the bridge, plus a Memory tab in the HUD where you can read, edit and delete anything it saved. Cost: about one sitting to build, no extra money (it runs on the existing model and database). If rejected, the agent keeps forgetting everything when you click "new chat," and every later piece (playbooks, the builder loop) has nowhere to store what it learns.

## Why: the evidence

| Signal | Value | Source |
|---|---|---|
| Chat sessions so far | 4 sessions, 8 messages | `nc sessions --all`, 2026-12-19 |
| Agent tool calls | 9 (`game_overview` 4, `find_resources` 4, `harness_status` 1) | bridge event timeline, kind `agent` |
| Tools that save anything | **0** | the MCP tool list (`game_overview`, `game_events`, `find_resources`, `harness_status`) is all read-only |
| Your messages asking the agent to *do* or *keep* something | 4 of your last 5 in session `01a29008` ("make it a service we can scale," "take action in the game," "move and craft," "manipulate the harness itself") | session `01a29008-171e…` transcript |
| What carries over between chats today | **Raw transcripts only.** The agent has a shell and can run `nc sessions` to list and read every past session; it did so when asked (2026-12-20). But nothing tells it to, there's no search across them, and nothing distills "what did we learn" out of them. Plus `AGENTS.md` and `.agents/skills/`, which nc loads every session but which only a human edits today. | probe of the live agent's tool list and an `nc sessions` call, 2026-12-20; nc source `core/home` |
| A mistake worth remembering | the agent said the nest was **north** when it was **south** (Factorio's +y is south) | chat on 2026-12-19, fixed in the tool in commit `bce8e04` |

**Diagnosis: missing capability, narrower than first written.** *Correction (2026-12-20): the first draft said nothing carries over. That was wrong: nc keeps every transcript and the agent can read them with its shell.* What's missing is *distilled* memory: a transcript is everything said, in order; a memory is the one line worth keeping ("nests are south"). Rereading old transcripts every chat costs tokens and scales badly. nc also loads skills from `.agents/skills/` every session, which is the natural home for playbooks, so this RFC should store facts and lessons and leave procedures to skills. This is the paper's *context and state* part: the harness has working memory (the session) but no experiential memory.

## What changes in the architecture

### Before

```mermaid
flowchart LR
  you([you]) -- chat --> nc[nc session<br/>working memory only]
  nc -- read-only tools --> bridge[bridge]
  bridge --> game[(game)]
  agentsmd[AGENTS.md<br/>human-edited] --> nc
```

### After

```mermaid
flowchart LR
  you([you]) -- chat --> nc[nc session<br/>working memory]
  nc -- game tools --> bridge[bridge]
  nc -- memory_write / search / list --> mem[(memories table<br/>experiential memory)]
  bridge --> game[(game)]
  mem -- top memories, size-capped --> brief[MEMORY.md<br/>written before each chat]
  brief --> nc
  agentsmd[AGENTS.md] --> nc
  you -- read / edit / delete --> tab[HUD Memory tab] --> mem
```

| Piece | Change | Lives in |
|---|---|---|
| `memories` table + full-text index | new | `harness.db` (bridge, already backed up nightly) |
| `memory_write`, `memory_search`, `memory_list` | new MCP tools, built-in Go | `bridge/memory.go` |
| `MEMORY.md` | new, rewritten by the bridge before each chat turn | agent's nc home |
| Memory tab | new HUD tab | `bridge/hud/index.html` |
| Timeline | every memory write shows up as an event | existing |

**Data:** one row per memory: `kind` (fact, lesson, playbook), title, body, tags, which session and game tick wrote it, status (active, superseded, archived), and use counts. Editing writes a new row and marks the old one superseded, so nothing is silently lost. Expected size: kilobytes. Covered by the existing hourly export and nightly backup.

## Scope

**In:**
- Facts and lessons: the agent writes them freely; each one appears on the timeline.
- Search by words and tags; list by kind.
- Before each chat, the bridge writes the 20 most-used active memories (capped at ~1,500 tokens) into `MEMORY.md`; everything else is found by searching.
- Memory tab: read, edit, delete.
- One line added to `agent/AGENTS.md`: check memory before answering, save what you learn.

**Out (on purpose):**
- **Playbooks.** They change behavior, so they need an approval flow. That's RFC 0003, with the Changes tab.
- Semantic (embedding) search. Word search first; add embeddings only if the measurement shows recall misses.
- Automatic merging of duplicates. Done by hand in the Memory tab until the builder exists.

## Expected result

- In a **new** chat, the agent already knows what earlier chats established ("nests are south," "we're going for red science," "you prefer short answers") without being told again.
- The agent's own mistakes stick: a lesson it saves once shapes later answers.
- You can see, fix or delete exactly what it remembers.

## How we'll measure it

**Recall test** (fixed, run before and after on the same game save): in chat A, state 10 facts in conversation (goals, preferences, places). Click "new chat." In chat B, ask 10 questions that depend on them. Graded by hand.

| Metric | Before | Target | How | When |
|---|---|---|---|---|
| Cross-chat recall | expected 0 / 10, **to be measured** before building | ≥ 8 / 10 | the recall test above | before build, then right after |
| Wrong or stale memories used | — | 0 in the test | read the replies and the memories they cite | right after |
| Prompt size added per turn | 0 tokens | ≤ 1,500 tokens | size of `MEMORY.md` | every turn, shown on the System tab |
| Memories written per chat | 0 | 1–5 (more = noise) | count of memory events per session | after a week of play |
| Memory read rate | — | ≥ 50% of memories read at least once in a week | `uses` column | after a week of play |

**Kill criteria:** recall stays below 5 / 10, or the agent repeats a wrong memory after you've corrected it. Then we roll back and rethink the design rather than tune the prompt.

## Risks and rollback

| Risk | Guard |
|---|---|
| Memory bloat: it saves everything and the useful parts drown (the paper's "prompt bloat") | size-capped `MEMORY.md`; the write-rate and read-rate metrics above; you can delete in the HUD |
| It saves something wrong and repeats it confidently | every memory names the session and game time that wrote it; world facts are marked with their tick so old ones look old; editing supersedes |
| Stale world facts (the factory changes) | facts carry their game tick; `AGENTS.md` tells the agent to re-check live tools for anything about the current state |
| A memory tries to rewrite the agent's own rules | memories can't change `AGENTS.md`, tools or permissions; they're plain text it reads |

**Rollback:** remove the three tools from the MCP tool list and stop writing `MEMORY.md`. The table stays, untouched, so nothing is lost.

## Possible future improvements

- **Playbooks with approval** (RFC 0003): procedures that change behavior, approved in a Changes tab.
- **Builder upkeep:** the builder agent merges duplicates and archives memories nobody uses.
- **Embedding search** if word search misses in the recall test.
- **Memory per role:** separate memories for the operator and the builder once both exist.
- **Shared with other harnesses:** the same memory tools over MCP, so another harness (QM, D-Gen) can read what this one learned.

---
<details><summary>Technical details</summary>

```sql
CREATE TABLE memories (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('fact','lesson','playbook')),
  title TEXT NOT NULL, body TEXT NOT NULL, tags TEXT NOT NULL DEFAULT '',
  source_session TEXT, source_tick INTEGER, created_at INTEGER NOT NULL,
  status TEXT NOT NULL DEFAULT 'active', supersedes INTEGER REFERENCES memories(id),
  uses INTEGER NOT NULL DEFAULT 0, last_used INTEGER);
CREATE VIRTUAL TABLE memories_fts USING fts5(title, body, tags, content='memories', content_rowid='id');
```

- Tools are built-in Go in `bridge/memory.go` and registered next to the game tools in `bridge/mcp.go`. `playbook` writes are refused in this RFC.
- The session id reaches the tool through the chat runner (the bridge knows which nc session it started).
- `MEMORY.md` is written into `/data/nc/` before each `nc exec`; `agent/AGENTS.md` references it.
- HUD endpoints: `GET /api/memories`, `PUT /api/memories/{id}`, `DELETE /api/memories/{id}` (archives, doesn't delete the row).

</details>
