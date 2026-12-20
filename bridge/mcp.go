package main

import (
	"encoding/json"
	"fmt"
	"io"
	"log"
	"math"
	"net/http"
	"os"
	"sort"
	"strings"
	"time"
)

// A minimal MCP server (Streamable HTTP transport, JSON responses only).
//
// MCP is JSON-RPC 2.0 over POST /mcp. A client calls "initialize" once,
// then "tools/list" to learn what we offer, then "tools/call" to use a tool.
// That's the whole protocol as far as an agent harness is concerned.
// Any harness that speaks MCP (nc, Claude Code, Codex, QM) can drive the game through this.

type rpcRequest struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id,omitempty"` // absent for notifications
	Method  string          `json:"method"`
	Params  json.RawMessage `json:"params,omitempty"`
}

type rpcError struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

type tool struct {
	Name        string         `json:"name"`
	Description string         `json:"description"`
	InputSchema map[string]any `json:"inputSchema"`
	run         func(args map[string]any) (string, error)
}

func obj(props map[string]any, required ...string) map[string]any {
	s := map[string]any{"type": "object", "properties": props}
	if len(required) > 0 {
		s["required"] = required
	}
	return s
}

// tools are all read-only for now. Anything that changes the game will go
// through an approval step in the HUD first.
func (h *Hub) tools() []tool {
	return []tool{
		{
			Name:        "game_overview",
			Description: "Current state of the factory in one compact summary: game time, players and positions, production per minute, power, pollution, biter evolution, research, building counts, defense (turrets, ammo, damage, losses) and the nearest enemy nests. Call this first.",
			InputSchema: obj(map[string]any{}),
			run:         func(map[string]any) (string, error) { return h.overview() },
		},
		{
			Name:        "game_events",
			Description: "Recent timeline of things that changed in the game (buildings placed or removed, losses to enemies, kills, research, players joining). Newest last.",
			InputSchema: obj(map[string]any{
				"limit": map[string]any{"type": "integer", "description": "How many events (default 30, max 200)"},
				"kind":  map[string]any{"type": "string", "description": "Optional filter: build, loss, kill, threat, player, research, bridge"},
			}),
			run: h.eventsTool,
		},
		{
			Name:        "find_resources",
			Description: "Find ore patches near a point. Returns patches grouped by 32x32 chunk with total amount and distance, nearest first. Use for 'where should I build X'.",
			InputSchema: obj(map[string]any{
				"resource": map[string]any{"type": "string", "description": "iron-ore, copper-ore, coal, stone, uranium-ore, crude-oil"},
				"x":        map[string]any{"type": "number", "description": "Search center x (default: first player's position)"},
				"y":        map[string]any{"type": "number", "description": "Search center y"},
			}, "resource"),
			run: h.resourcesTool,
		},
		{
			Name:        "harness_status",
			Description: "Live status of the harness itself: bridge uptime, game connection, the SQLite database (path, size, rows per table), the latest consistent backup export, and the nanocode agent session store. Use for questions about the harness, its data and backups.",
			InputSchema: obj(map[string]any{}),
			run: func(map[string]any) (string, error) {
				b, err := json.MarshalIndent(h.system(), "", "  ")
				return string(b), err
			},
		},
	}
}

func (h *Hub) serveMCP(w http.ResponseWriter, r *http.Request) {
	body, _ := io.ReadAll(io.LimitReader(r.Body, 1<<20))
	if os.Getenv("MCP_DEBUG") != "" {
		log.Printf("mcp <- %s accept=%q ver=%q session=%q body=%s", r.Method, r.Header.Get("Accept"), r.Header.Get("Mcp-Protocol-Version"), r.Header.Get("Mcp-Session-Id"), clip(string(body), 400))
	}
	var req rpcRequest
	if err := json.Unmarshal(body, &req); err != nil {
		writeRPC(w, nil, nil, &rpcError{-32700, "parse error"})
		return
	}
	if req.ID == nil { // a notification (e.g. notifications/initialized): no reply body
		w.WriteHeader(http.StatusAccepted)
		return
	}
	switch req.Method {
	case "initialize":
		var p struct {
			ProtocolVersion string `json:"protocolVersion"`
		}
		_ = json.Unmarshal(req.Params, &p)
		version := p.ProtocolVersion
		if version == "" {
			version = "2025-11-25"
		}
		writeRPC(w, req.ID, map[string]any{
			"protocolVersion": version,
			"capabilities":    map[string]any{"tools": map[string]any{}},
			"serverInfo":      map[string]any{"name": "factorio-bridge", "version": "0.2"},
			"instructions":    "Read-only access to a live Factorio (Space Age, enemies on) game and to the harness around it. Start with game_overview.",
		}, nil)
	case "ping":
		writeRPC(w, req.ID, map[string]any{}, nil)
	case "tools/list":
		writeRPC(w, req.ID, map[string]any{"tools": h.tools()}, nil)
	case "tools/call":
		var p struct {
			Name      string         `json:"name"`
			Arguments map[string]any `json:"arguments"`
		}
		_ = json.Unmarshal(req.Params, &p)
		for _, t := range h.tools() {
			if t.Name != p.Name {
				continue
			}
			text, err := t.run(p.Arguments)
			isErr := err != nil
			if isErr {
				text = err.Error()
			}
			h.logToolCall(p.Name, p.Arguments, isErr)
			writeRPC(w, req.ID, map[string]any{
				"content": []map[string]any{{"type": "text", "text": text}},
				"isError": isErr,
			}, nil)
			return
		}
		writeRPC(w, req.ID, nil, &rpcError{-32602, "unknown tool: " + p.Name})
	default:
		writeRPC(w, req.ID, nil, &rpcError{-32601, "method not found: " + req.Method})
	}
}

