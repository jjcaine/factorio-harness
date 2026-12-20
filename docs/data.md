# Data: what we keep, where, and how it's backed up

The live numbers for everything on this page are on the HUD's **System** tab (`/api/system`), and the agent can read them with the `harness_status` tool.

## What's stored

All of it lives in one directory on the home server, mounted into the bridge container as `/data`.

| Path (in container) | What | Written by | Size growth |
|---|---|---|---|
| `/data/harness.db` (+ `-wal`, `-shm`) | **Live** SQLite: `events`, `samples` (every 2 s), `snapshots` (gzipped, every minute) | bridge store goroutine | a few MB/day |
| `/data/harness.db.export` | **Consistent copy** of the above, refreshed hourly with `VACUUM INTO` | bridge store goroutine | same as above |
| `/data/nc/sessions/` | nc's agent session logs (append-only, zstd-compressed when closed) | nc | small; grows with chat |
| `/data/builder/` | The agent's copy of the repo (mounted at `/work` in the hand). Reset to main after every approve or reject | agent (uid 1000) | the repo's size |
| `/data/approved/` | Clone of main the bridge commits approved changes in and serves Docs/Journal from | bridge | the repo's size |
| `/data/deploy/` | `bridge` (running), `bridge.prev` (rollback), `deploy.log`, `changes/*.patch` (every checked or rejected change) | bridge + supervisor | small |
| `/data/gocache/` | Go module + build cache for the builder | `go` | a few hundred MB; disposable, not worth backing up |
| `/data/nc/log/` | nc's tracing logs | nc | rotates; not backed up |
| Factorio saves | The game itself (`saves/harness.zip`, autosaves) | Factorio server | ~1 MB per save |

## Why there's an export file

SQLite in WAL mode writes to the `-wal` file and folds it back into the main file later. A backup tool that copies `harness.db` in the middle of that can capture a database that won't open. `VACUUM INTO` asks SQLite itself to write a complete, consistent copy, so **the export is what we back up and what we restore from**. The live files are excluded from backup.

## Backups

The home server already runs a nightly [restic](https://restic.net) backup of all app data: one local repository and one offsite copy in cloud storage, each followed by a monthly restore test. The harness rides on that instead of building its own:

- **Included:** `harness.db.export`, `nc/sessions/`, the Factorio saves and config, the bridge binary.
- **Excluded:** the live `harness.db`, `-wal`, `-shm`, `nc/log/`, and `gocache/` (rebuilt on demand). Unapproved work in `builder/` rides along with the nightly backup; approved work is in git.
- **Worst-case loss:** about a day of world history. The export is up to an hour old when the nightly backup runs, and the backup runs once a day. Agent sessions and game saves are lost back to the last nightly run.

## Restore

1. Stop the bridge.
2. Restore `harness.db.export` from the backup and rename it to `harness.db` (delete any stale `-wal`/`-shm`).
3. Restore `nc/sessions/`.
4. Start the bridge. The HUD reloads the last hour of samples and the last 500 events from the restored database.
