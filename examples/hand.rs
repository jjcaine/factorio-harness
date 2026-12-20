//! Remote hands, part 2: a HAND. No model, no session - it just runs the brain's tool calls
//! (Claude's file tools, shell, workspace tools) inside one directory on this machine.
//!
//! cargo run --example hand                         -> name "sandbox", runs in ./hand-sandbox
//! cargo run --example hand -- build-box ~/some/dir -> custom name and directory
mod common;

fn main() -> common::Result<()> {
    common::exec(async {
        let mut args = std::env::args().skip(1);
        let name = args.next().unwrap_or_else(|| "sandbox".into());
        let dir = std::path::PathBuf::from(args.next().unwrap_or_else(|| "hand-sandbox".into()));
        std::fs::create_dir_all(&dir)?;
        let dir = dir.canonicalize()?;

        let token = std::env::var("NANOCODE_RUNNER_TOKEN")?;
        eprintln!("hand '{name}' dialing ws://127.0.0.1:9000, working in {}", dir.display());
        nanocode::hand::connect("ws://127.0.0.1:9000", token, dir)?
            .name(name)
            .run(|event| eprintln!("[hand] {event:?}")) // redials automatically if the brain restarts
            .await?;
        Ok(())
    })
}
