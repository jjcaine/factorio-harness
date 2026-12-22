//! Review a change before it's committed. A read-only agent checks a diff against the project's
//! rules and plan, with build evidence gathered by the harness. Design: devlog/2026-12-21.md.
//! cargo run --example review                  (staged changes)
//! cargo run --example review -- main..HEAD    (a range of commits)
//! cargo run --example review -- a16f13e       (one commit's own change)
//! The review prints and is saved to data/reviews.jsonl; then ask follow-up questions.
//! Empty line or Ctrl-D quits.
mod common;
use nanocode::agent::events::AgentEventKind;
use nanocode::{Codex, Model, Tools};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Larger diffs or files are cut (diff) or refused (file), to keep model calls small and cheap.
const MAX_DIFF_BYTES: usize = 200_000;
const MAX_FILE_BYTES: usize = 200_000;

// Tool functions can't take extra arguments from main, so main stores these once at startup.
/// The throwaway checkout of the code under review; `read_file` reads from here.
static CHECKOUT: OnceLock<PathBuf> = OnceLock::new();
/// Values that must never be sent to the model (see `load_blocked`).
static BLOCKED: OnceLock<Vec<String>> = OnceLock::new();

// ---------- What to review ----------

/// What the human asked to review, turned into git arguments.
struct Target {
    label: String,          // for the record: "staged", "main..HEAD", "a16f13e"
    diff_args: Vec<String>, // what goes after `git diff`
    checkout: String,       // the commit the build checkout starts from
    staged: bool,           // also apply the staged changes on top of `checkout`
}

fn parse_target(arg: Option<&str>) -> Result<Target, String> {
    // `let ... else` runs the else block when the pattern doesn't match: here, no argument given.
    let Some(spec) = arg else {
        return Ok(Target {
            label: "staged".to_string(),
            diff_args: vec!["--cached".to_string()],
            checkout: "HEAD".to_string(),
            staged: true,
        });
    };
    // Only characters that appear in commit names and ranges. Nothing may start with `-`:
    // git would read it as an option, and `git diff --output=<file>` writes a file.
    let allowed = |c: char| c.is_ascii_alphanumeric() || "._/~^@{}-".contains(c);
    let starts_with_dash = spec.split("..").any(|part| part.trim_start_matches('.').starts_with('-'));
    if spec.is_empty() || !spec.chars().all(allowed) || starts_with_dash {
        return Err(format!("not a commit or range git can review safely: {spec:?}"));
    }
    match spec.rsplit_once("..") {
        // A range `A..B` (or `A...B`): review that diff, build the end of it (HEAD if left empty).
        Some((_, end)) => {
            let end = end.trim_start_matches('.');
            Ok(Target {
                label: spec.to_string(),
                diff_args: vec![spec.to_string()],
                checkout: if end.is_empty() { "HEAD".to_string() } else { end.to_string() },
                staged: false,
            })
        }
        // One commit: `X^!` means "X compared with its parent", that commit's own change.
        None => Ok(Target {
            label: spec.to_string(),
            diff_args: vec![format!("{spec}^!")],
            checkout: spec.to_string(),
            staged: false,
        }),
    }
}

// ---------- Running git and cargo ----------

