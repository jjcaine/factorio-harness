//! Chat with the game in plain English, in a side terminal while you play.
//! Read-only tools: `evolution`, `position`.
//! Actions: `say` (posts to game chat, only after John types y), `mark` and `unmark` (place and
//! remove a map tag; no approval, because a tag can be undone).
//! Self-made tools: `api_docs`, `list_tools`, `propose_tool`, `run_tool`. The agent writes Lua tools;
//! none can run until you type `/approve <name>`, which saves it in tools/ and commits it.
//! cargo run --example ask                              (then type; empty line or Ctrl-D quits)
//! cargo run --example ask -- "what's my evolution?"    (that question first, then keep chatting)
mod common;
use nanocode::agent::events::AgentEventKind;
use nanocode::{Codex, Model, Tools};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;

// ---------- RCON: copied from examples/rcon.rs ----------

fn send(stream: &mut TcpStream, id: i32, kind: i32, body: &str) -> common::Result<()> {
    let size = (4 + 4 + body.len() + 2) as i32;
    let mut packet = Vec::new();
    packet.extend_from_slice(&size.to_le_bytes());
    packet.extend_from_slice(&id.to_le_bytes());
    packet.extend_from_slice(&kind.to_le_bytes());
    packet.extend_from_slice(body.as_bytes());
    packet.extend_from_slice(&[0, 0]);
    stream.write_all(&packet)?;
    Ok(())
}

fn receive(stream: &mut TcpStream) -> common::Result<(i32, String)> {
    let mut four = [0u8; 4];
    stream.read_exact(&mut four)?;
    let size = i32::from_le_bytes(four) as usize;
    let mut rest = vec![0u8; size];
    stream.read_exact(&mut rest)?;
    let id = i32::from_le_bytes(rest[0..4].try_into()?);
    let body = String::from_utf8_lossy(&rest[8..size - 2]).to_string();
    Ok((id, body))
}

fn rcon(command: &str) -> common::Result<String> {
    let address = std::env::var("FACTORIO_RCON_ADDR")?;
    let password = std::env::var("FACTORIO_RCON_PASSWORD")?;
    let mut stream = TcpStream::connect(address)?;
    send(&mut stream, 1, 3, &password)?; // type 3 = log in
    let (id, _) = receive(&mut stream)?;
    if id == -1 {
        return Err("RCON password rejected".into());
    }
    send(&mut stream, 2, 2, command)?; // type 2 = run a command
    let (_, body) = receive(&mut stream)?;
    Ok(body)
}

/// Run Lua in the game and return what it printed. A Lua error comes back as ordinary text, so
/// check for it here and turn it into a real error.
fn run_lua(lua: &str) -> Result<String, String> {
    let reply = rcon(&format!("/sc {lua}")).map_err(|e| e.to_string())?;
    if reply.contains("Cannot execute command") {
        return Err(reply);
    }
    Ok(reply.trim().to_string())
}

/// Planet names go inside Lua, so only allow plain names. Without this check the model could pass
/// something like `nauvis') game.player.die() --` and run its own Lua.
fn check_planet(planet: &str) -> std::io::Result<()> {
    if planet.is_empty() || !planet.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(std::io::Error::other(format!("not a valid planet name: {planet:?}")));
    }
    Ok(())
}

// ---------- Read-only tools ----------

#[nanocode::tool(
    description = "Read the enemy evolution factor (0 to 1) on a planet. Higher means stronger biters. Planet names are lowercase, e.g. nauvis."
)]
async fn evolution(planet: String) -> std::io::Result<f64> {
    check_planet(&planet)?;
    let lua = format!("rcon.print(game.forces.enemy.get_evolution_factor('{planet}'))");
    let reply = run_lua(&lua).map_err(std::io::Error::other)?;
    reply
        .trim()
        .parse::<f64>()
        .map_err(|_| std::io::Error::other(format!("expected a number, the game said: {reply}")))
}

