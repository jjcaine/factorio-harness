//! 3. Multi-turn: one agent keeps its conversation across prompts. A tiny REPL.
//! cargo run --example chat     (empty line or Ctrl-D to quit)
mod common;
use nanocode::{Codex, Model, Tools};

fn main() -> common::Result<()> {
    common::exec(async {
        let runtime = common::runtime(Tools::builder().without_defaults().build()?)?.build_async().await?;
        let (agent, _events) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;
        eprintln!("session {}  (saved under ~/.nanocode)", agent.session_id());

        loop {
            eprint!("> ");
            // Read stdin on the blocking pool so the executor isn't stuck waiting on the keyboard.
            let line = nanocode::platform::spawn_blocking(|| {
                let mut s = String::new();
                std::io::stdin().read_line(&mut s).map(|_| s)
            })
            .await??;
            if line.trim().is_empty() {
                break;
            }
            let turn = agent.prompt(line.trim()).await?;
            println!("{}\n", turn.result().await?.final_message());
        }

        agent.flush().await?; // write the session to disk
        runtime.shutdown().await?;
        Ok(())
    })
}
