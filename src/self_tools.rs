//! How the agent writes its own tools.
//!
//! The agent proposes a Lua file, which waits in data/proposed/. When a human types `/approve <name>`
//! the harness (not the agent) moves it to tools/ and commits it. Only files in tools/ can run.
use crate::audit::audit;
use crate::lua_tools::{LuaTool, REPO, load, parse};
use crate::setup::data_dir;

#[nanocode::tool(
    description = "Write a new game tool, or a new version of an existing one (same name). Writing the tools you're missing is your job: if no tool answers a question about the game, don't say you can't and don't ask for screenshots. Look up the API with `api_docs`, then propose a tool in the same turn. It can't run until a human approves it, so after proposing, stop and tell them what it does.\n\n`name`: a-z, 0-9, _, starting with a letter. `lua`: the whole file. It must start with these comment lines:\n-- description: Lists the recipes a player has unlocked. Use it to check what they can make now.\n-- input: player string optional - player name; required unless exactly one player is online\n-- input: limit integer optional - most recipes to return, 1 to 100 (default 50)\n-- returns: JSON {player, total, shown, recipes: [{name, ingredients: [{name, amount}]}]}, sorted by name.\n-- returns: If shown < total, the list was cut.\n-- access: read\n\nThese comments are all you will know about the tool when you use it later, in a chat where you can't see the code. `description`: what it answers, when to use it, and anything it leaves out. `input`: one line each (string, number, integer or boolean), or none; say what it means, its default and limits, and when an optional one is needed. `returns`: the exact shape and field names; units; what coordinates point at (a center? the closest tile?); how results are sorted and cut; what an empty result means. Be complete, not long. Each comment is one line, but `returns` can be repeated. `access` is `read` if it changes nothing, `act` if it changes the game in a way that can be undone, `ask` if a human should confirm every call. Prefer read.\n\nThe Lua runs inside the game. Inputs are in the table `args`. Answer with `rcon.print(...)`, using `helpers.table_to_json(...)` for tables. Fail with `error(\"why\", 0)`. Keep output short: group, rank and limit. For speeds, recipes and ratios, read `prototypes` and calculate; don't use numbers from memory. +y is south."
)]
pub async fn propose_tool(name: String, lua: String) -> std::io::Result<String> {
    let file = format!("{}\n", lua.trim());
    let tool = parse(&name, &file).map_err(std::io::Error::other)?; // tell the agent now if the file is malformed
    tool.check_explained().map_err(std::io::Error::other)?;
    let dir = format!("{}/proposed", data_dir());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(format!("{dir}/{name}.lua"), &file)?;

    let current = load(&name).ok(); // the version in tools/ now, if there is one
    eprintln!("\x1b[35m━━ TOOL PROPOSED: {name}{} ━━\x1b[0m", if current.is_some() { " (replaces the current one)" } else { "" });
    eprintln!("{file}");
    // Point out a change like ask -> act, which is easy to miss in the file.
    if let Some(current) = current.filter(|c| c.access != tool.access) {
        eprintln!("\x1b[31mACCESS CHANGES: {} -> {}\x1b[0m", current.access, tool.access);
    }
    eprintln!("\x1b[35mto approve it, type: /approve {name}\x1b[0m\n");

    let result = Ok("proposed; waiting for a human to approve it".to_string());
    audit("propose_tool", &serde_json::json!({ "name": name, "file": file }), None, "", &result);
    result.map_err(std::io::Error::other)
}

/// `/approve <name>`: only the chat loop calls this, when a human types it. It is not a tool, so
/// the model can't. Installs the proposed file, refreshes docs/tools.md and commits those two files.
pub fn approve(name: &str) -> Result<LuaTool, String> {
    let proposed = format!("{}/proposed/{name}.lua", data_dir());
    let file = std::fs::read_to_string(&proposed).map_err(|_| format!("nothing called {name:?} is waiting for approval"))?;
    let tool = parse(name, &file)?; // also checks the name, before it is used to write a file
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
    Ok(tool)
}