/// Run git in `dir` with plain arguments (no shell), optionally feeding `input` on stdin.
/// Returns what git printed, or an error with what it complained about.
fn git(dir: &Path, args: &[&str], input: Option<&str>) -> common::Result<String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(text) = input {
        // `take()` moves the pipe out of `child`, so it closes at the end of this block and git
        // sees the end of its input.
        let mut stdin = child.stdin.take().ok_or("git: no stdin")?;
        stdin.write_all(text.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let complaint = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git {} failed: {}", args.join(" "), complaint.trim()).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// A throwaway checkout of exactly the code under review, made with `git worktree`.
struct Checkout {
    repo: PathBuf,
    path: PathBuf,
}

// `Drop` is code Rust runs automatically when a value goes away: here, when main ends, or
// returns early with an error, the checkout is deleted.
impl Drop for Checkout {
    fn drop(&mut self) {
        let path = self.path.to_string_lossy().to_string();
        if let Err(e) = git(&self.repo, &["worktree", "remove", "--force", &path], None) {
            eprintln!("could not delete the review checkout at {path}: {e}");
        }
    }
}

fn make_checkout(repo: &Path, target: &Target) -> common::Result<Checkout> {
    // `--end-of-options` makes git read the name as a commit even if it looks like an option.
    let name = format!("{}^{{commit}}", target.checkout); // `{{` is a literal `{` inside format!
    let commit = git(repo, &["rev-parse", "--verify", "--end-of-options", &name], None)?;
    let path = std::env::temp_dir().join(format!("factorio-review-{}", std::process::id()));
    let path_text = path.to_string_lossy().to_string();
    git(repo, &["worktree", "add", "--detach", &path_text, commit.trim()], None)?;
    // From here on, the checkout is deleted when `checkout` goes away, even if a step below fails.
    let checkout = Checkout { repo: repo.to_path_buf(), path };
    if target.staged {
        let staged = git(repo, &["diff", "--cached", "--binary", "--no-ext-diff"], None)?;
        if !staged.is_empty() {
            git(&checkout.path, &["apply", "--index"], Some(&staged))?;
        }
    }
    Ok(checkout)
}

/// One build check's result, as it goes to the model and into the record.
struct CheckResult {
    command: String,
    ok: bool,
    warnings: usize,
    output_tail: String,
}

/// Run one cargo command in the checkout. Its build cache lives in target/review in the real
/// repo, so only the first review compiles nanocode from scratch.
fn cargo_check(checkout: &Checkout, args: &[&str]) -> CheckResult {
    let command = format!("cargo {}", args.join(" "));
    eprintln!("running {command} in a clean checkout (the first time can take a few minutes)...");
    let result = Command::new("cargo")
        .args(args)
        .current_dir(&checkout.path)
        .env("CARGO_TARGET_DIR", checkout.repo.join("target").join("review"))
        .stdin(Stdio::null())
        .output();
    let out = match result {
        Ok(out) => out,
        Err(e) => {
            return CheckResult { command, ok: false, warnings: 0, output_tail: format!("could not run cargo: {e}") };
        }
    };
    let mut text = String::from_utf8_lossy(&out.stderr).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stdout));
    // Don't send local paths (which include the user name) to the model.
    text = text.replace(&checkout.path.to_string_lossy().to_string(), "<checkout>");
    if let Ok(home) = std::env::var("HOME") {
        text = text.replace(&home, "~");
    }
    // Lines like `warning: unused variable`, not the `... generated 3 warnings` summary.
    let warnings = text
        .lines()
        .filter(|line| line.starts_with("warning:") && !line.contains("generated"))
        .count();
    let lines: Vec<&str> = text.lines().collect();
    let mut output_tail = lines[lines.len().saturating_sub(60)..].join("\n");
    if !find_secrets(&output_tail, blocked()).is_empty() {
        output_tail = "[output withheld: the secrets scan matched it]".to_string();
    }
    let ok = out.status.success();
    let verdict = if ok { "passed" } else { "FAILED" };
    eprintln!("  {verdict}, {warnings} warning(s)");
    CheckResult { command, ok, warnings, output_tail }
}

// ---------- The secrets scan (plain code, runs before anything goes to the model) ----------

