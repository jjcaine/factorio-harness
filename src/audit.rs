//! The action log: one line in data/actions.jsonl for every game tool call, proposal, approval and change to the notes.
use crate::setup::data_dir;
use std::io::Write;
use std::sync::OnceLock;

// Tool functions can't see the session id, so main stores it here once the agent exists.
// `OnceLock` is a value that can be set exactly once and then read from anywhere.
pub static SESSION_ID: OnceLock<String> = OnceLock::new();

/// Append one line to data/actions.jsonl: what was proposed, what John decided, what happened.
/// `approved` is None (null in the file) for actions that don't ask.
/// The agent has no file tools, so only the harness writes here.
pub fn audit(tool: &str, input: &serde_json::Value, approved: Option<bool>, answer: &str, result: &Result<String, String>) {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = serde_json::json!({
        "unix_time": seconds,
        "session": SESSION_ID.get(),
        "tool": tool,
        "input": input,
        "approved": approved,
        "answer": answer,
        "result": match result { Ok(r) => r, Err(e) => e },
        "ok": result.is_ok(),
    });
    let dir = data_dir();
    let written = std::fs::create_dir_all(&dir).and_then(|_| {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true) // only ever add to the end
            .open(format!("{dir}/actions.jsonl"))?;
        writeln!(file, "{line}")
    });
    if let Err(e) = written {
        eprintln!("\x1b[31mWARNING: could not write the audit log: {e}\x1b[0m");
    }
}