#[nanocode::tool(
    description = "Where each online player's character is standing right now: name, planet, x, y. +x is east, +y is south. Call it again whenever you need a position; players move."
)]
async fn position() -> std::io::Result<String> {
    // `physical_position` is the character's body, even while the player looks at the map elsewhere.
    let lua = "local out = {} \
        for _, p in pairs(game.connected_players) do \
            table.insert(out, {name = p.name, planet = p.physical_surface.name, \
                x = math.floor(p.physical_position.x), y = math.floor(p.physical_position.y)}) \
        end \
        rcon.print(helpers.table_to_json(out))";
    let reply = run_lua(lua).map_err(std::io::Error::other)?;
    // Factorio writes an empty list as `{}`.
    if reply == "{}" || reply == "[]" {
        return Ok("nobody is online".to_string());
    }
    Ok(reply)
}

// ---------- The first action: say (design in devlog/2026-12-20.md) ----------

// Tool functions can't see the session id, so main stores it here once the agent exists.
// `OnceLock` is a value that can be set exactly once and then read from anywhere.
static SESSION_ID: OnceLock<String> = OnceLock::new();

#[nanocode::tool(
    description = "Post a short message (max 200 characters) to the in-game chat, shown as `[agent] <message>`. John must approve every call in his terminal; it can't be undone. If John declines, don't retry or rephrase: tell him and ask what he wants."
)]
async fn say(message: String) -> std::io::Result<String> {
    if message.trim().is_empty() || message.chars().count() > 200 {
        return Err(std::io::Error::other("message must be 1 to 200 characters"));
    }

    // The gate (for now inside the tool): show exactly what will happen, then wait for John.
    eprintln!("\x1b[35m━━ ACTION PROPOSED ━━\x1b[0m");
    eprintln!("say: post to game chat: [agent] {message}");
    eprintln!("this can't be undone.");
    eprint!("approve? y = yes, anything else = no (you can add a reason, e.g. \"n too chatty\"): ");
    let answer = nanocode::platform::spawn_blocking(|| {
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).map(|_| s)
    })
    .await??;
    let answer = answer.trim().to_string();
    let approved = answer == "y" || answer == "yes";

    let result = if approved {
        let lua = format!("/sc game.print(\"[agent] \" .. \"{}\") rcon.print(\"ok\")", lua_escape(&message));
        match rcon(&lua) {
            Ok(reply) if reply.trim() == "ok" => Ok("posted to game chat".to_string()),
            Ok(reply) => Err(format!("the game said: {reply}")),
            Err(e) => Err(e.to_string()),
        }
    } else {
        // Everything after the first word is the reason ("n too chatty" -> "too chatty").
        let reason = answer.split_once(' ').map(|(_, r)| r.trim()).unwrap_or("no reason given");
        Err(format!("declined by John: {reason}"))
    };

    audit("say", &serde_json::json!({ "message": message }), Some(approved), &answer, &result);
    result.map_err(std::io::Error::other)
}

// ---------- Actions that can be undone: mark and unmark (no approval) ----------

#[nanocode::tool(
    description = "Place a tag on the map, shown as `[agent] <text>` (text max 100 characters). Returns the tag's id; `unmark` needs it to remove the tag. For a player's own location, call `position` first."
)]
async fn mark(planet: String, x: f64, y: f64, text: String) -> std::io::Result<String> {
    check_planet(&planet)?;
    if text.trim().is_empty() || text.chars().count() > 100 {
        return Err(std::io::Error::other("text must be 1 to 100 characters"));
    }
    // Factorio happily tags unexplored map, so check first. Maps are explored in 32x32 chunks.
    let lua = format!(
        "local s = game.surfaces['{planet}'] \
        if not s then rcon.print('no such planet in this game') return end \
        if not game.forces.player.is_chunk_charted(s, {{math.floor({x} / 32), math.floor({y} / 32)}}) then \
            rcon.print('that part of the map is unexplored') return end \
        local tag = game.forces.player.add_chart_tag(s, {{position = {{{x}, {y}}}, text = \"[agent] {}\"}}) \
        rcon.print(tag and ('id ' .. tag.tag_number) or 'the game refused to place a tag there')",
        lua_escape(&text)
    );
    let result = match run_lua(&lua) {
        Ok(reply) if reply.starts_with("id ") => Ok(format!("tag placed, {reply}")),
        Ok(reply) => Err(reply),
        Err(e) => Err(e),
    };
    let input = serde_json::json!({ "planet": planet, "x": x, "y": y, "text": text });
    audit("mark", &input, None, "", &result);
    result.map_err(std::io::Error::other)
}

