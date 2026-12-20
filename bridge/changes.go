package main

// The gate: the only way a change gets from the agent's copy of the repo to the
// running harness.
//
//	diff     copy the agent's files into a clean tree the bridge owns, diff them
//	         against the commit the agent started from
//	check    refuse protected paths; apply onto main; gofmt, vet, build
//	approve  a human clicks Approve in the HUD's Changes tab
//	deploy   commit, hand the new binary to the supervisor (infra/supervise.sh)
//	         and exit; the supervisor health-checks it, then pushes the commit
//	         or puts the previous binary back
//
// This file is itself a protected path: a diff that touches it is refused, so
// the agent can't change its own gate (arXiv 2611.22299 §VI: the harness must
// never control its own grader).
//
// We never run git inside the agent's copy. Its .git/config belongs to the
// agent, and git config can run commands (hooks, fsmonitor, filters). We only
// read its files.

import (
	"encoding/json"
	"fmt"
	"io"
	"io/fs"
	"log"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"
)

// protectedPaths: the agent may read these but no change touching them is accepted.
// agent/ = its own instructions and permissions, infra/ = how it's deployed
// (including the supervisor), changes.go = this gate.
var protectedPaths = []string{"agent/", "infra/", "bridge/changes.go"}

const maxFileBytes = 1 << 20 // files bigger than this in the agent's copy are skipped (build outputs)

type Changes struct {
	mu       sync.Mutex // one diff/check/deploy at a time
	builder  string     // the agent's copy (mounted into its hand container)
	approved string     // bridge-owned clone of main; docs and journal are served from here
	deploy   string     // bridge.next, supervisor status, archived patches
	uid      int        // the agent's user: owns the builder copy
}

type step struct {
	Name   string `json:"name"`
	OK     bool   `json:"ok"`
	Output string `json:"output,omitempty"`
}

type checkResult struct {
	OK     bool   `json:"ok"`
	Steps  []step `json:"steps"`
	Commit string `json:"commit,omitempty"`
}

func newChanges() *Changes {
	c := &Changes{builder: os.Getenv("BUILDER_DIR"), approved: os.Getenv("APPROVED_DIR"), deploy: os.Getenv("DEPLOY_DIR")}
	c.uid, _ = strconv.Atoi(os.Getenv("NC_UID"))
	return c
}

func (c *Changes) enabled() bool { return c.builder != "" && c.approved != "" && c.deploy != "" }

// start makes sure the agent's copy is based on a commit that's on main (after a
// rollback it isn't), then keeps the approved clone in step with GitHub.
func (c *Changes) start() {
	if !c.enabled() {
		return
	}
	c.mu.Lock()
	head, _ := git(c.approved, "rev-parse", "HEAD")
	base := c.base()
	if base == "" || !isAncestor(c.approved, base, head) {
		log.Printf("changes: resetting the agent's copy to main (%s)", short(head))
		if err := c.resetBuilder(); err != nil {
			log.Printf("changes: reset failed: %v", err)
		}
	}
	c.mu.Unlock()
	go func() {
		for {
			time.Sleep(2 * time.Minute)
			c.mu.Lock()
			if _, err := git(c.approved, "fetch", "-q", "origin"); err == nil {
				_, _ = git(c.approved, "merge", "-q", "--ff-only", "origin/main")
			}
			c.mu.Unlock()
		}
	}()
}

func (c *Changes) base() string {
	b, _ := os.ReadFile(filepath.Join(c.deploy, "builder-base"))
	return strings.TrimSpace(string(b))
}

