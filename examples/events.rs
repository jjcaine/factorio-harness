//! 2. Events: watch a turn happen live (text streaming in, tool calls, errors).
//! cargo run --example events
mod common;
use nanocode::agent::events::AgentEventKind;
use nanocode::{Codex, Model, Tools};

#[nanocode::tool(description = "Roll a die with the given number of sides")]
async fn roll(sides: u32) -> std::io::Result<u32> {
    Ok(1 + (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos() % sides.max(1)))
}

fn main() -> common::Result<()> {
    common::exec(async {
        let tools = Tools::builder().without_defaults().tool(roll).build()?;
        let runtime = common::runtime(tools)?.build_async().await?;
        let (agent, mut events) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;

        let mut result = std::pin::pin!(agent.prompt("Roll a d20 three times, then write a two-line poem about the results.").await?.result());
        // Race the event stream against the turn finishing.
        let result = loop {
            nanocode_sync::select! {
                Some(event) = events.recv() => {
                    let payload: serde_json::Value = serde_json::from_str(event.payload.get()).unwrap_or_default();
                    match event.kind {
                        AgentEventKind::AssistantDelta => print!("{}", payload["text"].as_str().unwrap_or_default()),
                        AgentEventKind::ToolCall => println!("\n[tool call] {}", payload["tool"]),
                        // Uncomment to see every event kind the runtime emits:
                        other => eprintln!("[{other:?}]"),
                        _ => {}
                    }
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                }
                r = &mut result => break r?,
            }
        };
        println!("\n\n--- final message ---\n{}", result.final_message());

        runtime.shutdown().await?;
        Ok(())
    })
}