#[nanocode::tool(
    description = "Remove a map tag that `mark` placed, by its id. Refuses tags that don't start with `[agent]`: those belong to a human."
)]
async fn unmark(id: u32) -> std::io::Result<String> {
    // Look through every planet for the tag. string.sub(text, 1, 7) is its first 7 characters.
    let lua = format!(
        "for _, s in pairs(game.surfaces) do \
            for _, tag in pairs(game.forces.player.find_chart_tags(s)) do \
                if tag.tag_number == {id} then \
                    if string.sub(tag.text, 1, 7) ~= '[agent]' then rcon.print('refused: a human placed that tag') return end \
                    tag.destroy() rcon.print('ok') return \
                end \
            end \
        end \
        rcon.print('no tag with that id; someone may have removed it already')"
    );
    let result = match run_lua(&lua) {
        Ok(reply) if reply == "ok" => Ok(format!("tag {id} removed")),
        Ok(reply) => Err(reply),
        Err(e) => Err(e),
    };
    audit("unmark", &serde_json::json!({ "id": id }), None, "", &result);
    result.map_err(std::io::Error::other)
}

// ---------- Tools the agent writes: look up the API, propose, then run once a human approves ----------
//
// The agent proposes a Lua file, which waits in data/proposed/. When a human types `/approve <name>`
// the harness (not the agent) moves it to tools/ and commits it. Only files in tools/ can run.

/// The harness's data folder (gitignored).
fn data_dir() -> String {
    std::env::var("HARNESS_DATA").unwrap_or_else(|_| "data".to_string())
}

/// The repo's folder. `env!` is filled in when the program is compiled.
const REPO: &str = env!("CARGO_MANIFEST_DIR");

/// Tool names become file names, so only allow a-z, 0-9 and _. This also rules out "../".
fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(format!("not a valid tool name: {name:?} (use a-z, 0-9 and _)"));
    }
    Ok(())
}

/// Cut long text so one huge answer can't flood the model, and say that it was cut.
fn shorten(text: &str) -> String {
    const MAX: usize = 16_000;
    if text.chars().count() <= MAX {
        return text.to_string();
    }
    let start: String = text.chars().take(MAX).collect();
    format!("{start}\n[cut: only the first {MAX} characters are shown. Ask for less, or group and rank the output.]")
}

#[nanocode::tool(
    description = "Look up the official Factorio 2.1 runtime Lua API. Use it before writing any Lua; don't trust your memory. Query forms: a class (`LuaEntity`) lists its members; a member (`LuaEntity.status`) gives full details; `defines.entity_status` lists values; a type or event name (`MapPosition`) shows it; anything else is a keyword search (`production statistics`)."
)]
async fn api_docs(query: String) -> std::io::Result<String> {
    let path = format!("{}/docs/runtime-api.json", data_dir());
    let text = std::fs::read_to_string(&path).map_err(|_| {
        std::io::Error::other(format!(
            "API docs missing. A human should run: curl --create-dirs -o {path} https://lua-api.factorio.com/2.1.28/runtime-api.json"
        ))
    })?;
    let docs: serde_json::Value = serde_json::from_str(&text)?;
    Ok(shorten(&search_docs(&docs, query.trim())))
}

/// The list stored under `key`, or an empty one if there is none.
fn list<'a>(value: &'a serde_json::Value, key: &str) -> &'a [serde_json::Value] {
    value[key].as_array().map(|v| v.as_slice()).unwrap_or(&[])
}

/// The item called `name` in the list stored under `key`.
fn named<'a>(value: &'a serde_json::Value, key: &str, name: &str) -> Option<&'a serde_json::Value> {
    list(value, key).iter().find(|item| item["name"] == name)
}

