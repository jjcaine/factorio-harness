package main

import (
	"encoding/json"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// Meta about the harness itself: what's running, where data lives, whether it's backed up.
// The System tab and the agent's harness_status tool both read this, so it can't drift
// from reality the way a hand-written doc can.

var started = time.Now()

type fileInfo struct {
	Path     string `json:"path"`
	Bytes    int64  `json:"bytes"`
	Modified string `json:"modified,omitempty"`
}

func statFile(p string) *fileInfo {
	st, err := os.Stat(p)
	if err != nil {
		return nil
	}
	return &fileInfo{Path: p, Bytes: st.Size(), Modified: st.ModTime().UTC().Format(time.RFC3339)}
}

func dirSize(root string) (files int, bytes int64) {
	_ = filepath.WalkDir(root, func(_ string, d os.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			if info, err := d.Info(); err == nil {
				files++
				bytes += info.Size()
			}
		}
		return nil
	})
	return
}

func (h *Hub) system() map[string]any {
	h.mu.RLock()
	lastOK, lastErr := h.lastOK, h.lastErr
	h.mu.RUnlock()

	dbPath := h.store.path
	db := map[string]any{
		"live":   statFile(dbPath),
		"wal":    statFile(dbPath + "-wal"),
		"export": statFile(h.store.exportPath),
		"rows":   h.store.rowCounts(),
		"note":   "The live file is written constantly (WAL mode). The export is a consistent copy made with VACUUM INTO every hour; backups should rely on the export, not the live file.",
	}

	backups := map[string]any{}
	if dir := os.Getenv("BACKUP_STATE_DIR"); dir != "" {
		for _, name := range []string{"local-critical", "offsite-critical"} {
			var v map[string]any
			if b, err := os.ReadFile(filepath.Join(dir, name+".json")); err == nil && json.Unmarshal(b, &v) == nil {
				delete(v, "log")
				backups[name] = v
			}
		}
		backups["covers"] = "the whole bridge data directory (database export + agent sessions) via the host's nightly restic backup: a local repository plus an offsite copy"
	} else {
		backups["status"] = "unknown: BACKUP_STATE_DIR not set"
	}

	agent := map[string]any{"model": h.agent.model}
	if h.agent.home != "" {
		n, size := dirSize(filepath.Join(h.agent.home, "sessions"))
		agent["session_store"] = map[string]any{"path": filepath.Join(h.agent.home, "sessions"), "files": n, "bytes": size}
	}

	return map[string]any{
		"changes": changes.status(),
		"bridge": map[string]any{
			"started":        started.UTC().Format(time.RFC3339),
			"uptime_seconds": int(time.Since(started).Seconds()),
		},
		"game_connection": map[string]any{
			"ok":                  lastErr == "" && !lastOK.IsZero(),
			"last_ok_seconds_ago": time.Since(lastOK).Seconds(),
			"error":               lastErr,
		},
		"database": db,
		"backups":  backups,
		"agent":    agent,
	}
}

func (h *Hub) serveSystem(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, h.system())
}

// addEvents records events that don't come from a snapshot diff (agent activity, bridge notes).
func (h *Hub) addEvents(evs []Event) {
	now := time.Now().UnixMilli()
	h.mu.Lock()
	var tick int64
	if h.prev != nil {
		tick = h.prev.Tick
	}
	for i := range evs {
		evs[i].Time, evs[i].Tick = now, tick
	}
	h.events = append(h.events, evs...)
	if len(h.events) > eventsLen {
		h.events = h.events[len(h.events)-eventsLen:]
	}
	h.mu.Unlock()
	h.store.addEvents(evs)
	for _, e := range evs {
		h.send("event", e)
	}
}

// --- markdown pages from the deployed repo checkout (docs/, devlog/) ---

// serveMarkdown lists the .md files in dir and serves one by name.
// The HUD's Docs tab reads docs/, the Journal tab reads devlog/.
func serveMarkdown(dir string) (http.HandlerFunc, http.HandlerFunc) {
	list := func(w http.ResponseWriter, _ *http.Request) {
		var names []string
		entries, err := os.ReadDir(dir)
		if err != nil {
			log.Printf("markdown %s: %v", dir, err)
		}
		for _, e := range entries {
			if strings.HasSuffix(e.Name(), ".md") {
				names = append(names, strings.TrimSuffix(e.Name(), ".md"))
			}
		}
		writeJSON(w, names)
	}
	one := func(w http.ResponseWriter, r *http.Request) {
		name := filepath.Base(r.PathValue("name")) // Base() blocks ../ tricks
		b, err := os.ReadFile(filepath.Join(dir, name+".md"))
		if err != nil {
			http.NotFound(w, r)
			return
		}
		w.Header().Set("Content-Type", "text/markdown; charset=utf-8")
		_, _ = w.Write(b)
	}
	return list, one
}

// serveFile serves one markdown file (for example NEXT.md) from the deployed checkout.
func serveFile(path string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		b, err := os.ReadFile(path)
		if err != nil {
			http.NotFound(w, r)
			return
		}
		w.Header().Set("Content-Type", "text/markdown; charset=utf-8")
		_, _ = w.Write(b)
	}
}
