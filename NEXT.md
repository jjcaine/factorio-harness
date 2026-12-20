**Next: rung 1. Add the RCON details to `.env.local` (see `PRIVATE.md`), then build `examples/rcon.rs` and print the evolution factor.** John still has to choose how to build it: he types it while Claude explains, Claude writes it and they read it together, or a mix.

## Rung 1 reference: `examples/rcon.rs`
This was tested once in a scratch copy and printed `0.0643`. It's here so the session doesn't have to rediscover it, not to paste in unasked.

```rust
//! Talk to the Factorio server over RCON. No model, no nanocode: just proves the connection.
//! cargo run --example rcon
use std::io::{Read, Write};
use std::net::TcpStream;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn send(stream: &mut TcpStream, id: i32, kind: i32, body: &str) -> Result<()> {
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

fn receive(stream: &mut TcpStream) -> Result<(i32, String)> {
    let mut four = [0u8; 4];
    stream.read_exact(&mut four)?;
    let size = i32::from_le_bytes(four) as usize;
    let mut rest = vec![0u8; size];
    stream.read_exact(&mut rest)?;
    let id = i32::from_le_bytes(rest[0..4].try_into()?);
    let body = String::from_utf8_lossy(&rest[8..size - 2]).to_string();
    Ok((id, body))
}

fn rcon(command: &str) -> Result<String> {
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

fn main() -> Result<()> {
    dotenvy::from_filename(".env.local").ok();
    let answer = rcon("/sc rcon.print(game.forces.enemy.get_evolution_factor('nauvis'))")?;
    println!("evolution factor: {answer}");
    Ok(())
}
```

## Parked (not now)
- Move from the Mac to Arca (v0's "nothing runs on John's Mac" rule). John's call, later.
- Before any self-modifying loop: the agent's session logs must sit outside its write scope, and the harness must never control its own permissions, grader or audit logs (*Harnesses That Improve Themselves*, arXiv 2611.22299).
- Live-streaming the game plus the agent's view; other harnesses driving the game over MCP; `nanoevolve` tuning prompts; the agent as an in-game character.