// resetBuilder replaces the agent's copy with a fresh clone of main. The directory
// itself stays (the hand container has it mounted); only its contents change.
func (c *Changes) resetBuilder() error {
	entries, err := os.ReadDir(c.builder)
	if err != nil {
		return err
	}
	for _, e := range entries {
		if err := os.RemoveAll(filepath.Join(c.builder, e.Name())); err != nil {
			return err
		}
	}
	if out, err := git("", "clone", "-q", c.approved, c.builder); err != nil {
		return fmt.Errorf("clone: %v: %s", err, out)
	}
	url, _ := git(c.approved, "remote", "get-url", "origin")
	_, _ = git(c.builder, "remote", "set-url", "origin", url)
	_, _ = git(c.builder, "checkout", "-q", "-b", "builder")
	_, _ = git(c.builder, "config", "user.name", "harness-agent")
	_, _ = git(c.builder, "config", "user.email", "agent@factorio-harness.invalid")
	head, _ := git(c.builder, "rev-parse", "HEAD")
	if c.uid > 0 {
		_ = filepath.WalkDir(c.builder, func(p string, _ fs.DirEntry, _ error) error { return os.Lchown(p, c.uid, c.uid) })
	}
	return os.WriteFile(filepath.Join(c.deploy, "builder-base"), []byte(head+"\n"), 0o644)
}

// diff returns the agent's change as a patch against the commit its copy started from.
func (c *Changes) diff() (patch string, files []string, skipped []string, err error) {
	skipped = []string{}
	base := c.base()
	if base == "" {
		return "", nil, nil, fmt.Errorf("the agent's copy has no recorded base commit")
	}
	tmp, err := os.MkdirTemp("", "change-")
	if err != nil {
		return "", nil, nil, err
	}
	defer os.RemoveAll(tmp)
	if out, err := git("", "clone", "-q", "--no-checkout", c.approved, tmp); err != nil {
		return "", nil, nil, fmt.Errorf("clone: %s", out)
	}
	if out, err := git(tmp, "checkout", "-q", base); err != nil {
		return "", nil, nil, fmt.Errorf("checkout base: %s", out)
	}
	// Replace the tree with the agent's files (never its .git).
	entries, _ := os.ReadDir(tmp)
	for _, e := range entries {
		if e.Name() != ".git" {
			_ = os.RemoveAll(filepath.Join(tmp, e.Name()))
		}
	}
	err = filepath.WalkDir(c.builder, func(p string, d fs.DirEntry, err error) error {
		if err != nil {
			return nil
		}
		rel, _ := filepath.Rel(c.builder, p)
		if rel == "." {
			return nil
		}
		if rel == ".git" {
			return filepath.SkipDir
		}
		dst := filepath.Join(tmp, rel)
		switch {
		case d.IsDir():
			return os.MkdirAll(dst, 0o755)
		case d.Type().IsRegular():
			info, err := d.Info()
			if err != nil || info.Size() > maxFileBytes {
				skipped = append(skipped, rel)
				return nil
			}
			return copyFile(p, dst, info.Mode().Perm())
		default: // symlinks, devices: never followed
			skipped = append(skipped, rel)
			return nil
		}
	})
	if err != nil {
		return "", nil, nil, err
	}
	if out, err := git(tmp, "add", "-A"); err != nil {
		return "", nil, nil, fmt.Errorf("add: %s", out)
	}
	names, _ := git(tmp, "diff", "--cached", "--name-only")
	patch, _ = gitRaw(tmp, "diff", "--cached")
	return patch, lines(names), skipped, nil
}

func protectedHits(files []string) []string {
	hit := []string{} // never nil: JSON null breaks the HUD
	for _, f := range files {
		for _, p := range protectedPaths {
			if f == p || strings.HasPrefix(f, p) {
				hit = append(hit, f)
			}
		}
	}
	return hit
}

