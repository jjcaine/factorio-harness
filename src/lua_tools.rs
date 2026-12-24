//! The game tools. Each one is a Lua file in tools/, and the model sees it as a normal tool.
//!
//! A file starts with comment lines that describe it:
//!
//! ```lua
//! -- description: what the model reads
//! -- input: planet string - lowercase planet name       (string, number, integer or boolean)
//! -- input: limit integer optional - most rows to return
//! -- returns: what comes back: its fields, units, order. Several lines are joined into one.
//! -- access: read                    (read: changes nothing. act: changes the game. ask: a human says y every time)
//! ```
//!
//! The Lua below that runs inside the game. It gets its inputs in a table called `args`, answers with
//! `rcon.print(...)`, and fails with `error("why", 0)`.
//!
//! One run is a single instant in the game. A tool that needs time to pass, like walking, prints
//! `NOT DONE`, and the harness runs it again shortly after, until it prints something else. `attempt`
//! is 1 on the first run, then 2, 3 and so on. The model sees one call and one result.
use crate::audit::audit;
use crate::rcon::{lua_escape, run_lua};
use crate::setup::{data_dir, shorten};
use nanocode::{FunctionHandler, FunctionTool, HostFuture};
use nanocode_tool_contracts::{ToolContext, ToolDefinition, ToolOutput};
use nanocode_tool_provider::DynamicToolProvider;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The repo's folder. `env!` is filled in when the program is compiled.
pub const REPO: &str = env!("CARGO_MANIFEST_DIR");

/// Names used by our Rust tools and by the tools nanocode adds itself.
const TAKEN_NAMES: [&str; 16] = [
    "api_docs", "propose_tool", "save_note", "delete_note", "exec", "wait", "tool_search", "hands", "spawn_agent", "list_agents", "wait_agent",
    "send_agent_message", "interrupt_agent", "close_agent", "list_agent_models", "submit_result",
];

pub struct LuaTool {
    pub name: String,
    pub description: String,
    pub inputs: Vec<Input>,
    pub returns: String, // empty in files written before this line existed
    pub access: String,
    pub file: String, // the whole file, comments included
}

pub struct Input {
    pub name: String,
    pub kind: String,
    pub optional: bool,
    pub about: String, // what it means; also empty in older files
}

/// Refuse names that can't be a tool.
pub fn check_name(name: &str) -> std::result::Result<(), String> {
    // Names become file names, so only allow a-z, 0-9 and _. This also rules out "../".
    // nanocode won't start with a name that begins with _ or is very long, so refuse those here.
    let letters_ok = name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !letters_ok || !name.starts_with(|c: char| c.is_ascii_lowercase()) || name.len() > 64 {
        return Err(format!("not a valid tool name: {name:?} (use a-z, 0-9 and _, start with a letter, 64 at most)"));
    }
    if TAKEN_NAMES.contains(&name) {
        return Err(format!("the name {name} is already taken by the harness or nanocode"));
    }
    Ok(())
}

/// Read a tool file. Anything wrong with it is an error that says what to fix.
pub fn parse(name: &str, file: &str) -> std::result::Result<LuaTool, String> {
    check_name(name)?;
    // A stray control character can hide code from a human: a carriage return, for example, ends a
    // Lua comment but makes the terminal overwrite the line. So allow only newlines and tabs.
    if file.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err("the file contains hidden control characters; use only plain text, newlines and tabs".to_string());
    }
    let mut tool = LuaTool {
        name: name.to_string(),
        description: String::new(),
        inputs: Vec::new(),
        returns: String::new(),
        access: String::new(),
        file: file.to_string(),
    };
    // The description lines are the comments at the top; stop at the first line that isn't one.
    for line in file.lines().map_while(|line| line.strip_prefix("--")) {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim() {
            "description" => tool.description = value.to_string(),
            "access" => tool.access = value.to_string(),
            "returns" => tool.returns = format!("{} {value}", tool.returns).trim().to_string(),
            "input" => {
                // Everything after the first " - " explains the input.
                let (spec, about) = value.split_once(" - ").unwrap_or((value, ""));
                let words: Vec<&str> = spec.split_whitespace().collect();
                let (input, kind, optional) = match words[..] {
                    [input, kind] => (input, kind, false),
                    [input, kind, "optional"] => (input, kind, true),
                    _ => return Err(format!("can't read `input: {value}`; write `input: name type - what it means` or `input: name type optional - what it means`")),
                };
                if !["string", "number", "integer", "boolean"].contains(&kind) {
                    return Err(format!("input {input} has type {kind}; use string, number, integer or boolean"));
                }
                tool.inputs.push(Input { name: input.to_string(), kind: kind.to_string(), optional, about: about.trim().to_string() });
            }
            _ => {} // an ordinary comment
        }
    }
    if tool.description.is_empty() {
        return Err("the file must start with a `-- description: ...` line".to_string());
    }
    if !["read", "act", "ask"].contains(&tool.access.as_str()) {
        return Err("the comments at the top need an `-- access:` line: read, act or ask".to_string());
    }
    Ok(tool)
}

