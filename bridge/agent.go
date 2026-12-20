package main

import (
	"bufio"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net/http"
	"os"
	"os/exec"
	"regexp"
	"strconv"
	"strings"
	"syscall"
	"time"
)

// Agent runs nanocode (`nc exec`) as a subprocess, one process per chat message.
//
// nc owns the agent side completely: the loop, the model call, the tool calls
// (it reaches the game through our /mcp endpoint), and the durable session log.
// The bridge only starts it, streams its output to the HUD, and remembers which
// nc session the chat belongs to so the next message resumes it.
//
// Only one turn runs at a time; a second message while busy is refused.
type Agent struct {
	bin, home, workdir, model, thinking string
	turns                               chan turn
	hub                                 *Hub
}

type turn struct {
	prompt  string
	session string // empty = start a new session
	out     chan chatMsg
}

// chatMsg is one line of the chat stream sent to the browser.
type chatMsg struct {
	Type    string `json:"type"` // text, tool, session, done, error
	Text    string `json:"text,omitempty"`
	Session string `json:"session,omitempty"`
}

var sessionLine = regexp.MustCompile(`^session ([0-9a-f-]{36})`)

func newAgent(hub *Hub) *Agent {
	a := &Agent{
		bin:      os.Getenv("NC_BIN"),
		home:     os.Getenv("NC_HOME"),
		workdir:  env("NC_WORKDIR", "."),
		model:    env("NC_MODEL", "gpt-6-luna"),
		thinking: env("NC_THINKING", "low"),
		turns:    make(chan turn),
		hub:      hub,
	}
	if a.bin != "" {
		go a.run()
	}
	return a
}

func (a *Agent) run() {
	for t := range a.turns {
		a.runTurn(t)
	}
}

func (a *Agent) runTurn(t turn) {
	defer close(t.out)
	args := []string{"exec", "-m", a.model, "-t", a.thinking, "--gateway", "openrouter", "--home", a.home, "-C", a.workdir, "--no-tempo-tools"}
	// The agent's hands: a separate container holding its copy of the repo,
	// reachable under /work. "alongside" keeps nc's local tools too, because
	// "replace" also drops the MCP game tools (tested on nc 7fa4301).
	if url := os.Getenv("NC_RUNNER_CONNECT"); url != "" {
		args = append(args, "--runner-connect", url, "--runner-token", os.Getenv("NC_RUNNER_TOKEN"),
			"--runner-mode", "alongside", "--runner-name", "work")
	}
	if t.session != "" {
		args = append(args, "-r", t.session)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 15*time.Minute)
	defer cancel()
	cmd := exec.CommandContext(ctx, a.bin, args...)
	cmd.Stdin = strings.NewReader(t.prompt) // prompt on stdin: no shell quoting issues
	cmd.Env = agentEnv()
	cmd.SysProcAttr = agentUser()
	stdout, _ := cmd.StdoutPipe()
	stderr, _ := cmd.StderrPipe()
	if err := cmd.Start(); err != nil {
		t.out <- chatMsg{Type: "error", Text: "could not start nc: " + err.Error()}
		return
	}
	a.hub.addEvents([]Event{{Kind: "agent", Level: "info", Text: "chat: " + clip(t.prompt, 120)}})

	// stderr carries the session id, tool calls and reasoning summaries.
	done := make(chan struct{})
	go func() {
		defer close(done)
		sc := bufio.NewScanner(stderr)
		sc.Buffer(make([]byte, 64*1024), 1024*1024)
		for sc.Scan() {
			line := sc.Text()
			if m := sessionLine.FindStringSubmatch(line); m != nil {
				t.out <- chatMsg{Type: "session", Session: m[1]}
				continue
			}
			if strings.Contains(line, "computer use unavailable") || strings.TrimSpace(line) == "" {
				continue
			}
			t.out <- chatMsg{Type: "tool", Text: line}
		}
	}()

	// stdout is the reply text, streamed as it arrives.
	buf := make([]byte, 4096)
	for {
		n, err := stdout.Read(buf)
		if n > 0 {
			t.out <- chatMsg{Type: "text", Text: string(buf[:n])}
		}
		if err == io.EOF || err != nil {
			break
		}
	}
	<-done
	if err := cmd.Wait(); err != nil {
		t.out <- chatMsg{Type: "error", Text: fmt.Sprintf("nc exited: %v", err)}
		log.Printf("agent: nc exited: %v", err)
	}
	t.out <- chatMsg{Type: "done"}
}

