//! Shared setup for the tour examples: the executor, .env.local, and the OpenRouter client.
#![allow(dead_code)]

use nanocode::codex::{auth::OpenAiAuth, transport::ResponsesGateway};
use nanocode::{Model, Nanocode, NanocodeBuilder, OpenAi, Tools};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Run an async entry point on nanocode's own executor (not Tokio).
pub fn exec(run: impl Future<Output = Result<()>>) -> Result<()> {
    dotenvy::from_filename(".env.local").ok();
    nanocode_executor::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run)
}

/// A runtime builder whose Codex client goes through OpenRouter.
pub fn runtime(tools: Tools) -> Result<NanocodeBuilder> {
    let openai = OpenAi::builder(OpenAiAuth::api_key(std::env::var("OPENROUTER_API_KEY")?))
        .responses_gateway(ResponsesGateway::openrouter().app_title("factorio-harness"))
        .model(Model::Luna)
        .build()?;
    Ok(Nanocode::builder()
        .openai(openai)
        .tools(tools)
        .without_cua()
        .runner_management(false))
}
