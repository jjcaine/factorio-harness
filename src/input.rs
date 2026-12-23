//! Everything a human types, from the terminal or the web page, arrives in one queue: the inbox.
//! The chat loop reads its next message from it, and `ask` reads a yes or no from it.
use crate::setup::Result;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{LazyLock, Mutex};

// A channel is a queue with two ends: any thread can put lines in, one reader takes them out.
// `LazyLock` creates it the first time it is used. `Mutex` lets only one reader wait at a time.
static INBOX: LazyLock<(Sender<String>, Mutex<Receiver<String>>)> = LazyLock::new(|| {
    let (sender, receiver) = channel();
    (sender, Mutex::new(receiver))
});

/// The action waiting for a yes or no, if there is one. The web page shows it.
pub static PENDING: Mutex<Option<String>> = Mutex::new(None);
/// True once the keyboard is closed (Ctrl-D).
static KEYBOARD_CLOSED: AtomicBool = AtomicBool::new(false);

/// Put one line in the inbox.
pub fn push(line: &str) {
    INBOX.0.send(line.trim().to_string()).ok();
}

/// Read the keyboard on its own thread for as long as the program runs.
pub fn start_keyboard() {
    std::thread::spawn(|| {
        loop {
            let mut line = String::new();
            // 0 bytes means Ctrl-D: an empty line tells the chat loop to quit.
            if !matches!(std::io::stdin().read_line(&mut line), Ok(n) if n > 0) {
                KEYBOARD_CLOSED.store(true, Ordering::SeqCst);
                push("");
                return;
            }
            push(&line);
        }
    });
}

fn wait(inbox: &Receiver<String>) -> String {
    match inbox.try_recv() {
        Ok(line) => line,
        Err(_) if KEYBOARD_CLOSED.load(Ordering::SeqCst) => String::new(),
        Err(_) => inbox.recv().unwrap_or_default(),
    }
}

/// The next chat message. Waits on a background thread, so the main one stays free.
pub async fn next() -> Result<String> {
    Ok(nanocode::platform::spawn_blocking(|| wait(&INBOX.1.lock().unwrap())).await?)
}

/// Show an action and wait for a human's answer.
pub async fn ask(action: String) -> Result<String> {
    Ok(nanocode::platform::spawn_blocking(move || {
        let inbox = INBOX.1.lock().unwrap();
        // Lines typed before the question was shown can't be an answer to it.
        while let Ok(line) = inbox.try_recv() {
            eprintln!("ignored (typed before the question): {line}");
        }
        eprintln!("\x1b[35m━━ ACTION PROPOSED ━━\x1b[0m\n{action}");
        eprint!("approve? y = yes, anything else = no (you can add a reason, e.g. \"n too chatty\"): ");
        *PENDING.lock().unwrap() = Some(action);
        let answer = wait(&inbox);
        *PENDING.lock().unwrap() = None;
        answer
    })
    .await?)
}