/// Every value in .env.local (API key, RCON password and address, tokens), plus the host part of
/// the RCON address. More can be added as REVIEW_BLOCKLIST=a,b,c in .env.local. Values shorter
/// than 6 characters are skipped: they'd match ordinary text.
fn load_blocked(repo: &Path) -> Vec<String> {
    let mut blocked = Vec::new();
    let entries = match dotenvy::from_filename_iter(repo.join(".env.local")) {
        Ok(entries) => entries,
        Err(_) => {
            eprintln!("\x1b[33mwarning: no .env.local, so the secrets scan only checks address patterns\x1b[0m");
            return blocked;
        }
    };
    // `.flatten()` skips lines that failed to parse.
    for (key, value) in entries.flatten() {
        let mut pieces = vec![value.clone()];
        if key == "REVIEW_BLOCKLIST" {
            pieces = value.split(',').map(|piece| piece.trim().to_string()).collect();
        }
        if key == "FACTORIO_RCON_ADDR"
            && let Some((host, _port)) = value.rsplit_once(':')
        {
            pieces.push(host.to_string());
        }
        for piece in pieces {
            if piece.len() >= 6 {
                blocked.push(piece);
            }
        }
    }
    blocked
}

fn blocked() -> &'static [String] {
    BLOCKED.get().map(|values| values.as_slice()).unwrap_or(&[])
}

/// Return where secrets appear in `text` (line numbers and kind), never the secrets themselves.
fn find_secrets(text: &str, blocked: &[String]) -> Vec<String> {
    // Built at runtime so this file doesn't trip its own scan when it's reviewed.
    let tailnet_suffix = [".ts", "net"].join(".");
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let n = index + 1;
        if blocked.iter().any(|value| line.contains(value.as_str())) {
            found.push(format!("line {n}: a value from .env.local"));
        }
        if has_tailnet_address(line) {
            found.push(format!("line {n}: a tailnet address (100.64 to 100.127)"));
        }
        if line.contains(&tailnet_suffix) {
            found.push(format!("line {n}: a tailnet hostname"));
        }
    }
    found
}

/// True if the line holds an IPv4 address in the tailnet range: 100.64.x.x to 100.127.x.x.
fn has_tailnet_address(line: &str) -> bool {
    // Split the line into runs of digits and dots, like "100.101.2.3".
    for token in line.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
        let numbers: Vec<Option<u8>> = token.split('.').map(|part| part.parse::<u8>().ok()).collect();
        // `windows(4)` looks at every four neighbouring parts, so "1.100.64.2.3" is caught too.
        for four in numbers.windows(4) {
            if four.iter().all(|part| part.is_some()) && four[0] == Some(100) && matches!(four[1], Some(64..=127)) {
                return true;
            }
        }
    }
    false
}

// ---------- The one tool ----------

/// Only plain paths inside the repo: no `/etc/...`, no `../`, nothing inside `.git`.
fn check_path(path: &str) -> Result<(), String> {
    let plain = Path::new(path)
        .components()
        .all(|part| matches!(part, Component::Normal(name) if name != ".git"));
    if path.is_empty() || !plain {
        return Err(format!("not allowed: {path:?}. Use a path from the repo root, like examples/ask.rs"));
    }
    Ok(())
}

#[nanocode::tool(
    description = "Read a text file from the code under review, by its path from the repo root, e.g. `NEXT.md` or `examples/ask.rs`. Files git ignores (secrets, data, build output) are refused."
)]
async fn read_file(path: String) -> std::io::Result<String> {
    check_path(&path).map_err(std::io::Error::other)?;
    let root = CHECKOUT.get().ok_or_else(|| std::io::Error::other("no checkout"))?;
    // `git check-ignore -q` exits with success when git ignores the path (.env.local, PRIVATE.md, data/).
    let ignored = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["check-ignore", "-q", "--"])
        .arg(&path)
        .status()?
        .success();
    if ignored {
        return Err(std::io::Error::other(format!("{path} is ignored by git, so it's off limits")));
    }
    // A symlink could still lead outside the checkout, so check where the path really goes.
    let real = root.join(&path).canonicalize()?;
    if !real.starts_with(root.canonicalize()?) {
        return Err(std::io::Error::other(format!("{path} leads outside the repo")));
    }
    let bytes = std::fs::read(&real)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(std::io::Error::other(format!("{path} is too big ({} bytes)", bytes.len())));
    }
    let text = String::from_utf8(bytes).map_err(|_| std::io::Error::other(format!("{path} isn't a text file")))?;
    let found = find_secrets(&text, blocked());
    if !found.is_empty() {
        return Err(std::io::Error::other(format!("{path} withheld by the secrets scan: {}", found.join("; "))));
    }
    Ok(text)
}