func writeRPC(w http.ResponseWriter, id json.RawMessage, result any, e *rpcError) {
	resp := map[string]any{"jsonrpc": "2.0", "id": id}
	if e != nil {
		resp["error"] = e
	} else {
		resp["result"] = result
	}
	writeJSON(w, resp)
}

// logToolCall puts every agent tool call on the event timeline, so the HUD
// shows what the agent looked at.
func (h *Hub) logToolCall(name string, args map[string]any, failed bool) {
	text := "agent called " + name
	if len(args) > 0 {
		b, _ := json.Marshal(args)
		text += " " + string(b)
	}
	level := "info"
	if failed {
		level, text = "warn", text+" (failed)"
	}
	h.addEvents([]Event{{Kind: "agent", Level: level, Text: text}})
}

// --- tool implementations ---

type fullSnapshot struct {
	Tick      int64              `json:"tick"`
	Players   json.RawMessage    `json:"players"`
	Made      map[string]float64 `json:"items_made_per_min"`
	Used      map[string]float64 `json:"items_used_per_min"`
	Power     json.RawMessage    `json:"power"`
	Pollution float64            `json:"pollution"`
	Evolution float64            `json:"evolution"`
	Research  json.RawMessage    `json:"research"`
	Counts    map[string]int     `json:"building_counts"`
	Damaged   json.RawMessage    `json:"damaged"`
	Turrets   json.RawMessage    `json:"turrets"`
	Nests     json.RawMessage    `json:"nests"`
	Losses    map[string]int     `json:"losses"`
}

func (h *Hub) overview() (string, error) {
	h.mu.RLock()
	raw, lastOK, lastErr := h.snapshot, h.lastOK, h.lastErr
	h.mu.RUnlock()
	if raw != nil && time.Since(lastOK) > 30*time.Second {
		return "", fmt.Errorf("game data is stale: the bridge last read the game %s ago (%s). Do not answer from old data; tell the player the harness can't see the live game right now", time.Since(lastOK).Round(time.Second), lastErr)
	}
	if raw == nil {
		return "", fmt.Errorf("no game data yet: the bridge has not reached the game. Do not guess the game state; say the game is unreachable")
	}
	var s fullSnapshot
	if err := json.Unmarshal(raw, &s); err != nil {
		return "", err
	}
	var players []player
	_ = json.Unmarshal(s.Players, &players)
	var turrets []struct{ Ammo int }
	_ = json.Unmarshal(s.Turrets, &turrets)
	var damaged []any
	_ = json.Unmarshal(s.Damaged, &damaged)
	var nests [][]any
	_ = json.Unmarshal(s.Nests, &nests)

	var b strings.Builder
	secs := s.Tick / 60
	fmt.Fprintf(&b, "Game time: %dh%02dm (tick %d)\n", secs/3600, (secs/60)%60, s.Tick)
	for _, p := range players {
		fmt.Fprintf(&b, "Player %s at (%.0f, %.0f)\n", p.Name, p.X, p.Y)
	}
	if len(players) == 0 {
		b.WriteString("No players online.\n")
	}
	b.WriteString("Production per minute (made / used):\n")
	for _, k := range topKeys(s.Made, 15) {
		fmt.Fprintf(&b, "  %s: %.1f / %.1f\n", k, s.Made[k], s.Used[k])
	}
	if len(s.Made) == 0 {
		b.WriteString("  nothing produced in the last minute\n")
	}
	fmt.Fprintf(&b, "Power networks: %s\n", strings.TrimSpace(string(s.Power)))
	fmt.Fprintf(&b, "Pollution (total on surface): %.0f\nBiter evolution: %.2f%%\n", s.Pollution, s.Evolution*100)
	fmt.Fprintf(&b, "Research: %s\n", strings.TrimSpace(string(s.Research)))
	b.WriteString("Buildings:")
	for _, k := range sortedKeys(s.Counts) {
		fmt.Fprintf(&b, " %s=%d", k, s.Counts[k])
	}
	empty := 0
	for _, t := range turrets {
		if t.Ammo == 0 {
			empty++
		}
	}
	lost := 0
	for _, n := range s.Losses {
		lost += n
	}
	fmt.Fprintf(&b, "\nDefense: %d turrets (%d empty), %d damaged buildings, %d buildings lost to enemies so far\n", len(turrets), empty, len(damaged), lost)

	if len(players) > 0 {
		type near struct {
			x, y, d float64
		}
		var ns []near
		for _, n := range nests {
			if len(n) == 3 && n[0] == "nest" {
				x, y := n[1].(float64), n[2].(float64)
				ns = append(ns, near{x, y, math.Hypot(x-players[0].X, y-players[0].Y)})
			}
		}
		sort.Slice(ns, func(i, j int) bool { return ns[i].d < ns[j].d })
		fmt.Fprintf(&b, "Enemy nests charted: %d. Nearest to %s:", len(ns), players[0].Name)
		for i := 0; i < len(ns) && i < 3; i++ {
			fmt.Fprintf(&b, " (%.0f, %.0f) %.0f tiles %s;", ns[i].x, ns[i].y, ns[i].d, compass(ns[i].x-players[0].X, ns[i].y-players[0].Y))
		}
		b.WriteString("\n")
	}
	b.WriteString("Coordinates: +x is east, +y is south.")
	return b.String(), nil
}

