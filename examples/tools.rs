//! 1. Tools: give the model your own Rust functions.
//! cargo run --example tools
mod common;
use nanocode::{Codex, Model, Tools};

// The macro turns this into a tool: name, JSON schema from the arguments, and the description.
#[nanocode::tool(description = "Count the words in a piece of text")]
async fn word_count(text: String) -> std::io::Result<usize> {
    Ok(text.split_whitespace().count())
}

#[nanocode::tool(description = "Look up the stock level for a product SKU")]
async fn stock_level(sku: String) -> std::io::Result<u32> {
    match sku.as_str() {
        "A-100" => Ok(12),
        "B-200" => Ok(0),
        _ => Err(std::io::Error::other(format!("unknown SKU {sku}"))),
    }
}

fn main() -> common::Result<()> {
    common::exec(async {
        let tools = Tools::builder()
            .without_defaults() // no file/shell/web tools, just ours
            .tool(word_count)
            .tool(stock_level)
            .build()?;
        let runtime = common::runtime(tools)?.build_async().await?;
        let (agent, _events) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;

        let turn = agent
            .prompt("How many words are in 'the quick brown fox jumps'? Also, what's in stock for A-100, B-200 and Z-999?")
            .await?;
        println!("{}", turn.result().await?.final_message());

        runtime.shutdown().await?;
        Ok(())
    })
}