fn search_docs(docs: &serde_json::Value, query: &str) -> String {
    let names = |value: &serde_json::Value, key: &str| -> String {
        list(value, key).iter().filter_map(|i| i["name"].as_str()).collect::<Vec<_>>().join(", ")
    };

    // defines.entity_status, or deeper: defines.control_behavior.inserter
    if let Some(rest) = query.strip_prefix("defines.") {
        let mut parts = rest.split('.');
        let mut found = named(docs, "defines", parts.next().unwrap_or(""));
        for part in parts {
            found = found.and_then(|d| named(d, "subkeys", part).or_else(|| named(d, "values", part)));
        }
        if let Some(d) = found {
            return format!("{query}: {}\nvalues: {}\nsubkeys: {}", d["description"], names(d, "values"), names(d, "subkeys"));
        }
    }

    // LuaEntity or LuaEntity.status. Members can be inherited, so walk up through the parents.
    let (class_name, member) = query.split_once(['.', ':']).unwrap_or((query, ""));
    let mut class = named(docs, "classes", class_name);
    if let (Some(c), "") = (class, member) {
        return format!(
            "{class_name}: {}\nparent (its members work here too): {}\nattributes: {}\nmethods: {}",
            c["description"], c["parent"], names(c, "attributes"), names(c, "methods")
        );
    }
    while let Some(c) = class {
        if let Some(m) = named(c, "attributes", member).or_else(|| named(c, "methods", member)) {
            return format!("{}.{member}:\n{m:#}", c["name"].as_str().unwrap_or(""));
        }
        class = c["parent"].as_str().and_then(|parent| named(docs, "classes", parent));
    }

    for key in ["concepts", "events", "global_objects", "global_functions"] {
        if let Some(item) = named(docs, key, query) {
            return format!("{key}: {item:#}");
        }
    }

    // Keyword search: every word must appear in the name or description. Name matches come first.
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    let mut hits: Vec<(usize, String)> = Vec::new();
    let mut consider = |name: String, item: &serde_json::Value| {
        let description = item["description"].as_str().unwrap_or("");
        let name_lower = name.to_lowercase();
        let all = format!("{name_lower} {}", description.to_lowercase());
        if words.iter().all(|w| all.contains(w.as_str())) {
            let missing_from_name = words.iter().filter(|w| !name_lower.contains(w.as_str())).count();
            hits.push((missing_from_name, format!("{name}: {}", description.lines().next().unwrap_or(""))));
        }
    };
    for class in list(docs, "classes") {
        let class_name = class["name"].as_str().unwrap_or("");
        consider(class_name.to_string(), class);
        for m in list(class, "attributes").iter().chain(list(class, "methods")) {
            consider(format!("{class_name}.{}", m["name"].as_str().unwrap_or("")), m);
        }
    }
    for (key, prefix) in [("defines", "defines."), ("concepts", ""), ("events", "")] {
        for item in list(docs, key) {
            consider(format!("{prefix}{}", item["name"].as_str().unwrap_or("")), item);
        }
    }
    if hits.is_empty() {
        return format!("nothing found for {query:?}; try fewer or different words");
    }
    hits.sort_by_key(|(missing, _)| *missing); // keeps the docs' order between equals
    let total = hits.len();
    let lines: Vec<String> = hits.into_iter().take(30).map(|(_, line)| line).collect();
    format!("{total} matches, best {}:\n{}", lines.len(), lines.join("\n"))
}

#[nanocode::tool(
    description = "List the approved Lua tools you can run with `run_tool`, with what each does. Check here before saying you can't answer something about the game."
)]
async fn list_tools() -> std::io::Result<String> {
    let mut lines = Vec::new();
    if let Ok(files) = std::fs::read_dir(format!("{REPO}/tools")) {
        for file in files {
            let path = file?.path();
            if path.extension().is_some_and(|e| e == "lua") {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let lua = std::fs::read_to_string(&path)?;
                // The first line of every tool file is its description, as a Lua comment.
                lines.push(format!("{name}: {}", lua.lines().next().unwrap_or("").trim_start_matches("-- ")));
            }
        }
    }
    if lines.is_empty() {
        return Ok("no approved tools yet; use propose_tool to write one".to_string());
    }
    lines.sort();
    Ok(lines.join("\n"))
}