func (h *Hub) eventsTool(args map[string]any) (string, error) {
	limit := 30
	if v, ok := args["limit"].(float64); ok && v > 0 {
		limit = int(math.Min(v, 200))
	}
	kind, _ := args["kind"].(string)
	h.mu.RLock()
	var out []Event
	for i := len(h.events) - 1; i >= 0 && len(out) < limit; i-- {
		if kind == "" || h.events[i].Kind == kind {
			out = append(out, h.events[i])
		}
	}
	h.mu.RUnlock()
	var b strings.Builder
	for i := len(out) - 1; i >= 0; i-- {
		e := out[i]
		fmt.Fprintf(&b, "tick %d [%s/%s] %s\n", e.Tick, e.Kind, e.Level, e.Text)
	}
	if len(out) == 0 {
		return "no events", nil
	}
	return b.String(), nil
}

func (h *Hub) resourcesTool(args map[string]any) (string, error) {
	name, _ := args["resource"].(string)
	h.mu.RLock()
	raw, snap := h.resources, h.snapshot
	h.mu.RUnlock()
	var res struct{ Resources [][]any }
	if err := json.Unmarshal(raw, &res); err != nil {
		return "", fmt.Errorf("resource map not loaded yet; try again in a minute")
	}
	cx, okx := args["x"].(float64)
	cy, oky := args["y"].(float64)
	if !okx || !oky {
		var s struct{ Players []player }
		_ = json.Unmarshal(snap, &s)
		if len(s.Players) > 0 {
			cx, cy = s.Players[0].X, s.Players[0].Y
		}
	}
	type chunk struct {
		x, y, amount, tiles float64
	}
	chunks := map[[2]int]*chunk{}
	for _, r := range res.Resources {
		if len(r) != 4 || r[0] != name {
			continue
		}
		x, y, amt := r[1].(float64), r[2].(float64), r[3].(float64)
		key := [2]int{int(math.Floor(x / 32)), int(math.Floor(y / 32))}
		c := chunks[key]
		if c == nil {
			c = &chunk{}
			chunks[key] = c
		}
		c.x += x
		c.y += y
		c.amount += amt
		c.tiles++
	}
	if len(chunks) == 0 {
		return fmt.Sprintf("no %s found within 400 tiles of spawn", name), nil
	}
	list := make([]chunk, 0, len(chunks))
	for _, c := range chunks {
		list = append(list, chunk{c.x / c.tiles, c.y / c.tiles, c.amount, c.tiles})
	}
	sort.Slice(list, func(i, j int) bool {
		return math.Hypot(list[i].x-cx, list[i].y-cy) < math.Hypot(list[j].x-cx, list[j].y-cy)
	})
	var b strings.Builder
	fmt.Fprintf(&b, "%s near (%.0f, %.0f), by 32x32 chunk, nearest first:\n", name, cx, cy)
	for i := 0; i < len(list) && i < 12; i++ {
		c := list[i]
		fmt.Fprintf(&b, "  center (%.0f, %.0f): %.0f tiles away, %d ore tiles, %.0fk ore\n", c.x, c.y, math.Hypot(c.x-cx, c.y-cy), int(c.tiles), c.amount/1000)
	}
	return b.String(), nil
}

func topKeys(m map[string]float64, n int) []string {
	keys := sortedKeys(m)
	sort.SliceStable(keys, func(i, j int) bool { return m[keys[i]] > m[keys[j]] })
	if len(keys) > n {
		keys = keys[:n]
	}
	return keys
}

// compass turns an offset into a direction word. Factorio's +y is south, which
// models get wrong, so the tool says the direction instead of trusting the model.
func compass(dx, dy float64) string {
	names := []string{"east", "south-east", "south", "south-west", "west", "north-west", "north", "north-east"}
	a := math.Atan2(dy, dx) * 180 / math.Pi
	if a < 0 {
		a += 360
	}
	return names[int((a+22.5)/45)%8]
}
