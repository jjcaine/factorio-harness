//! Talking to the game over RCON: send a command, get text back. No model in here.
use crate::setup::Result;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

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
    // Every chat message waits for this, so give up after 5 seconds if the server is unreachable.
    let address = address.to_socket_addrs()?.next().ok_or("FACTORIO_RCON_ADDR has no address")?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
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
pub fn run_lua(lua: &str) -> std::result::Result<String, String> {
    let reply = rcon(&format!("/sc {lua}")).map_err(|e| e.to_string())?;
    if let Some((_, why)) = reply.split_once("Cannot execute command. Error: ") {
        return Err(why.trim().to_string());
    }
    if reply.contains("Cannot execute command") {
        return Err(reply);
    }
    Ok(reply.trim().to_string())
}

/// Turn any text into the inside of a Lua "..." string. Letters, digits and spaces stay as they
/// are; every other byte becomes a decimal escape like \034 (a quote), so the text can't end the
/// string early and run its own Lua. Multi-byte characters (emoji, accents) survive byte by byte.
pub fn lua_escape(text: &str) -> String {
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