#[nanocode::tool(
    description = "Propose a new Lua tool for the game, or a fix to an existing one (same name). It can't run until a human approves it, so after proposing, stop and tell them what it does. Look up every API you use with `api_docs` first. `name`: a-z, 0-9, _. `description`: one line saying what it answers, what `args` it takes, and whether it changes the game. `lua`: runs inside the game with a table `args` already defined; it must output its answer with `rcon.print(...)`, using `helpers.table_to_json(...)` for tables. Keep output short: group, rank and limit. Prefer read-only. For facts such as speeds, recipes and ratios, read `prototypes` and calculate; don't hardcode numbers from memory. +y is south."
)]
async fn propose_tool(name: String, description: String, lua: String) -> std::io::Result<String> {
    check_name(&name).map_err(std::io::Error::other)?;
    // Keep the description on one line, so none of it can end up outside the comment as code.
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    let file = format!("-- {description}\n{}\n", lua.trim());
    let dir = format!("{}/proposed", data_dir());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(format!("{dir}/{name}.lua"), &file)?;

    let replaces = std::path::Path::new(&format!("{REPO}/tools/{name}.lua")).exists();
    eprintln!("\x1b[35m━━ TOOL PROPOSED: {name}{} ━━\x1b[0m", if replaces { " (replaces the current one)" } else { "" });
    eprintln!("{file}");
    eprintln!("\x1b[35mto approve it, type: /approve {name}\x1b[0m\n");

    let result = Ok("proposed; waiting for a human to approve it".to_string());
    audit("propose_tool", &serde_json::json!({ "name": name, "file": file }), None, "", &result);
    result.map_err(std::io::Error::other)
}

#[nanocode::tool(
    description = "Run an approved Lua tool from `list_tools`. `args` is a JSON object as text, e.g. `{\"planet\": \"nauvis\"}`, or `{}` for none. If it fails, look up the API and propose a fix under the same name."
)]
async fn run_tool(name: String, args: String) -> std::io::Result<String> {
    let result = run_approved(&name, &args);
    audit("run_tool", &serde_json::json!({ "name": name, "args": args }), None, "", &result);
    result.map_err(std::io::Error::other)
}

fn run_approved(name: &str, args: &str) -> Result<String, String> {
    check_name(name)?;
    let lua = std::fs::read_to_string(format!("{REPO}/tools/{name}.lua"))
        .map_err(|_| format!("no approved tool called {name}"))?;
    let args: serde_json::Value = serde_json::from_str(args).map_err(|e| format!("args is not valid JSON: {e}"))?;
    if !args.is_object() {
        return Err("args must be a JSON object, e.g. {}".to_string());
    }
    // `args` goes on the same line as the description comment, so line numbers in Lua errors match the file.
    let reply = run_lua(&format!("local args = helpers.json_to_table(\"{}\") {lua}", lua_escape(&args.to_string())))?;
    if reply.is_empty() {
        return Err("the tool printed nothing; it must call rcon.print(...)".to_string());
    }
    Ok(shorten(&reply))
}

/// `/approve <name>`: only the chat loop calls this, when a human types it. It is not a tool, so
/// the model can't. Installs the proposed file and commits just that file.
fn approve(name: &str) -> Result<(), String> {
    check_name(name)?;
    let proposed = format!("{}/proposed/{name}.lua", data_dir());
    let file = std::fs::read_to_string(&proposed).map_err(|_| format!("nothing called {name} is waiting for approval"))?;
    let installed = format!("tools/{name}.lua");
    std::fs::create_dir_all(format!("{REPO}/tools"))
        .and_then(|_| std::fs::write(format!("{REPO}/{installed}"), &file))
        .and_then(|_| std::fs::remove_file(&proposed))
        .map_err(|e| e.to_string())?;
    audit("approve_tool", &serde_json::json!({ "name": name, "file": file }), Some(true), "/approve", &Ok("installed".to_string()));

    let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(REPO).args(args).status().is_ok_and(|s| s.success());
    let message = format!("tool: {name} (written by the agent, approved by a human)");
    if git(&["add", "--", &installed]) && git(&["commit", "--quiet", "-m", &message, "--", &installed]) {
        eprintln!("approved: {installed} is installed and committed\n");
    } else {
        eprintln!("\x1b[31mWARNING: {installed} is installed, but git could not commit it\x1b[0m\n");
    }
    Ok(())
}

