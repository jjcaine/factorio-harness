//! Chat with the game in plain English while you play, in the terminal or at http://127.0.0.1:4747.
//! cargo run                              (then type; empty line or Ctrl-D quits)
//! cargo run -- "what's my evolution?"    (that question first, then keep chatting)
//!
//! cargo run -- --docs                    (rewrite docs/tools.md, the list of tools, and quit)
//! cargo doc --open --no-deps --document-private-items    (browse the code's own docs)
//!
//! # How it fits together
//!
//! 1. You type a question, in the terminal or on the web page. `input` queues it. The
//!    chat loop in this file adds the current game state (`state`) and sends both to the model
//!    through a Claude plan login.
//! 2. The model calls tools. nanocode runs them, and `show` prints each call and result.
//! 3. Tools that touch the game send Lua through `rcon`, the only file that talks to Factorio.
//! 4. Game tool calls, proposals and approvals are logged by `audit` to data/actions.jsonl.
//! 5. The model answers, and the loop waits for your next message.
//!
//! Every game tool is a Lua file in tools/. When none fits, the model drafts a new one, which waits in
//! data/proposed/. Your `/approve <name>` is caught in this file, before the model sees it. It moves
//! the draft to tools/, and the model can use it from its next turn. `/discard <name>` deletes a draft and
//! `/remove <name>` deletes a tool.
//!
//! # The files
//!
//! - `main`: starts the agent, runs the chat loop, catches your commands. `build_tools` lists every tool.
//! - `lua_tools`: reads the Lua files in tools/, shows them to the model, checks inputs and runs them.
//! - `self_tools`: how the agent proposes a tool, and a human approves, discards or removes it.
//! - `docs`: `api_docs`, the agent's search of the Factorio API.
//! - `tools_page`: writes docs/tools.md.
//! - `rcon`: talks to the game.
//! - `state`: the game state sent with every message (state.lua says what's in it).
//! - `notes`: what the agent remembers from one chat to the next, sent with the first message.
//! - `audit`: the action log.
//! - `input`: one queue for everything a human types, wherever they type it.
//! - `web`: the web page (page.html): chat, and what the model is sent, says and calls.
//! - `setup`: the executor, `.env.local`, the Claude client, small helpers.
mod audit;
mod docs;
mod input;
mod lua_tools;
mod notes;
mod rcon;
mod self_tools;
mod setup;
mod state;
mod tools_page;
mod web;

use audit::SESSION_ID;
use docs::api_docs;
use lua_tools::AddedLater;
use nanocode::agent::events::AgentEventKind;
use nanocode::{Claude, ClaudeModel, Tools};
use notes::{delete_note, save_note};
use self_tools::{human_command, propose_tool};
use setup::{Result, data_dir};
use std::sync::atomic::Ordering;

/// Every tool the agent has: four that belong to the harness, plus one for each file in tools/.
fn build_tools() -> Result<Tools> {
    let mut builder = Tools::builder()
        .without_defaults() // no file/shell/web tools: only our tools below
        .tool(api_docs)
        .tool(propose_tool)
        .tool(save_note)
        .tool(delete_note);
    let mut at_startup = Vec::new();
    for tool in lua_tools::load_all() {
        at_startup.push(tool.name.clone());
        builder = builder.tool(lua_tools::for_nanocode(&tool));
    }
    Ok(builder.provider(AddedLater { at_startup }).build()?)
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
        let (agent, mut events) = runtime.spawn().backend::<Claude>().model(ClaudeModel::Opus55).build().await?;
        eprintln!("session {}  (empty line or Ctrl-D quits)", agent.session_id());
        SESSION_ID.set(agent.session_id().to_string()).ok();

        input::start_keyboard();
        web::start();

        // A question on the command line becomes the first message.
        let mut question = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
        let mut first_message = true;
        loop {
            if question.is_empty() {
                eprint!("> ");
                question = input::next().await?;
                if question.is_empty() {
                    break; // empty line, or Ctrl-D (which reads as nothing)
                }
            }

            web::NOTE.lock().unwrap().clear();

            // `/approve`, `/discard` and `/remove` are handled here, by the harness. The model only
            // hears about it after.
            match human_command(&question) {
                None => {} // an ordinary message
                Some(Ok(news)) => question = news,
                Some(Err(e)) => {
                    eprintln!("not done: {e}\n");
                    *web::NOTE.lock().unwrap() = format!("not done: {e}");
                    question.clear();
                    continue;
                }
            }

            web::BUSY.store(true, Ordering::SeqCst);
            let mut message = state::with_state(&question);
            if first_message {
                message = notes::with_notes(&message); // the model remembers them for the rest of the chat
                first_message = false;
            }
            // Print tool calls and results while we wait for the model's answer.
            let mut result = std::pin::pin!(agent.prompt(message.as_str()).await?.result());
            let result = loop {
                nanocode_sync::select! {
                    Some(event) = events.recv() => show(&event.kind, event.payload.get()),
                    r = &mut result => break r?,
                }
            };
            web::BUSY.store(false, Ordering::SeqCst);
            println!("{}\n", result.final_message());
            question.clear(); // next time round, wait for the next message
        }

        agent.flush().await?; // make sure the last turn is saved
        runtime.shutdown().await?;
        Ok(())
    })
}

/// Print each tool call and result in full.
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