/// The tool in tools/<name>.lua.
pub fn load(name: &str) -> std::result::Result<LuaTool, String> {
    let file = std::fs::read_to_string(format!("{REPO}/tools/{name}.lua")).map_err(|_| format!("no tool called {name}"))?;
    parse(name, &file)
}

/// Every tool in tools/, sorted by name. A broken file is skipped with a warning.
pub fn load_all() -> Vec<LuaTool> {
    let mut tools = Vec::new();
    for path in std::fs::read_dir(format!("{REPO}/tools")).into_iter().flatten().flatten().map(|f| f.path()) {
        if path.extension().is_some_and(|e| e == "lua") {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            match load(&name) {
                Ok(tool) => tools.push(tool),
                Err(e) => eprintln!("\x1b[31mWARNING: skipped tools/{name}.lua: {e}\x1b[0m"),
            }
        }
    }
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    tools
}

impl LuaTool {
    /// How a human or the model would call it: `mark(planet: string, x: number)`. `?` means optional.
    pub fn signature(&self) -> String {
        let inputs: Vec<String> =
            self.inputs.iter().map(|i| format!("{}{}: {}", i.name, if i.optional { "?" } else { "" }, i.kind)).collect();
        format!("{}({})", self.name, inputs.join(", "))
    }

    /// What the model reads about this tool: the description, then what it returns.
    pub fn model_description(&self) -> String {
        if self.returns.is_empty() { self.description.clone() } else { format!("{}\nReturns: {}", self.description, self.returns) }
    }