// check runs the gate. With deploy=false it only reports; with deploy=true a
// passing change is committed and handed to the supervisor.
func (c *Changes) check(deploy bool, message string) checkResult {
	var res checkResult
	add := func(name string, ok bool, out string) bool {
		res.Steps = append(res.Steps, step{Name: name, OK: ok, Output: clipOut(out)})
		return ok
	}
	patch, files, _, err := c.diff()
	if !add("read the agent's change", err == nil && len(files) > 0, errText(err, "no changes")) {
		return res
	}
	if hit := protectedHits(files); !add("no protected paths ("+strings.Join(protectedPaths, ", ")+")", len(hit) == 0, strings.Join(hit, "\n")) {
		return res
	}
	// From here on we work in the approved clone, and always leave it back on main.
	clean := func() {
		_, _ = git(c.approved, "reset", "-q", "--hard", "origin/main")
		_, _ = git(c.approved, "clean", "-qfd")
	}
	out, err := git(c.approved, "fetch", "-q", "origin")
	if !add("sync with main", err == nil, out) {
		return res
	}
	clean()
	pf := filepath.Join(c.deploy, "changes", time.Now().UTC().Format("20060102-150405")+".patch")
	_ = os.MkdirAll(filepath.Dir(pf), 0o755)
	_ = os.WriteFile(pf, []byte(patch), 0o644)
	if out, err := git(c.approved, "apply", "--index", pf); !add("applies cleanly on main", err == nil, out) {
		clean()
		return res
	}
	src := filepath.Join(c.approved, "bridge")
	out, _ = run(src, "gofmt", "-l", ".")
	if !add("gofmt", out == "", out) {
		clean()
		return res
	}
	if out, err := run(src, "go", "vet", "./..."); !add("go vet", err == nil, out) {
		clean()
		return res
	}
	next := filepath.Join(c.deploy, "bridge.next")
	if out, err := run(src, "go", "build", "-o", next+".tmp", "."); !add("go build", err == nil, out) {
		clean()
		return res
	}
	if !deploy {
		_ = os.Remove(next + ".tmp")
		clean()
		res.OK = true
		return res
	}
	if strings.TrimSpace(message) == "" {
		message = "change approved in the HUD"
	}
	out, err = git(c.approved, "-c", "user.name=harness-builder", "-c", "user.email=builder@factorio-harness.invalid",
		"commit", "-q", "-m", message, "-m", "Proposed by the harness agent, approved by a human in the Changes tab.")
	if !add("commit", err == nil, out) {
		clean()
		return res
	}
	res.Commit, _ = git(c.approved, "log", "-1", "--format=%h %s")
	if err := os.Rename(next+".tmp", next); !add("hand the build to the supervisor", err == nil, errText(err, "")) {
		clean()
		return res
	}
	// The agent starts its next change from what just went live.
	if err := c.resetBuilder(); err != nil {
		log.Printf("changes: reset after approve: %v", err)
	}
	res.OK = true
	return res
}

// --- HTTP ---

// humanOnly lets Approve and Reject through only from the network your browser
// comes from (APPROVE_FROM, a CIDR such as your private network's range). The
// agent's hand shares this container's network, so it can reach the bridge on
// loopback or the container's own address; neither is in that range. Without
// this the agent could approve its own change with curl.
func humanOnly(h http.HandlerFunc) http.HandlerFunc {
	_, allowed, err := net.ParseCIDR(os.Getenv("APPROVE_FROM"))
	if err != nil {
		log.Printf("changes: APPROVE_FROM unset or invalid (%v): approve/reject disabled", err)
	}
	return func(w http.ResponseWriter, r *http.Request) {
		host, _, _ := net.SplitHostPort(r.RemoteAddr)
		ip := net.ParseIP(host)
		log.Printf("changes: %s %s from %s", r.Method, r.URL.Path, r.RemoteAddr)
		if allowed == nil || ip == nil || ip.IsLoopback() || isOwnAddress(ip) || !allowed.Contains(ip) {
			http.Error(w, "approve and reject are for the human in the HUD, not the agent", http.StatusForbidden)
			return
		}
		h(w, r)
	}
}

// isOwnAddress: the container's own IPs (the hand can reach those too).
func isOwnAddress(ip net.IP) bool {
	addrs, _ := net.InterfaceAddrs()
	for _, a := range addrs {
		if n, ok := a.(*net.IPNet); ok && n.IP.Equal(ip) {
			return true
		}
	}
	return false
}

func (c *Changes) serveList(w http.ResponseWriter, _ *http.Request) {
	if !c.enabled() {
		writeJSON(w, map[string]any{"enabled": false})
		return
	}
	c.mu.Lock()
	patch, files, skipped, err := c.diff()
	c.mu.Unlock()
	writeJSON(w, map[string]any{
		"enabled":     true,
		"files":       files,
		"protected":   protectedHits(files),
		"protected_p": protectedPaths,
		"skipped":     skipped,
		"patch":       patch,
		"error":       errText(err, ""),
		"base":        short(c.base()),
		"last_deploy": strings.TrimSpace(readText(filepath.Join(c.deploy, "last-deploy"))),
	})
}

