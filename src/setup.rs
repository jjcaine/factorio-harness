//! Shared setup: the executor, .env.local, the OpenRouter client, and two small helpers.

use nanocode::codex::{auth::OpenAiAuth, transport::ResponsesGateway};
use nanocode::agent::ExecutionEnvironment;
use nanocode::{CodexHarness, Model, Nanocode, NanocodeBuilder, OpenAi, Tools};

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
    // Give each agent its own environment (date, time zone). When we supply one, nanocode
    // doesn't read CLAUDE.md / AGENTS.md from this folder, so our dev notes stay out of the prompt.
    let codex = CodexHarness::from(openai)
        .configure(|builder| Ok(builder.execution_environment(ExecutionEnvironment::local())));
    Ok(Nanocode::builder()
        .openai(codex)
        .tools(tools)
        .without_cua()
        .runner_management(false))
}

/// The harness's data folder (gitignored).
pub fn data_dir() -> String {
    std::env::var("HARNESS_DATA").unwrap_or_else(|_| "data".to_string())
}

/// Cut long text so one huge answer can't flood the model, and say that it was cut.
pub fn shorten(text: &str) -> String {
    const MAX: usize = 16_000;
    if text.chars().count() <= MAX {
        return text.to_string();
    }
    let start: String = text.chars().take(MAX).collect();
    format!("{start}\n[cut: only the first {MAX} characters are shown. Ask for less, or group and rank the output.]")
}
