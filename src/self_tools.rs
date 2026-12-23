//! Tools the agent writes for itself.
//!
//! The agent proposes a Lua file, which waits in data/proposed/. When a human types `/approve <name>`
//! the harness (not the agent) moves it to tools/ and commits it. Only files in tools/ can run.
use crate::audit::audit;
use crate::rcon::{lua_escape, run_lua};
use crate::setup::{data_dir, shorten};

/// The repo's folder. `env!` is filled in when the program is compiled.
pub const REPO: &str = env!("CARGO_MANIFEST_DIR");

/// Tool names become file names, so only allow a-z, 0-9 and _. This also rules out "../".
fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(format!("not a valid tool name: {name:?} (use a-z, 0-9 and _)"));
    }
    Ok(())
}

#[nanocode::tool(
    description = "List the approved Lua tools you can run with `run_tool`, with what each does. Check here before saying you can't answer something about the game."
)]
pub async fn list_tools() -> std::io::Result<String> {
    let lines: Vec<String> = lua_tools()?.into_iter().map(|(name, description)| format!("{name}: {description}")).collect();
    if lines.is_empty() {
        return Ok("no approved tools yet; use propose_tool to write one".to_string());
    }
    Ok(lines.join("\n"))
}

/// Every approved Lua tool as (name, description), sorted by name.
pub fn lua_tools() -> std::io::Result<Vec<(String, String)>> {
    let mut found = Vec::new();
    if let Ok(files) = std::fs::read_dir(format!("{REPO}/tools")) {
        for file in files {
            let path = file?.path();
            if path.extension().is_some_and(|e| e == "lua") {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let lua = std::fs::read_to_string(&path)?;
                // The first line of every tool file is its description, as a Lua comment.
                found.push((name, lua.lines().next().unwrap_or("").trim_start_matches("-- ").to_string()));
            }
        }
    }
    found.sort();
    Ok(found)
}

#[nanocode::tool(
    description = "Propose a new Lua tool for the game, or a fix to an existing one (same name). It can't run until a human approves it, so after proposing, stop and tell them what it does. Look up every API you use with `api_docs` first. `name`: a-z, 0-9, _. `description`: one line saying what it answers, what `args` it takes, and whether it changes the game. `lua`: runs inside the game with a table `args` already defined; it must output its answer with `rcon.print(...)`, using `helpers.table_to_json(...)` for tables. Keep output short: group, rank and limit. Prefer read-only. For facts such as speeds, recipes and ratios, read `prototypes` and calculate; don't hardcode numbers from memory. +y is south."
)]
pub async fn propose_tool(name: String, description: String, lua: String) -> std::io::Result<String> {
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
pub async fn run_tool(name: String, args: String) -> std::io::Result<String> {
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
/// the model can't. Installs the proposed file, refreshes docs/tools.md and commits those two files.
pub fn approve(name: &str) -> Result<(), String> {
    check_name(name)?;
    let proposed = format!("{}/proposed/{name}.lua", data_dir());
    let file = std::fs::read_to_string(&proposed).map_err(|_| format!("nothing called {name} is waiting for approval"))?;
    let installed = format!("tools/{name}.lua");
    std::fs::create_dir_all(format!("{REPO}/tools"))
        .and_then(|_| std::fs::write(format!("{REPO}/{installed}"), &file))
        .and_then(|_| std::fs::remove_file(&proposed))
        .map_err(|e| e.to_string())?;
    audit("approve_tool", &serde_json::json!({ "name": name, "file": file }), Some(true), "/approve", &Ok("installed".to_string()));

    if let Err(e) = crate::tools_page::write() {
        eprintln!("\x1b[31mWARNING: could not refresh docs/tools.md: {e}\x1b[0m");
    }
    let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(REPO).args(args).status().is_ok_and(|s| s.success());
    let message = format!("tool: {name} (written by the agent, approved by a human)");
    if git(&["add", "--", &installed, "docs/tools.md"]) && git(&["commit", "--quiet", "-m", &message, "--", &installed, "docs/tools.md"]) {
        eprintln!("approved: {installed} is installed and committed\n");
    } else {
        eprintln!("\x1b[31mWARNING: {installed} is installed, but git could not commit it\x1b[0m\n");
    }
    Ok(())
}