// serveChat: POST {"message": "...", "session": "..."} → newline-delimited JSON stream.
func (a *Agent) serveChat(w http.ResponseWriter, r *http.Request) {
	if a.bin == "" {
		http.Error(w, "agent not configured (NC_BIN unset)", http.StatusServiceUnavailable)
		return
	}
	var req struct {
		Message string `json:"message"`
		Session string `json:"session"`
	}
	if err := json.NewDecoder(r.Body).Decode(&req); err != nil || strings.TrimSpace(req.Message) == "" {
		http.Error(w, "message required", http.StatusBadRequest)
		return
	}
	if req.Session != "" && !regexp.MustCompile(`^[0-9a-f-]{36}$`).MatchString(req.Session) {
		http.Error(w, "bad session id", http.StatusBadRequest)
		return
	}
	t := turn{prompt: req.Message, session: req.Session, out: make(chan chatMsg, 64)}
	select {
	case a.turns <- t:
	default:
		http.Error(w, "the agent is busy with another message", http.StatusConflict)
		return
	}
	flusher, _ := w.(http.Flusher)
	w.Header().Set("Content-Type", "application/x-ndjson")
	enc := json.NewEncoder(w)
	for msg := range t.out {
		_ = enc.Encode(msg)
		if flusher != nil {
			flusher.Flush()
		}
	}
}

// serveSessions lists past agent sessions (nc's own store), for resuming and replay.
func (a *Agent) serveSessions(w http.ResponseWriter, r *http.Request) {
	if a.bin == "" {
		writeJSON(w, []any{})
		return
	}
	args := []string{"sessions", "--home", a.home, "--all", "--limit", "50"}
	if id := r.URL.Query().Get("id"); id != "" {
		if !regexp.MustCompile(`^[0-9a-f-]{36}$`).MatchString(id) {
			http.Error(w, "bad session id", http.StatusBadRequest)
			return
		}
		args = append(args, id)
	}
	out, err := exec.Command(a.bin, args...).Output()
	if err != nil {
		http.Error(w, "nc sessions failed: "+err.Error(), http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "text/plain; charset=utf-8")
	_, _ = w.Write(out)
}

// agentEnv passes the agent only what it needs. In particular it never gets
// RCON_PASSWORD: the agent reaches the game through the bridge's MCP tools,
// never directly, so every action it takes is visible and reviewable.
func agentEnv() []string {
	a0home := env("NC_HOME", "/tmp")
	var out []string
	for _, kv := range os.Environ() {
		k, _, _ := strings.Cut(kv, "=")
		switch {
		case k == "RCON_PASSWORD", k == "RCON_PASSWORD_FILE", k == "RCON_ADDR":
		case k == "HOME":
			out = append(out, "HOME="+a0home)
		default:
			out = append(out, kv)
		}
	}
	return out
}

// agentUser runs nc as an unprivileged user (NC_UID) when set. The agent has a
// shell; running it as root would let it read the bridge's secrets from /proc.
func agentUser() *syscall.SysProcAttr {
	uid, err := strconv.Atoi(os.Getenv("NC_UID"))
	if err != nil || uid == 0 {
		return nil
	}
	return &syscall.SysProcAttr{Credential: &syscall.Credential{Uid: uint32(uid), Gid: uint32(uid)}}
}

func clip(s string, n int) string {
	s = strings.Join(strings.Fields(s), " ")
	if len(s) > n {
		return s[:n] + "…"
	}
	return s
}
