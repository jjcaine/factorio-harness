---
rfc: NNNN
title: <short imperative title>
status: draft            # draft → proposed → approved | rejected → built → measured
author: <human or agent name + model>
date: YYYY-MM-DD
touches: [<harness part>]  # context-state | agent-control | action-interface | verification-recovery
size: S                  # S: tools/playbooks only · M: bridge code · L: new service or container
decision_by: <who approves>
---

# RFC NNNN: <title>

> **One sentence:** what changes and why, in plain words. If a reader stops here they should know what they're approving.

## The ask

One short paragraph: what the approver is agreeing to. Name what goes live, what it costs (money, risk, time), and what happens if it's rejected.

## Why: the evidence

What we saw that makes this worth doing. **Real data only**: traces, events, chat sessions, error counts, with where each number came from (query, session id, date). No invented numbers; if something hasn't been measured, say "not measured" and how it would be.

| Signal | Value | Source |
|---|---|---|
| | | |

**Diagnosis:** is this a harness bug (bad tool, bad error text, missing data), a missing capability, or a model limit? A model limit is not fixed by changing the harness; say so if that's the honest answer.

## What changes in the architecture

### Before

```mermaid
flowchart LR
  a --> b
```

### After

```mermaid
flowchart LR
  a --> b --> c
```

**New or changed pieces**, one line each: what it is, where it lives, who owns it.

| Piece | Change | Lives in |
|---|---|---|
| | new / changed / removed | |

**Data:** any new table, file, or field. What's stored, how big it gets, whether it's backed up.

## Scope

**In:** the smallest change that tests the idea.

**Out:** things deliberately not done now, so nobody wonders.

## Expected result

What should be different for the human and for the agent once this ships. Concrete: "in a new chat, the agent knows X without being told."

## How we'll measure it

Every RFC names at least one number, its value **before** the change, the target, and how and when it's measured. Same test before and after, on the same inputs.

| Metric | Before | Target | How | When |
|---|---|---|---|---|
| | | | | |

**Kill criteria:** the result that means we roll back.

## Risks and rollback

| Risk | Guard |
|---|---|
| | |

**Rollback:** the exact step that undoes this.

## Possible future improvements

Ideas this opens up, not built now. Each one becomes its own RFC if it's ever worth doing.

---
<details><summary>Technical details</summary>

Files, schemas, endpoints, commands. Everything an implementer needs and an approver can skip.

</details>