// ---------- The record ----------

/// The model ends its review with `VERDICT: accept`, `VERDICT: needs eyes` or `VERDICT: reject`.
/// Read the last such line; anything else is recorded as "unparsed" rather than guessed.
fn parse_verdict(review: &str) -> &'static str {
    for line in review.lines().rev() {
        // Ignore Markdown decoration like **VERDICT:** or `VERDICT: accept`.
        let line = line.replace(['*', '`'], "").trim().to_lowercase();
        if let Some(rest) = line.strip_prefix("verdict:") {
            return match rest.trim() {
                "accept" => "accept",
                "needs eyes" => "needs eyes",
                "reject" => "reject",
                _ => "unparsed",
            };
        }
    }
    "unparsed"
}

/// Append one line to data/reviews.jsonl. Only the harness writes here; the agent has no write tools.
fn save_record(record: &serde_json::Value) {
    let dir = std::env::var("HARNESS_DATA").unwrap_or_else(|_| "data".to_string());
    let written = std::fs::create_dir_all(&dir).and_then(|_| {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true) // only ever add to the end
            .open(format!("{dir}/reviews.jsonl"))?;
        writeln!(file, "{record}")
    });
    match written {
        Ok(()) => eprintln!("saved to {dir}/reviews.jsonl"),
        Err(e) => eprintln!("\x1b[31mWARNING: could not write the review record: {e}\x1b[0m"),
    }
}

fn unix_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn check_json(check: &CheckResult) -> serde_json::Value {
    serde_json::json!({ "command": check.command, "ok": check.ok, "warnings": check.warnings, "output_tail": check.output_tail })
}

// ---------- main ----------

