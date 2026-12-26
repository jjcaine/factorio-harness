//! Shared setup: the executor, .env.local, the Claude client, and two small helpers.

use nanocode::claude::{ClaudeEnvironment, subscription::ClaudeSubscription};
use nanocode::{ClaudeClient, ClaudeHarness, Nanocode, NanocodeBuilder, Tools};
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Run an async entry point on nanocode's own executor (not Tokio).
pub fn exec(run: impl Future<Output = Result<()>>) -> Result<()> {
    dotenvy::from_filename(".env.local").ok();
    nanocode_executor::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run)
}

/// A runtime builder whose Claude client uses the plan login saved by nanocode's `/login claude`.
pub fn runtime(tools: Tools) -> Result<NanocodeBuilder> {
    // Only that login. `ClaudeClient::default()` would fall back to whatever account Claude Code is
    // signed in to on this computer, which may not be the one meant for the harness.
    let login = ClaudeSubscription::home()?;
    let client = ClaudeClient::subscription(ClaudeClient::http_client(), Arc::new(login));
    // When we supply the environment, nanocode doesn't read CLAUDE.md / AGENTS.md from this folder,
    // so our dev notes stay out of the prompt.
    let claude = ClaudeHarness::new(client)
        .configure(|builder| Ok(builder.environment(ClaudeEnvironment::new())));
    Ok(Nanocode::builder()
        .claude(claude)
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