func (c *Changes) serveCheck(w http.ResponseWriter, r *http.Request) { c.serveRun(w, r, false) }

func (c *Changes) serveApprove(w http.ResponseWriter, r *http.Request) { c.serveRun(w, r, true) }

func (c *Changes) serveRun(w http.ResponseWriter, r *http.Request, deploy bool) {
	if !c.enabled() {
		http.Error(w, "changes not configured", http.StatusServiceUnavailable)
		return
	}
	var req struct {
		Message string `json:"message"`
	}
	_ = json.NewDecoder(r.Body).Decode(&req)
	c.mu.Lock()
	res := c.check(deploy, req.Message)
	c.mu.Unlock()
	writeJSON(w, res)
	if deploy && res.OK {
		log.Printf("changes: approved %s, handing over to the supervisor", res.Commit)
		go func() { time.Sleep(time.Second); os.Exit(0) }()
	}
}

func (c *Changes) serveReject(w http.ResponseWriter, _ *http.Request) {
	if !c.enabled() {
		http.Error(w, "changes not configured", http.StatusServiceUnavailable)
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if patch, files, _, err := c.diff(); err == nil && len(files) > 0 {
		pf := filepath.Join(c.deploy, "changes", time.Now().UTC().Format("20060102-150405")+".rejected.patch")
		_ = os.MkdirAll(filepath.Dir(pf), 0o755)
		_ = os.WriteFile(pf, []byte(patch), 0o644)
	}
	if err := c.resetBuilder(); err != nil {
		http.Error(w, err.Error(), http.StatusInternalServerError)
		return
	}
	writeJSON(w, map[string]any{"ok": true})
}

// status for the System tab and harness_status (cheap: no diff).
func (c *Changes) status() map[string]any {
	if !c.enabled() {
		return map[string]any{"status": "not configured"}
	}
	return map[string]any{
		"agent_copy":   c.builder + " (in the agent's hand container at /work)",
		"based_on":     short(c.base()),
		"protected":    protectedPaths,
		"last_deploy":  strings.TrimSpace(readText(filepath.Join(c.deploy, "last-deploy"))),
		"approved_dir": c.approved,
	}
}

// --- helpers ---

// git runs git in a bridge-owned repo (never the agent's copy, except to clone into it).
func git(dir string, args ...string) (string, error) {
	out, err := gitRaw(dir, args...)
	return strings.TrimSpace(out), err
}

func gitRaw(dir string, args ...string) (string, error) {
	if dir != "" {
		args = append([]string{"-C", dir}, args...)
	}
	// The agent's copy is owned by the agent's user; git refuses to touch a repo
	// owned by someone else unless told it's safe. We only clone into it.
	args = append([]string{"-c", "safe.directory=*"}, args...)
	cmd := exec.Command("git", args...)
	cmd.Env = append(os.Environ(), "GIT_TERMINAL_PROMPT=0")
	out, err := cmd.CombinedOutput()
	return string(out), err
}

func run(dir, name string, args ...string) (string, error) {
	cmd := exec.Command(name, args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "CGO_ENABLED=0")
	out, err := cmd.CombinedOutput()
	return strings.TrimSpace(string(out)), err
}

func isAncestor(repo, a, b string) bool {
	_, err := git(repo, "merge-base", "--is-ancestor", a, b)
	return err == nil
}

func copyFile(src, dst string, mode fs.FileMode) error {
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()
	out, err := os.OpenFile(dst, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, mode)
	if err != nil {
		return err
	}
	_, err = io.Copy(out, in)
	if cerr := out.Close(); err == nil {
		err = cerr
	}
	return err
}

func lines(s string) []string {
	out := []string{}
	for _, l := range strings.Split(s, "\n") {
		if strings.TrimSpace(l) != "" {
			out = append(out, l)
		}
	}
	return out
}

func readText(p string) string { b, _ := os.ReadFile(p); return string(b) }

func short(sha string) string {
	if len(sha) > 8 {
		return sha[:8]
	}
	return sha
}

func errText(err error, fallback string) string {
	if err != nil {
		return err.Error()
	}
	return fallback
}

func clipOut(s string) string {
	if len(s) > 4000 {
		return s[:4000] + "\n…"
	}
	return s
}
