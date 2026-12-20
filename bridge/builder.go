package main

import (
	"net/http"
	"os"
	"os/exec"
	"strings"
)

// The builder workspace: a separate, writable clone of this repo where an agent
// can change the harness. It is NOT the deployed checkout (REPO_DIR), which stays
// read-only; nothing in the workspace goes live without the check, deploy and
// approval steps (RFC 0002).
//
// Some paths inside it are protected: run-bridge.sh mounts them read-only, so the
// agent can't edit its own permissions or the infrastructure even with a shell.

// protectedPaths must match PROTECTED in infra/run-bridge.sh.
var protectedPaths = []string{"agent", "infra"}

// builderStatus reports what the workspace looks like right now, for the HUD's
// System tab and the agent's harness_status tool.
func builderStatus() map[string]any {
	dir := os.Getenv("BUILDER_DIR")
	if dir == "" {
		return map[string]any{"status": "not configured (BUILDER_DIR unset)"}
	}
	if _, err := os.Stat(dir + "/.git"); err != nil {
		return map[string]any{"status": "missing", "path": dir}
	}
	out := map[string]any{"path": dir, "protected_read_only": protectedPaths}
	out["branch"] = gitIn(dir, "rev-parse", "--abbrev-ref", "HEAD")
	out["head"] = gitIn(dir, "log", "-1", "--format=%h %s")
	out["changed_files"] = lines(gitIn(dir, "status", "--porcelain"))
	out["ahead_of_main"] = gitIn(dir, "rev-list", "--count", "origin/main..HEAD")
	if v, err := exec.Command("go", "version").Output(); err == nil {
		out["go"] = strings.TrimSpace(string(v))
	} else {
		out["go"] = "not installed"
	}
	return out
}

// gitIn runs git in dir as the agent user (the workspace belongs to it, and git
// refuses to work in a repo owned by someone else).
func gitIn(dir string, args ...string) string {
	cmd := exec.Command("git", append([]string{"-C", dir}, args...)...)
	cmd.SysProcAttr = agentUser()
	cmd.Env = agentEnv()
	b, err := cmd.Output()
	if err != nil {
		return "error: " + err.Error()
	}
	return strings.TrimSpace(string(b))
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
