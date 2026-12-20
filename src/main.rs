use nanocode::codex::{auth::OpenAiAuth, transport::ResponsesGateway};
use nanocode::{Codex, Model, Nanocode, OpenAi, Tools};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn main() -> Result<()> {
    // nanocode runs on its own executor, not Tokio
    let executor = nanocode_executor::Builder::new_current_thread()
        .enable_all()
        .build()?;
    executor.block_on(run())
}

async fn run() -> Result<()> {
    dotenvy::from_filename(".env.local").ok();

    // Gateway-specific part: route Codex through OpenRouter
    let openai = OpenAi::builder(OpenAiAuth::api_key(std::env::var("OPENROUTER_API_KEY")?))
        .responses_gateway(ResponsesGateway::openrouter().app_title("factorio-harness"))
        .model(Model::Luna)
        .build()?;

    // Everything below works the same for any gateway
    let runtime = Nanocode::builder()
        .openai(openai)
        .tools(Tools::builder().without_defaults().build()?)
        .without_cua()
        .runner_management(false)
        .build_async()
        .await?;

    let (agent, _events) = runtime.spawn().backend::<Codex>().model(Model::Luna).build().await?;
    let turn = agent.prompt("Reply with one sentence about gateways.").await?;
    println!("{}", turn.result().await?.final_message());

    runtime.shutdown().await?;
    Ok(())
}