    /// One line per input: `- limit (integer, optional): most rows to return`.
    pub fn input_lines(&self) -> String {
        let line = |i: &Input| {
            let optional = if i.optional { ", optional" } else { "" };
            let about = if i.about.is_empty() { "no explanation" } else { &i.about };
            format!("- {} ({}{optional}): {about}", i.name, i.kind)
        };
        self.inputs.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// New proposals must explain every input and what comes back. Older files may not, and still work.
    pub fn check_explained(&self) -> std::result::Result<(), String> {
        for input in &self.inputs {
            if input.about.is_empty() {
                return Err(format!("input {} has no explanation; write `-- input: {} {}{} - what it means`", input.name, input.name, input.kind, if input.optional { " optional" } else { "" }));
            }
        }
        if self.returns.is_empty() {
            return Err("the comments at the top need a `-- returns:` line saying what comes back".to_string());
        }
        Ok(())
    }

    /// The inputs as JSON Schema, the format models expect.
    fn schema(&self) -> Value {
        let properties: serde_json::Map<String, Value> =
            self.inputs.iter().map(|i| (i.name.clone(), json!({ "type": i.kind, "description": i.about }))).collect();
        let required: Vec<&String> = self.inputs.iter().filter(|i| !i.optional).map(|i| &i.name).collect();
        json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
    }

    /// Check what the model sent against the `input` lines, before anything reaches the game.
    fn check(&self, args: &Value) -> std::result::Result<(), String> {
        let args = args.as_object().ok_or("inputs must be a JSON object")?;
        for name in args.keys() {
            if !self.inputs.iter().any(|i| &i.name == name) {
                return Err(format!("unknown input {name}; call it as {}", self.signature()));
            }
        }
        for input in &self.inputs {
            let ok = match args.get(&input.name) {
                None | Some(Value::Null) => input.optional,
                Some(value) => match input.kind.as_str() {
                    "string" => value.is_string(),
                    "number" => value.is_number(),
                    "integer" => value.is_i64() || value.is_u64(),
                    _ => value.is_boolean(),
                },
            };
            if !ok {
                return Err(format!("input {} is missing or not a {}; call it as {}", input.name, input.kind, self.signature()));
            }
        }
        Ok(())
    }
}

/// Run a tool. The file is read fresh each time, so a newly approved version is used straight away.
async fn run(name: &str, args: Value) -> std::result::Result<String, String> {
    let tool = load(name)?;
    tool.check(&args)?;

    let (mut approved, mut answer) = (None, String::new());
    if tool.access == "ask" {
        answer = crate::input::ask(format!("{}: {args}", tool.name)).await.map_err(|e| e.to_string())?;
        approved = Some(answer == "y" || answer == "yes");
    }
    let result = if approved == Some(false) {
        // Everything after the first word is the reason ("n too chatty" -> "too chatty").
        let reason = answer.split_once(' ').map(|(_, r)| r.trim()).unwrap_or("no reason given");
        Err(format!("declined by a human: {reason}"))
    } else {
        // This may wait for the game, so do it on another thread and keep the chat running.
        // `move` hands the closure its own copies, because it may outlive this function.
        let args = args.clone();
        nanocode::platform::spawn_blocking(move || send_to_game(&tool, &args)).await.map_err(|e| e.to_string())?
    };
    // Log `read` tools too: `read` is only what the file says about itself.
    audit(name, &args, approved, &answer, &result);
    result
}

/// Run a tool's Lua in the game with these inputs, again and again while it says it's not done.
fn send_to_game(tool: &LuaTool, args: &Value) -> std::result::Result<String, String> {
    const LONGEST: Duration = Duration::from_secs(30); // tools should give up sooner, and clean up
    let args = lua_escape(&args.to_string());
    let started = Instant::now();
    for attempt in 1.. {
        // The inputs go on the same line as the first comment, so line numbers in Lua errors match the file.
        let reply = run_lua(&format!("local attempt, args = {attempt}, helpers.json_to_table(\"{args}\") {}", tool.file))?;
        match reply.as_str() {
            "" => return Err("the tool printed nothing; it must call rcon.print(...)".to_string()),
            "NOT DONE" if started.elapsed() > LONGEST => {
                return Err(format!("still not done after {} seconds, so the harness stopped waiting", LONGEST.as_secs()));
            }
            "NOT DONE" => std::thread::sleep(Duration::from_millis(50)),
            _ => return Ok(shorten(&reply)),
        }
    }
    unreachable!("`1..` never ends")
}

/// Why a human's run gave no result.
pub enum RunError {
    /// The file is no longer the one they were looking at, so nothing ran.
    Changed,
    Failed(String),
}

/// A human runs a tool, or a draft that isn't approved yet, from the web page. Clicking Run is their
/// yes, so this doesn't ask again. `shown` is the code on their screen: only that exact code may run.
/// The model has no way to call this.
pub fn run_by_human(name: &str, draft: bool, shown: &str, args: &Value) -> std::result::Result<String, RunError> {
    let tool = parse(name, shown).map_err(RunError::Failed)?; // also checks the name, before it is used in a path
    let folder = if draft { format!("{}/proposed", data_dir()) } else { format!("{REPO}/tools") };
    if std::fs::read_to_string(format!("{folder}/{name}.lua")).ok().as_deref() != Some(shown) {
        return Err(RunError::Changed);
    }
    tool.check(args).map_err(RunError::Failed)?;
    let result = send_to_game(&tool, args);
    // A draft can be replaced later, so log the code that ran.
    let input = if draft { json!({ "args": args, "file": shown }) } else { args.clone() };
    let how = if draft { "a human ran this draft on the web page" } else { "a human ran this on the web page" };
    audit(name, &input, Some(true), how, &result);
    result.map_err(RunError::Failed)
}

/// A tool as nanocode wants it. Used at startup, so the model gets its full description and inputs.
pub fn for_nanocode(tool: &LuaTool) -> FunctionTool {
    FunctionTool::new(&tool.name, tool.model_description(), tool.schema(), Arc::new(RunLua))
}

/// What nanocode calls when the model uses a tool loaded at startup.
struct RunLua;

impl FunctionHandler for RunLua {
    // `Box::pin(async move { ... })` packs up work to finish later. 'a is a lifetime: it promises
    // that the borrowed name lives until then.
    fn call<'a>(&'a self, name: &'a str, args: Value, _context: ToolContext<'a>) -> HostFuture<'a, std::result::Result<Value, String>> {
        Box::pin(async move { run(name, args).await.map(Value::String) })
    }
}

/// Tools approved while the chat is running. nanocode asks this for its current list, so a new file in
/// tools/ can be used without a restart. `at_startup` holds the names nanocode already has.
pub struct AddedLater {
    pub at_startup: Vec<String>,
}

impl AddedLater {
    fn tools(&self) -> Vec<LuaTool> {
        load_all().into_iter().filter(|t| !self.at_startup.contains(&t.name)).collect()
    }
}

impl DynamicToolProvider for AddedLater {
    fn available_definitions(&self) -> Vec<ToolDefinition> {
        self.tools().into_iter().map(|t| ToolDefinition::function(t.name.clone(), t.model_description(), t.schema())).collect()
    }

    /// A number that changes whenever the list does. nanocode compares it to spot new tools.
    fn catalog_revision(&self) -> Option<u64> {
        let mut hasher = DefaultHasher::new();
        for tool in self.tools() {
            (tool.name, tool.file).hash(&mut hasher);
        }
        Some(hasher.finish())
    }

    // Does the same job as `RunLua::call`. The long signature is the one nanocode requires.
    fn execute<'a, 'b, 'c, 't>(
        &'a self,
        name: &'b str,
        args: Value,
        _context: ToolContext<'c>,
    ) -> Pin<Box<dyn Future<Output = Option<ToolOutput>> + Send + 't>>
    where
        'a: 't,
        'b: 't,
        'c: 't,
        Self: 't,
    {
        Box::pin(async move {
            Some(match run(name, args).await {
                Ok(text) => ToolOutput::text(text),
                Err(e) => ToolOutput::error(e),
            })
        })
    }
}
