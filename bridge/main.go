// Command bridge connects the harness to a running Factorio server.
//
// Goroutines (one per job, talking over channels):
//
//	rcon client  - owns the TCP connection to the game
//	poller       - asks the game for a snapshot every few seconds
//	hub          - keeps the latest state + history, fans updates out to HUDs
//	http server  - serves the HUD, the JSON API and a live event stream
package main

import (
	"embed"
	"io/fs"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/jjcaine/factorio-harness/bridge/rcon"
)

// changes is the gate between the agent's copy of the repo and the running harness (changes.go).
var changes *Changes

//go:embed game/*.lua
var luaFiles embed.FS

//go:embed hud
var hudFiles embed.FS

func main() {
	addr := env("RCON_ADDR", "127.0.0.1:27015")
	password := os.Getenv("RCON_PASSWORD")
	if f := os.Getenv("RCON_PASSWORD_FILE"); f != "" {
		b, err := os.ReadFile(f)
		if err != nil {
			log.Fatalf("RCON_PASSWORD_FILE: %v", err)
		}
		password = strings.TrimSpace(string(b))
	}
	if password == "" {
		log.Fatal("RCON_PASSWORD is required")
	}
	listen := env("LISTEN_ADDR", "127.0.0.1:8470")

	store, err := openStore(env("DB_PATH", "harness.db"))
	if err != nil {
		log.Fatalf("store: %v", err)
	}
	game := rcon.New(addr, password)
	hub := newHub(store)
	agent := newAgent(hub)
	hub.agent = agent
	changes = newChanges()
	changes.start()
	repoDir := env("APPROVED_DIR", env("REPO_DIR", ".."))
	docsList, docsOne := serveMarkdown(filepath.Join(repoDir, "docs"))
	journalList, journalOne := serveMarkdown(filepath.Join(repoDir, "devlog"))

	go poll(game, hub, mustRead("game/snapshot.lua"), 2*time.Second, hub.setSnapshot)
	go poll(game, hub, mustRead("game/resources.lua"), 5*time.Minute, hub.setResources)
	go hub.run()

	hud, _ := fs.Sub(hudFiles, "hud")
	mux := http.NewServeMux()
	mux.Handle("GET /", http.FileServerFS(hud))
	mux.HandleFunc("GET /api/snapshot", hub.serveSnapshot)
	mux.HandleFunc("GET /api/resources", hub.serveResources)
	mux.HandleFunc("GET /api/history", hub.serveHistory)
	mux.HandleFunc("GET /api/events", hub.serveEvents)
	mux.HandleFunc("GET /api/stream", hub.serveStream)
	mux.HandleFunc("GET /healthz", hub.serveHealth)
	mux.HandleFunc("GET /api/system", hub.serveSystem)
	mux.HandleFunc("GET /api/docs", docsList)
	mux.HandleFunc("GET /api/docs/{name}", docsOne)
	mux.HandleFunc("GET /api/journal", journalList)
	mux.HandleFunc("GET /api/journal/{name}", journalOne)
	mux.HandleFunc("GET /api/next", serveFile(filepath.Join(repoDir, "NEXT.md")))
	mux.HandleFunc("POST /api/chat", agent.serveChat)
	mux.HandleFunc("GET /api/sessions", agent.serveSessions)
	mux.HandleFunc("POST /mcp", hub.serveMCP)
	mux.HandleFunc("GET /api/changes", changes.serveList)
	mux.HandleFunc("POST /api/changes/check", changes.serveCheck)
	mux.HandleFunc("POST /api/changes/approve", humanOnly(changes.serveApprove))
	mux.HandleFunc("POST /api/changes/reject", humanOnly(changes.serveReject))

	log.Printf("bridge: HUD on http://%s, game at %s", listen, addr)
	log.Fatal(http.ListenAndServe(listen, mux))
}

// poll runs one Lua script on a timer and hands each result to sink.
func poll(game *rcon.Client, hub *Hub, script string, every time.Duration, sink func([]byte)) {
	command := "/silent-command " + script
	for {
		out, err := game.Exec(command, 20*time.Second)
		if err != nil {
			hub.setError(err)
		} else {
			sink([]byte(out))
		}
		time.Sleep(every)
	}
}

func mustRead(name string) string {
	b, err := luaFiles.ReadFile(name)
	if err != nil {
		log.Fatal(err)
	}
	return string(b)
}

func env(key, fallback string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return fallback
}