fn main() -> common::Result<()> {
    // 1. What to review, and the diff itself. The harness fetches it, so the model can't pick.
    let arg = std::env::args().nth(1);
    let target = parse_target(arg.as_deref())?;
    let repo = PathBuf::from(git(Path::new("."), &["rev-parse", "--show-toplevel"], None)?.trim());
    BLOCKED.set(load_blocked(&repo)).ok();

    let mut diff_args = vec!["diff", "--no-ext-diff", "--no-color"];
    diff_args.extend(target.diff_args.iter().map(|a| a.as_str()));
    diff_args.push("--"); // everything before this is a commit or option, never a file name
    let mut diff = git(&repo, &diff_args, None)?;
    if diff.trim().is_empty() {
        eprintln!("nothing to review for {} (to review your changes, `git add` them first)", target.label);
        return Ok(());
    }
    if diff.len() > MAX_DIFF_BYTES {
        // Cut at a character boundary: Rust strings are UTF-8 and can't be split mid-character.
        let mut end = MAX_DIFF_BYTES;
        while !diff.is_char_boundary(end) {
            end -= 1;
        }
        diff.truncate(end);
        diff.push_str("\n[diff cut here: too long]\n");
    }
    let mut name_args = diff_args.clone();
    name_args.insert(1, "--name-only");
    let files: Vec<String> = git(&repo, &name_args, None)?.lines().map(|f| f.to_string()).collect();
    let head = git(&repo, &["rev-parse", "--short", "HEAD"], None)?.trim().to_string();
    // A fingerprint of the exact diff: if the code changes after this review, it won't match.
    let diff_hash = git(&repo, &["hash-object", "--stdin"], Some(&diff))?.trim().to_string();
    eprintln!("reviewing: {} (HEAD {head}, {} file(s))", target.label, files.len());

    // 2. Secrets scan, before anything goes to the model. On a match, stop here.
    let found = find_secrets(&diff, blocked());
    if !found.is_empty() {
        eprintln!("\x1b[31m━━ SECRETS SCAN FAILED: nothing was sent to the model ━━\x1b[0m");
        for place in &found {
            eprintln!("  diff {place}");
        }
        save_record(&serde_json::json!({
            "unix_time": unix_time(), "target": target.label, "head": head, "diff_hash": diff_hash,
            "files": files, "secrets_scan": "fail", "verdict": "reject",
            "review": format!("Stopped by the harness's secrets scan: {}", found.join("; ")),
        }));
        return Ok(());
    }
    eprintln!("secrets scan: pass");

    // 3. Build evidence, in a clean checkout of exactly this code. Deleted when main ends.
    let checkout = make_checkout(&repo, &target)?;
    CHECKOUT.set(checkout.path.clone()).ok();
    let build = cargo_check(&checkout, &["build", "--all-targets"]);
    let clippy = cargo_check(&checkout, &["clippy", "--all-targets"]);

    // 4. The reviewer's instructions. They come from the working folder, so the human's current
    // version is used. Later they must live where a builder agent can't write.
    let instructions = std::fs::read_to_string(repo.join("prompts").join("review.md"))?;

    let mut first = format!(
        "Review this change.\n\nTarget: {} (HEAD {head})\nFiles changed:\n",
        target.label
    );
    for file in &files {
        first.push_str(&format!("- {file}\n"));
    }
    first.push_str("\nBuild checks, run by the harness in a clean checkout of exactly this code:\n");
    for check in [&build, &clippy] {
        let verdict = if check.ok { "passed" } else { "FAILED" };
        first.push_str(&format!("- `{}`: {verdict}, {} warning(s)\n", check.command, check.warnings));
        if !check.ok || check.warnings > 0 {
            first.push_str(&format!("```\n{}\n```\n", check.output_tail));
        }
    }
    first.push_str(&format!("\nThe diff:\n```diff\n{diff}```\n"));

    common::exec(async {
        let tools = Tools::builder()
            .without_defaults() // no file/shell/web tools: read_file is all it gets
            .tool(read_file)
            .build()?;
        let runtime = common::runtime(tools)?.build_async().await?;
        let (agent, mut events) = runtime
            .spawn()
            .instructions(instructions.as_str()) // replaces nanocode's default system prompt
            .backend::<Codex>()
            .model(Model::Luna)
            .build()
            .await?;
        let session = agent.session_id().to_string();
        eprintln!("session {session}\n");

        // 5. The review, then the record. Follow-ups are kept in the session, not the record.
        let mut message = first.clone();
        let mut is_review = true;
        loop {
            // Print tool calls and results while we wait for the model's answer.
            let mut result = std::pin::pin!(agent.prompt(message.as_str()).await?.result());
            let result = loop {
                nanocode_sync::select! {
                    Some(event) = events.recv() => show(&event.kind, event.payload.get()),
                    r = &mut result => break r?,
                }
            };
            let answer = result.final_message();
            println!("{answer}\n");

            if is_review {
                is_review = false;
                save_record(&serde_json::json!({
                    "unix_time": unix_time(), "target": target.label, "head": head, "diff_hash": diff_hash,
                    "files": files, "model": "luna", "session": session, "secrets_scan": "pass",
                    "build": check_json(&build), "clippy": check_json(&clippy),
                    "verdict": parse_verdict(answer), "review": answer,
                }));
                eprintln!("ask follow-up questions (empty line or Ctrl-D quits)");
            }

            // 6. Follow-up questions until an empty line.
            eprint!("> ");
            let line = nanocode::platform::spawn_blocking(|| {
                let mut s = String::new();
                std::io::stdin().read_line(&mut s).map(|_| s)
            })
            .await??;
            message = line.trim().to_string();
            if message.is_empty() {
                break;
            }
        }

        agent.flush().await?; // make sure the last turn is saved
        runtime.shutdown().await?;
        Ok(())
    })
    // `checkout` goes away here, so the throwaway checkout is deleted.
}

