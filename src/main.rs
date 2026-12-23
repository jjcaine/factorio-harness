//! Chat with the game in plain English, in a side terminal while you play.
//! cargo run                              (then type; empty line or Ctrl-D quits)
//! cargo run -- "what's my evolution?"    (that question first, then keep chatting)
//!
//! cargo run -- --docs                    (rewrite docs/tools.md, the list of tools, and quit)
//! cargo doc --open --no-deps --document-private-items    (browse the code's own docs)
//!
//! # How it fits together
//!
//! 1. You type a question. The chat loop in this file sends it to the model through OpenRouter.
//! 2. The model calls tools. nanocode runs them, and `show` prints each call and result.
//! 3. Tools that touch the game send Lua through `rcon`, the only file that talks to Factorio.
//! 4. Actions, proposals and approvals are logged by `audit` to data/actions.jsonl.
//! 5. The model answers, and the loop waits for your next message.
//!
//! When no tool fits, the model can draft one in Lua. Drafts wait in data/proposed/. Your
//! `/approve <name>` is caught in this file, before the model sees it, and moves the draft to tools/.
//!
//! # The files
//!
//! - `main`: starts the agent, runs the chat loop, catches `/approve`. `build_tools` lists every tool.
//! - `game_tools`: the built-in game tools.
//! - `self_tools`: Lua tools the agent writes: propose, approve, list, run.
//! - `docs`: `api_docs`, the agent's search of the Factorio API.
//! - `tools_page`: writes docs/tools.md.
//! - `rcon`: talks to the game.
//! - `audit`: the action log.
//! - `setup`: the executor, `.env.local`, the OpenRouter client, small helpers.
mod audit;
mod docs;
mod game_tools;
mod rcon;
mod self_tools;
mod setup;
mod tools_page;

use audit::SESSION_ID;
use docs::api_docs;
use game_tools::{evolution, mark, position, say, unmark};
use nanocode::agent::events::AgentEventKind;
use nanocode::{Codex, Model, Tools};
use self_tools::{approve, list_tools, propose_tool, run_tool};
use setup::{Result, data_dir};

/// Every tool the agent has. A tool that isn't listed here doesn't exist for the model.
fn build_tools() -> Result<Tools> {
    Ok(Tools::builder()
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
        .build()?)
}

fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--docs") {
        tools_page::write()?;
        println!("wrote docs/tools.md");
        return Ok(());
    }

    // Model traces: nanocode logs every turn (prompt, what the model was sent, what it said,
    // tool arguments and results). Installing this collects those logs into one JSON line each,
    // appended to data/traces/ask.jsonl. Keep that file open in a VS Code tab to watch it grow.
    // `_trace_guard` must stay alive until main ends; dropping it flushes the last lines.
    let dir = data_dir();
    let _trace_guard = nanocode_observability::ObservabilityBuilder::new("factorio-harness", "0.1.0")
        .format(nanocode_observability::LogFormat::Json)
        .output(nanocode_observability::LogOutput::File(format!("{dir}/traces/ask.jsonl").into()))
        .install()?;

    setup::exec(async {
        let runtime = setup::runtime(build_tools()?)?.build_async().await?;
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