/// Turn any text into the inside of a Lua "..." string. Letters, digits and spaces stay as they
/// are; every other byte becomes a decimal escape like \034 (a quote), so the text can't end the
/// string early and run its own Lua. Multi-byte characters (emoji, accents) survive byte by byte.
fn lua_escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b' ' {
            out.push(byte as char);
        } else {
            out.push_str(&format!("\\{byte:03}"));
        }
    }
    out
}

/// Append one line to data/actions.jsonl: what was proposed, what John decided, what happened.
/// `approved` is None (null in the file) for actions that don't ask.
/// The agent has no file tools, so only the harness writes here.
fn audit(tool: &str, input: &serde_json::Value, approved: Option<bool>, answer: &str, result: &Result<String, String>) {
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

// ---------- main: a chat loop ----------

fn main() -> common::Result<()> {
    // Model traces: nanocode logs every turn (prompt, what the model was sent, what it said,
    // tool arguments and results). Installing this collects those logs into one JSON line each,
    // appended to data/traces/ask.jsonl. Keep that file open in a VS Code tab to watch it grow.
    // `_trace_guard` must stay alive until main ends; dropping it flushes the last lines.
    let dir = data_dir();
    let _trace_guard = nanocode_observability::ObservabilityBuilder::new("factorio-harness", "0.1.0")
        .format(nanocode_observability::LogFormat::Json)
        .output(nanocode_observability::LogOutput::File(format!("{dir}/traces/ask.jsonl").into()))
        .install()?;

    common::exec(async {
        let tools = Tools::builder()
            .without_defaults() // no file/shell/web tools: only our tools below
            .tool(evolution)
            .tool(position)
            .tool(say)
            .tool(mark)
            .tool(unmark)
            .tool(api_docs)
            .tool(list_tools)
            .tool(propose_tool)
            .tool(run_tool)
            .build()?;
        let runtime = common::runtime(tools)?.build_async().await?;
        // One agent for the whole chat, so it remembers earlier turns.
        let (agent, mut events) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;
        eprintln!("session {}  (empty line or Ctrl-D quits)", agent.session_id());
        SESSION_ID.set(agent.session_id().to_string()).ok();

        // A question on the command line becomes the first message.
        let mut question = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
        loop {
            if question.is_empty() {
                eprint!("> ");
                // Read the keyboard on a background thread so this one stays free (see devlog).
                let line = nanocode::platform::spawn_blocking(|| {
                    let mut s = String::new();
                    std::io::stdin().read_line(&mut s).map(|_| s)
                })
                .await??;
                question = line.trim().to_string();
                if question.is_empty() {
                    break; // empty line, or Ctrl-D (which reads as nothing)
                }
            }

            // `/approve <name>` is handled here, by the harness. The model only hears about it after.
            if let Some(name) = question.strip_prefix("/approve") {
                let name = name.trim().to_string();
                if let Err(e) = approve(&name) {
                    eprintln!("not approved: {e}\n");
                    question.clear();
                    continue;
                }
                question = format!("[harness] A human approved the tool `{name}`. Run it now if it helps with what they asked.");
            }

            // Print tool calls and results while we wait for the model's answer.
            let mut result = std::pin::pin!(agent.prompt(question.as_str()).await?.result());
            let result = loop {
                nanocode_sync::select! {
                    Some(event) = events.recv() => show(&event.kind, event.payload.get()),
                    r = &mut result => break r?,
                }
            };
            println!("{}\n", result.final_message());
            question.clear(); // next time round, ask the keyboard
        }

        agent.flush().await?; // make sure the last turn is saved
        runtime.shutdown().await?;
        Ok(())
    })
}

/// Print each tool call and result in full (copied from examples/brain.rs).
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