/// Print each tool call and result in full (copied from examples/ask.rs).
fn show(kind: &AgentEventKind, raw: &str) {
    let label = match kind {
        AgentEventKind::ToolCall => "\x1b[36m━━ TOOL CALL ━━\x1b[0m",
        AgentEventKind::ToolResult => "\x1b[32m━━ TOOL RESULT ━━\x1b[0m",
        AgentEventKind::RunError => "\x1b[31m━━ ERROR ━━\x1b[0m",
        _ => return,
    };
    let pretty = serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| raw.to_owned());
    eprintln!("{label}\n{pretty}\n");
}

// ---------- Tests (free, no model): cargo test --example review ----------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        let staged = parse_target(None).unwrap();
        assert!(staged.staged);
        assert_eq!(staged.diff_args, ["--cached"]);

        let range = parse_target(Some("main..HEAD")).unwrap();
        assert_eq!(range.diff_args, ["main..HEAD"]);
        assert_eq!(range.checkout, "HEAD");

        let open_range = parse_target(Some("a16f13e..")).unwrap();
        assert_eq!(open_range.checkout, "HEAD");

        let three_dots = parse_target(Some("main...feature")).unwrap();
        assert_eq!(three_dots.checkout, "feature");

        let commit = parse_target(Some("a16f13e")).unwrap();
        assert_eq!(commit.diff_args, ["a16f13e^!"]);
        assert_eq!(commit.checkout, "a16f13e");

        for bad in ["--output=x", "main..--output=x", "a b", "a;rm", "$(x)", ""] {
            assert!(parse_target(Some(bad)).is_err(), "should refuse {bad:?}");
        }
    }

    #[test]
    fn secrets() {
        // Built from parts so this file doesn't trip its own scan.
        let address = format!("connect to {}.{}.7.9:27015", 100, 101);
        assert_eq!(find_secrets(&address, &[]).len(), 1);
        let edge = format!("{}.{}.0.1", 100, 127);
        assert!(has_tailnet_address(&edge));
        assert!(!has_tailnet_address("100.63.0.1")); // just below the range
        assert!(!has_tailnet_address("100.128.0.1")); // just above
        assert!(!has_tailnet_address("version 1.100.64")); // not four numbers
        assert!(!has_tailnet_address("100.64.*"));

        let host = format!("factorio.tail1234{}", [".ts", "net"].join("."));
        assert_eq!(find_secrets(&host, &[]).len(), 1);

        let blocked = vec!["hunter2-password".to_string()];
        let found = find_secrets("line one\nlet p = \"hunter2-password\";", &blocked);
        assert_eq!(found, ["line 2: a value from .env.local"]);
        assert!(find_secrets("nothing to see", &blocked).is_empty());
    }

    #[test]
    fn paths() {
        assert!(check_path("NEXT.md").is_ok());
        assert!(check_path("examples/ask.rs").is_ok());
        for bad in ["", "/etc/passwd", "../secret", "examples/../../x", ".git/config", "a/.git/HEAD"] {
            assert!(check_path(bad).is_err(), "should refuse {bad:?}");
        }
    }

    #[test]
    fn verdicts() {
        assert_eq!(parse_verdict("review...\nVERDICT: accept"), "accept");
        assert_eq!(parse_verdict("review...\n**VERDICT:** needs eyes\n"), "needs eyes");
        assert_eq!(parse_verdict("`VERDICT: reject`"), "reject");
        assert_eq!(parse_verdict("VERDICT: maybe"), "unparsed");
        assert_eq!(parse_verdict("no verdict here"), "unparsed");
    }
}
