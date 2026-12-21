//! Rung 3: chat with the game in plain English, in a side terminal while you play.
//! The model gets one read-only tool, `evolution`, which reads the enemy evolution factor over RCON.
//! cargo run --example ask                              (then type; empty line or Ctrl-D quits)
//! cargo run --example ask -- "what's my evolution?"    (that question first, then keep chatting)
mod common;
use nanocode::agent::events::AgentEventKind;
use nanocode::{Codex, Model, Tools};
use std::io::{Read, Write};
use std::net::TcpStream;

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

// ---------- The tool ----------

#[nanocode::tool(
    description = "Read the enemy evolution factor (0 to 1) on a planet. Higher means stronger biters. Planet names are lowercase, e.g. nauvis."
)]
async fn evolution(planet: String) -> std::io::Result<f64> {
    // The planet name goes inside Lua, so only allow plain names. Without this check the model
    // could pass something like `nauvis') game.player.die() --` and run its own Lua.
    if planet.is_empty() || !planet.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(std::io::Error::other(format!("not a valid planet name: {planet:?}")));
    }
    let lua = format!("/sc rcon.print(game.forces.enemy.get_evolution_factor('{planet}'))");
    let reply = rcon(&lua).map_err(|e| std::io::Error::other(e.to_string()))?;
    // A Lua error comes back as ordinary text, so check for it before trusting the reply.
    if reply.contains("Cannot execute command") {
        return Err(std::io::Error::other(reply));
    }
    reply
        .trim()
        .parse::<f64>()
        .map_err(|_| std::io::Error::other(format!("expected a number, the game said: {reply}")))
}

// ---------- main: a chat loop ----------

fn main() -> common::Result<()> {
    common::exec(async {
        let tools = Tools::builder()
            .without_defaults() // no file/shell/web tools: the model can only call `evolution`
            .tool(evolution)
            .build()?;
        let runtime = common::runtime(tools)?.build_async().await?;
        // One agent for the whole chat, so it remembers earlier turns.
        let (agent, mut events) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;
        eprintln!("session {}  (empty line or Ctrl-D quits)", agent.session_id());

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
