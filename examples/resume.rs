//! 4. Durability: sessions are stored on disk and can be reopened by ID in a later process.
//! cargo run --example resume                 -> starts a session, prints its ID
//! cargo run --example resume -- <SESSION_ID> -> reopens it and asks what it remembers
mod common;
use nanocode::{Codex, Model, Tools};

fn main() -> common::Result<()> {
    common::exec(async {
        let runtime = common::runtime(Tools::builder().without_defaults().build()?)?.build_async().await?;

        let (agent, _events, prompt) = match std::env::args().nth(1) {
            None => {
                let (a, e) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;
                (a, e, "My favourite colour is teal and my cat is called Biscuit. Just acknowledge.")
            }
            Some(id) => {
                let (a, e) = runtime.open_session(&id).await?; // history comes back from disk
                (a, e, "What's my cat called, and what's my favourite colour?")
            }
        };

        let turn = agent.prompt(prompt).await?;
        println!("{}", turn.result().await?.final_message());
        agent.flush().await?;
        eprintln!("\nsession id: {}\nrerun with: cargo run --example resume -- {}", agent.session_id(), agent.session_id());

        runtime.shutdown().await?;
        Ok(())
    })
}
