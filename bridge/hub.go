package main

import (
	"encoding/json"
	"fmt"
	"log"
	"net/http"
	"sort"
	"sync"
	"time"
)

// Hub holds the latest game state, a short history, and a log of events
// derived by comparing each snapshot with the one before it.
// HUD browsers subscribe and get every update pushed to them (Server-Sent Events).
type Hub struct {
	mu          sync.RWMutex
	snapshot    []byte    // latest raw snapshot JSON from the game
	resources   []byte    // latest ore patch JSON
	lastOK      time.Time // when the game last answered
	lastErr     string
	prev        *view // parsed previous snapshot, for diffing
	history     []point
	events      []Event
	subscribers map[chan []byte]struct{}
	broadcast   chan []byte
	store       *Store
	agent       *Agent
	lastSnapAt  int64 // when we last saved a full snapshot
}

// view is the subset of a snapshot we parse in Go (the rest passes straight through to the HUD).
type view struct {
	Tick      int64                  `json:"tick"`
	Pollution float64                `json:"pollution"`
	Evolution float64                `json:"evolution"`
	Made      map[string]float64     `json:"items_made_per_min"`
	Counts    map[string]int         `json:"building_counts"`
	Kills     map[string]int         `json:"kills"`
	Losses    map[string]int         `json:"losses"`
	Players   []player               `json:"-"` // decoded leniently in parseView: Factorio sends an empty list as {}
	Nests     [][]any                `json:"-"`
	Research  *struct{ Name string } `json:"research"`
}

type player struct {
	Name string  `json:"name"`
	X    float64 `json:"x"`
	Y    float64 `json:"y"`
}

// point is one sample of the numbers we chart over time.
type point struct {
	Time      int64              `json:"t"`
	Tick      int64              `json:"tick"`
	Pollution float64            `json:"pollution"`
	Evolution float64            `json:"evolution"`
	Made      map[string]float64 `json:"made"`
}

// Event is something that happened in the game, worth a line in the HUD timeline.
type Event struct {
	Time  int64  `json:"t"`
	Tick  int64  `json:"tick"`
	Kind  string `json:"kind"`  // build, loss, kill, threat, player, research, bridge
	Level string `json:"level"` // info, warn, alert
	Text  string `json:"text"`
}

const (
	historyLen = 1800 // 1 hour at one sample per 2s
	eventsLen  = 500
)

func newHub(store *Store) *Hub {
	return &Hub{
		subscribers: map[chan []byte]struct{}{},
		broadcast:   make(chan []byte, 64),
		store:       store,
		events:      store.recentEvents(eventsLen),
		history:     store.recentSamples(time.Hour),
	}
}

// run fans broadcast messages out to every connected HUD.
func (h *Hub) run() {
	for msg := range h.broadcast {
		h.mu.RLock()
		for sub := range h.subscribers {
			select {
			case sub <- msg:
			default: // slow browser: skip this update rather than block everyone
			}
		}
		h.mu.RUnlock()
	}
}

func (h *Hub) setSnapshot(raw []byte) {
	cur, err := parseView(raw)
	if err != nil {
		h.setError(fmt.Errorf("bad snapshot: %w", err))
		return
	}
	now := time.Now().UnixMilli()

	h.mu.Lock()
	wasDown := h.lastErr != ""
	h.snapshot, h.lastOK, h.lastErr = raw, time.Now(), ""
	sample := point{now, cur.Tick, cur.Pollution, cur.Evolution, cur.Made}
	h.history = append(h.history, sample)
	if len(h.history) > historyLen {
		h.history = h.history[len(h.history)-historyLen:]
	}
	var fresh []Event
	if wasDown {
		fresh = append(fresh, Event{Kind: "bridge", Level: "info", Text: "game connection restored"})
	}
	if h.prev != nil {
		fresh = append(fresh, diff(h.prev, cur)...)
	}
	for i := range fresh {
		fresh[i].Time, fresh[i].Tick = now, cur.Tick
	}
	h.events = append(h.events, fresh...)
	if len(h.events) > eventsLen {
		h.events = h.events[len(h.events)-eventsLen:]
	}
	h.prev = cur
	saveSnap := now-h.lastSnapAt >= 60_000
	if saveSnap {
		h.lastSnapAt = now
	}
	h.mu.Unlock()

	h.store.addSample(sample)
	h.store.addEvents(fresh)
	if saveSnap {
		h.store.addSnapshot(now, cur.Tick, raw)
	}

	h.send("snapshot", json.RawMessage(raw))
	for _, e := range fresh {
		h.send("event", e)
	}
}

func (h *Hub) setResources(raw []byte) {
	h.mu.Lock()
	h.resources = raw
	h.mu.Unlock()
	h.send("resources", json.RawMessage(raw))
}

func (h *Hub) setError(err error) {
	h.mu.Lock()
	first := h.lastErr == ""
	h.lastErr = err.Error()
	var lost []Event
	if first {
		lost = []Event{{Time: time.Now().UnixMilli(), Kind: "bridge", Level: "alert", Text: "lost game connection: " + err.Error()}}
		h.events = append(h.events, lost...)
	}
	h.mu.Unlock()
	h.store.addEvents(lost)
	log.Printf("poll: %v", err)
	h.send("status", map[string]string{"error": err.Error()})
}

