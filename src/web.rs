//! The web page (src/page.html): chat with the agent and watch what it does, at http://127.0.0.1:4747.
//!
//! A tiny web server on its own thread, reachable only from this computer. It answers five requests:
//! - `GET /`: the page
//! - `GET /trace?from=N`: the model log (data/traces/ask.jsonl) from byte N on. The page makes sense of it.
//! - `GET /state`: what the harness is doing now, the tools, and the drafts waiting for approval
//! - `POST /send`: a line typed on the page, treated like one typed in the terminal
//! - `POST /run`: a human runs a tool or a draft themselves. The model isn't involved.
use crate::audit::SESSION_ID;
use crate::input::{self, PENDING};
use crate::lua_tools::{REPO, RunError, parse, run_by_human};
use crate::setup::data_dir;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const ADDRESS: &str = "127.0.0.1:4747";
const MAX_MESSAGE: usize = 64_000;

/// True while the agent is working on an answer.
pub static BUSY: AtomicBool = AtomicBool::new(false);
/// The harness's last message to the human, such as why an `/approve` failed.
pub static NOTE: Mutex<String> = Mutex::new(String::new());

/// Start the server. If it can't start, the terminal chat still works.
pub fn start() {
    let listener = match TcpListener::bind(ADDRESS) {
        Ok(listener) => listener,
        Err(e) => return eprintln!("\x1b[31mWARNING: no web page, {ADDRESS} is not available: {e}\x1b[0m"),
    };
    eprintln!("web page: http://{ADDRESS}");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // One short-lived thread per request. An error means the browser went away: ignore it.
            std::thread::spawn(move || answer(stream).ok());
        }
    });
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    // `take` caps how much we read, so a huge request can't fill memory.
    let mut reader = BufReader::new(stream.try_clone()?.take(MAX_MESSAGE as u64 + 16_000));

    // The first line looks like `GET /state HTTP/1.1`. Header lines follow, up to an empty line.
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut words = first.split_whitespace();
    let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let (mut host, mut origin, mut length) = (String::new(), String::new(), 0);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else { continue };
        match name.to_ascii_lowercase().as_str() {
            "host" => host = value.trim().to_string(),
            "origin" => origin = value.trim().to_string(),
            "content-length" => length = value.trim().parse().unwrap_or(usize::MAX),
            _ => {}
        }
    }

    // Other websites open in your browser can also send requests to this address. Browsers say
    // where a request came from, so refuse any that didn't come from our own page.
    let ours = [ADDRESS, "localhost:4747"].contains(&host.as_str());
    if !ours || (method == "POST" && origin != format!("http://{host}")) {
        return reply(&mut stream, "403 Forbidden", "text/plain", b"only the harness's own page may use this");
    }

    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    match (method, route) {
        ("GET", "/") => reply(&mut stream, "200 OK", "text/html", include_bytes!("page.html")),
        ("GET", "/state") => reply(&mut stream, "200 OK", "application/json", state().to_string().as_bytes()),
        ("GET", "/trace") => {
            let from = query.strip_prefix("from=").and_then(|n| n.parse().ok()).unwrap_or(0);
            reply(&mut stream, "200 OK", "text/plain", &trace(from)?)
        }
        ("POST", _) if length > MAX_MESSAGE => reply(&mut stream, "413 Content Too Large", "text/plain", b"that is too long to send"),
        ("POST", "/run") => {
            let mut body = vec![0; length];
            reader.read_exact(&mut body)?;
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            let text = |key: &str| body[key].as_str().unwrap_or("").to_string();
            eprintln!("[web page] run {} {}", text("name"), body["args"]);
            match run_by_human(&text("name"), body["draft"] == true, &text("file"), &body["args"]) {
                Ok(result) => reply(&mut stream, "200 OK", "text/plain", result.as_bytes()),
                Err(RunError::Changed) => reply(&mut stream, "409 Conflict", "text/plain", b"the code changed"),
                Err(RunError::Failed(why)) => reply(&mut stream, "422 Unprocessable Content", "text/plain", why.as_bytes()),
            }
        }
        ("POST", "/send") => {
            let mut body = vec![0; length];
            reader.read_exact(&mut body)?;
            let text = String::from_utf8_lossy(&body).trim().to_string();
            if text.is_empty() {
                return reply(&mut stream, "400 Bad Request", "text/plain", b"the message is empty");
            }
            if BUSY.load(Ordering::SeqCst) && PENDING.lock().unwrap().is_none() {
                return reply(&mut stream, "409 Conflict", "text/plain", b"the agent is still working; wait for its answer");
            }
            eprintln!("[web page] {text}");
            input::push(&text);
            reply(&mut stream, "200 OK", "text/plain", b"sent")
        }
        _ => reply(&mut stream, "404 Not Found", "text/plain", b"no such page"),
    }
}

fn reply(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let length = body.len();
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n")?;
    stream.write_all(body)
}

/// The model log from byte `from` to the last complete line.
fn trace(from: u64) -> std::io::Result<Vec<u8>> {
    let mut file = std::fs::File::open(format!("{}/traces/ask.jsonl", data_dir()))?;
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    bytes.truncate(end);
    Ok(bytes)
}

fn state() -> Value {
    json!({
        "session": SESSION_ID.get(),
        "busy": BUSY.load(Ordering::SeqCst),
        "pending": *PENDING.lock().unwrap(),
        "note": *NOTE.lock().unwrap(),
        "tools": lua_files(&format!("{REPO}/tools")),
        "drafts": lua_files(&format!("{}/proposed", data_dir())),
    })
}

/// Every Lua file in a folder, sorted by name.
fn lua_files(folder: &str) -> Vec<Value> {
    let mut paths: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).collect();
    paths.retain(|p| p.extension().is_some_and(|e| e == "lua"));
    paths.sort();
    let describe = |path: &std::path::PathBuf| {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let file = std::fs::read_to_string(path).unwrap_or_default();
        match parse(&name, &file) {
            Ok(t) => {
                let inputs: Vec<Value> =
                    t.inputs.iter().map(|i| json!({ "name": i.name, "kind": i.kind, "optional": i.optional, "about": i.about })).collect();
                json!({ "name": name, "file": file, "signature": t.signature(), "access": t.access, "description": t.description, "inputs": inputs })
            }
            Err(e) => json!({ "name": name, "file": file, "signature": name, "access": "broken", "description": e }),
        }
    };
    paths.iter().map(describe).collect()
}
