//! The agent's notes: what it remembers from one chat to the next. They live in data/notes.md, one
//! per line. The harness sends them with the first message of a chat, and the agent adds and deletes
//! them with the two tools below. A human can edit the file too; changes count from the next chat.
use crate::audit::audit;
use crate::rcon::run_lua;
use crate::setup::data_dir;
use std::io::{Error, ErrorKind, Result};
use std::sync::Mutex;

// The model can call tools at the same time. Holding this lock lets only one change the file at once.
static CHANGING: Mutex<()> = Mutex::new(());

fn path() -> String {
    format!("{}/notes.md", data_dir())
}

/// The whole file. No file yet means no notes; any other problem is an error, so that a file we
/// can't read is never overwritten.
fn read() -> Result<String> {
    match std::fs::read_to_string(path()) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

/// The number at the start of a note: "[3] 2026-12-23, ..." is 3. A line a human typed may have none.
fn number_of(line: &str) -> Option<u32> {
    line.strip_prefix('[')?.split_once(']')?.0.parse().ok()
}

/// `message` with the notes in front of it, for the first message of a chat. The web page splits the
/// two apart again (`toEntry` in page.html), so keep the tags the same in both places.
pub fn with_notes(message: &str) -> String {
    let notes = match read() {
        Ok(notes) if notes.trim().is_empty() => "none yet".to_string(),
        Ok(notes) => notes.trim().to_string(),
        Err(e) => format!("not available: {e}"),
    };
    eprintln!("\x1b[34m━━ NOTES SENT ━━\x1b[0m\n{notes}\n");
    format!("<notes>\nYour notes from earlier chats, each with the date and game tick when you saved it. They may be out of date: if the game says otherwise, believe the game and fix the note.\n{notes}\n</notes>\n\n{message}")
}

#[nanocode::tool(
    description = "Save a note for yourself. Your notes are all you keep from one chat to the next: you get them with the first message of each chat. Save one, without being asked, when you learn something that will matter later and that the game can't tell you: a plan or goal, what a human prefers, a name they use for a place (with its planet and coordinates), a lesson from something that went wrong. Don't save what you can look up or what changes by the minute, like inventories, health or research progress. `text`: one fact, in a sentence or two, that makes sense to someone who hasn't seen this chat. The harness adds a number, the date and the game tick. To change a note, save the new one and delete the old one with `delete_note`."
)]
pub async fn save_note(text: String) -> Result<String> {
    // Asking the game for its tick may wait on the network, so do it on another thread.
    let tick = nanocode::platform::spawn_blocking(|| run_lua("rcon.print(game.tick)")).await.map_err(Error::other)?;
    let result = add(&text, &tick.unwrap_or_else(|_| "unknown".to_string()));
    log("save_note", serde_json::json!({ "text": text }), &result);
    result
}

#[nanocode::tool(
    description = "Delete one of your notes, because it's wrong, out of date or replaced. `number`: the number in [brackets] at the start of the note."
)]
pub async fn delete_note(number: u32) -> Result<String> {
    let result = delete(number);
    log("delete_note", serde_json::json!({ "number": number }), &result);
    result
}

fn add(text: &str, tick: &str) -> Result<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" "); // one note is one line
    if text.is_empty() {
        return Err(Error::other("the note is empty"));
    }
    let _lock = CHANGING.lock().unwrap(); // let go when this function ends
    let mut notes = read()?;
    if !notes.is_empty() && !notes.ends_with('\n') {
        notes.push('\n'); // a human's editor may leave this out
    }
    let number = notes.lines().filter_map(number_of).max().unwrap_or(0) + 1;
    let note = format!("[{number}] {}, tick {tick}: {text}", today());
    std::fs::create_dir_all(data_dir())?;
    std::fs::write(path(), format!("{notes}{note}\n"))?;
    Ok(format!("saved: {note}"))
}

fn delete(number: u32) -> Result<String> {
    let _lock = CHANGING.lock().unwrap();
    let notes = read()?;
    // `partition` splits the lines in two: the ones to delete, and the ones to keep.
    let (gone, kept): (Vec<&str>, Vec<&str>) = notes.lines().partition(|line| number_of(line) == Some(number));
    if gone.is_empty() {
        return Err(Error::other(format!("there is no note {number}. Your notes now:\n{notes}")));
    }
    let kept: String = kept.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(path(), kept)?;
    Ok(format!("deleted: {}", gone.join("\n")))
}

/// Today's date, like 2026-12-23. Rust's standard library can't format dates, so ask the system.
fn today() -> String {
    let output = std::process::Command::new("date").arg("+%Y-%m-%d").output();
    output.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|_| "unknown date".to_string())
}

/// Deleted notes can still be found in the action log.
fn log(tool: &str, input: serde_json::Value, result: &Result<String>) {
    // The log wants the error as text; `as_ref` borrows the result instead of using it up.
    let result = result.as_ref().map(String::clone).map_err(|e| e.to_string());
    audit(tool, &input, None, "", &result);
}