// diff turns two consecutive snapshots into human-readable events.
// This is the first, dumbest form of "observability on the game": no model, just comparisons.
func diff(a, b *view) []Event {
	var out []Event
	for _, name := range sortedKeys(b.Counts) {
		if d := b.Counts[name] - a.Counts[name]; d > 0 {
			out = append(out, Event{Kind: "build", Level: "info", Text: fmt.Sprintf("+%d %s (now %d)", d, name, b.Counts[name])})
		}
	}
	for _, name := range sortedKeys(a.Counts) {
		if d := a.Counts[name] - b.Counts[name]; d > 0 {
			out = append(out, Event{Kind: "build", Level: "info", Text: fmt.Sprintf("-%d %s (now %d)", d, name, b.Counts[name])})
		}
	}
	for _, name := range sortedKeys(b.Losses) {
		if d := b.Losses[name] - a.Losses[name]; d > 0 {
			out = append(out, Event{Kind: "loss", Level: "alert", Text: fmt.Sprintf("LOST %d %s to enemies", d, name)})
		}
	}
	for _, name := range sortedKeys(b.Kills) {
		if d := b.Kills[name] - a.Kills[name]; d > 0 {
			out = append(out, Event{Kind: "kill", Level: "warn", Text: fmt.Sprintf("killed %d %s", d, name)})
		}
	}
	if len(b.Nests) != len(a.Nests) {
		out = append(out, Event{Kind: "threat", Level: "warn", Text: fmt.Sprintf("enemy structures known: %d → %d", len(a.Nests), len(b.Nests))})
	}
	for _, step := range []float64{0.05, 0.1, 0.2, 0.3, 0.5, 0.7, 0.9} {
		if a.Evolution < step && b.Evolution >= step {
			out = append(out, Event{Kind: "threat", Level: "warn", Text: fmt.Sprintf("biter evolution passed %.0f%%", step*100)})
		}
	}
	was := map[string]bool{}
	for _, p := range a.Players {
		was[p.Name] = true
	}
	is := map[string]bool{}
	for _, p := range b.Players {
		is[p.Name] = true
		if !was[p.Name] {
			out = append(out, Event{Kind: "player", Level: "info", Text: p.Name + " joined"})
		}
	}
	for name := range was {
		if !is[name] {
			out = append(out, Event{Kind: "player", Level: "info", Text: name + " left"})
		}
	}
	an, bn := "", ""
	if a.Research != nil {
		an = a.Research.Name
	}
	if b.Research != nil {
		bn = b.Research.Name
	}
	if an != bn {
		switch {
		case an != "" && bn == "":
			out = append(out, Event{Kind: "research", Level: "info", Text: "research finished or stopped: " + an})
		case bn != "":
			out = append(out, Event{Kind: "research", Level: "info", Text: "researching " + bn})
		}
	}
	return out
}

// parseView decodes the fields we need. Factorio serializes an empty Lua table
// as {} even when we meant a list, so list fields are decoded leniently.
func parseView(raw []byte) (*view, error) {
	var v view
	if err := json.Unmarshal(raw, &v); err != nil {
		return nil, err
	}
	var lists struct {
		Players json.RawMessage `json:"players"`
		Nests   json.RawMessage `json:"nests"`
	}
	_ = json.Unmarshal(raw, &lists)
	_ = json.Unmarshal(lists.Players, &v.Players)
	_ = json.Unmarshal(lists.Nests, &v.Nests)
	return &v, nil
}

func (h *Hub) send(kind string, data any) {
	msg, err := json.Marshal(map[string]any{"type": kind, "data": data})
	if err != nil {
		return
	}
	select {
	case h.broadcast <- msg:
	default:
	}
}

// --- HTTP ---

func (h *Hub) serveSnapshot(w http.ResponseWriter, _ *http.Request) {
	h.mu.RLock()
	defer h.mu.RUnlock()
	writeRaw(w, h.snapshot)
}

func (h *Hub) serveResources(w http.ResponseWriter, _ *http.Request) {
	h.mu.RLock()
	defer h.mu.RUnlock()
	writeRaw(w, h.resources)
}

func (h *Hub) serveHistory(w http.ResponseWriter, _ *http.Request) {
	h.mu.RLock()
	defer h.mu.RUnlock()
	writeJSON(w, h.history)
}

func (h *Hub) serveEvents(w http.ResponseWriter, _ *http.Request) {
	h.mu.RLock()
	defer h.mu.RUnlock()
	writeJSON(w, h.events)
}

func (h *Hub) serveHealth(w http.ResponseWriter, _ *http.Request) {
	h.mu.RLock()
	defer h.mu.RUnlock()
	age := time.Since(h.lastOK).Seconds()
	if h.lastOK.IsZero() || age > 15 {
		w.WriteHeader(http.StatusServiceUnavailable)
	}
	writeJSON(w, map[string]any{"last_ok_seconds_ago": age, "error": h.lastErr})
}

// serveStream pushes every update to the browser as Server-Sent Events.
func (h *Hub) serveStream(w http.ResponseWriter, r *http.Request) {
	flusher, ok := w.(http.Flusher)
	if !ok {
		http.Error(w, "streaming unsupported", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "text/event-stream")
	w.Header().Set("Cache-Control", "no-cache")

	sub := make(chan []byte, 16)
	h.mu.Lock()
	h.subscribers[sub] = struct{}{}
	h.mu.Unlock()
	defer func() {
		h.mu.Lock()
		delete(h.subscribers, sub)
		h.mu.Unlock()
	}()

	keepalive := time.NewTicker(20 * time.Second)
	defer keepalive.Stop()
	for {
		select {
		case <-r.Context().Done():
			return
		case msg := <-sub:
			fmt.Fprintf(w, "data: %s\n\n", msg)
			flusher.Flush()
		case <-keepalive.C:
			fmt.Fprint(w, ": ping\n\n")
			flusher.Flush()
		}
	}
}

func writeRaw(w http.ResponseWriter, b []byte) {
	w.Header().Set("Content-Type", "application/json")
	if b == nil {
		b = []byte("null")
	}
	_, _ = w.Write(b)
}

func writeJSON(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(v)
}

func sortedKeys[V any](m map[string]V) []string {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	return keys
}
