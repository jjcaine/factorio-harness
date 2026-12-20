//! Remote hands, part 1: the BRAIN. Calls the model and keeps the session, but has no
//! file/shell tools of its own. Hands that dial in lend it theirs.
//!
//! terminal A: cargo run --example brain
//! terminal B: cargo run --example hand            (see examples/hand.rs)
//! then type prompts into terminal A, e.g. "list the hands, then show me the files on sandbox"
mod common;
use nanocode::agent::events::AgentEventKind;
use nanocode::{Codex, Model, RunnerServerConfig, Tools};

const LISTEN: &str = "127.0.0.1:9000";

fn main() -> common::Result<()> {
    common::exec(async {
        let token = std::env::var("NANOCODE_RUNNER_TOKEN")?;
        let runtime = common::runtime(Tools::builder().without_defaults().build()?)?
            .runner_management(true) // lets the model see and pick hands (the `hands` tool)
            .runner_server(RunnerServerConfig::listen(LISTEN).token(token))
            .build_async()
            .await?;
        let (agent, mut events) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;
        eprintln!("brain listening on ws://{LISTEN} - start a hand, then type a prompt (empty line quits)");

        loop {
            eprint!("> ");
            let line = nanocode::platform::spawn_blocking(|| {
                let mut s = String::new();
                std::io::stdin().read_line(&mut s).map(|_| s)
            })
            .await??;
            if line.trim().is_empty() {
                break;
            }
            let mut result = std::pin::pin!(agent.prompt(line.trim()).await?.result());
            let result = loop {
                nanocode_sync::select! {
                    Some(event) = events.recv() => show(&event.kind, event.payload.get()),
                    r = &mut result => break r?,
                }
            };
            println!("{}\n", result.final_message());
        }

        agent.flush().await?;
        runtime.shutdown().await?;
        Ok(())
    })
}

/// Print everything that goes to and comes back from tools (and therefore hands), in full.
/// The model reaches hands from Code Mode: its tool call carries the JavaScript it wrote,
/// and each `tools.x({..., hand: "sandbox"})` inside that script runs on the named hand.
fn show(kind: &AgentEventKind, raw: &str) {
    const MAX: usize = 4000; // keep huge outputs from flooding the terminal
    let label = match kind {
        AgentEventKind::ToolCall => "\x1b[36m━━ TOOL CALL ━━\x1b[0m",          // what was sent
        AgentEventKind::ToolResult => "\x1b[32m━━ TOOL RESULT ━━\x1b[0m",      // what came back
        AgentEventKind::ToolNotification => "\x1b[33m━━ TOOL PROGRESS ━━\x1b[0m", // output while it runs
        AgentEventKind::RunError => "\x1b[31m━━ ERROR ━━\x1b[0m",
        _ => return,
    };
    let pretty = serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| raw.to_owned())
        .replace("\\n", "\n"); // show code and command output as real lines
    let cut = pretty.char_indices().nth(MAX).map_or(pretty.len(), |(i, _)| i);
    eprintln!("{label}\n{}{}\n", &pretty[..cut], if cut < pretty.len() { "\n… (truncated)" } else { "" });
}
