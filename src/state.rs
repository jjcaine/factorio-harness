//! The game state sent to the model with every message, so it doesn't have to ask or guess.
//! What it contains is decided in state.lua.
use crate::rcon::run_lua;

/// `message` with the current game state in front of it. The web page splits the two apart again
/// (`toEntry` in page.html), so keep the tags the same in both places.
pub fn with_state(message: &str) -> String {
    // `include_str!` copies the file into the program when it is compiled.
    let state = match run_lua(include_str!("state.lua")) {
        Ok(state) => state,
        // Say that it's missing. Otherwise the model may trust an older one.
        Err(e) => format!("not available: {e}"),
    };
    eprintln!("\x1b[34m━━ GAME STATE SENT ━━\x1b[0m\n{state}\n");
    format!("<game_state>\nRead from the game by the harness just before this message was sent. Earlier ones are out of date. +y is south.\n{state}\n</game_state>\n\n{message}")
}
