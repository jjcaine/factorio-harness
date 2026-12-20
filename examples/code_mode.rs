//! 5. Code Mode: instead of one tool call per round trip, the model writes JavaScript
//! that calls your tools (await tools.x(...)) in one go. This runs cells directly,
//! with no model involved, so it's free to experiment with.
//! cargo run --example code_mode
//! cargo run --example code_mode -- "text(await tools.c_to_f({c: 37}))"
mod common;
use nanocode::Tools;
use nanocode::code_mode::runtime::ToolRuntime;
use nanocode::tool_contract::ToolContext;

#[nanocode::tool(description = "Convert Celsius to Fahrenheit")]
async fn c_to_f(c: f64) -> std::io::Result<f64> {
    Ok(c * 9.0 / 5.0 + 32.0)
}

fn main() -> common::Result<()> {
    common::exec(async {
        let tools = Tools::builder().without_defaults().tool(c_to_f).build()?;
        let runtime = ToolRuntime::new_with_tools(std::env::current_dir()?, Vec::new(), &tools);

        let mut cells: Vec<String> = std::env::args().skip(1).collect();
        if cells.is_empty() {
            cells = vec![
                // Cells share state: store() in one, load() in the next.
                "const temps = [0, 21.5, 100]; store('f', await Promise.all(temps.map(c => tools.c_to_f({c})))); text(load('f'));".into(),
                "text({ hottest: Math.max(...load('f')) });".into(),
            ];
        }
        for (i, src) in cells.iter().enumerate() {
            let call_id = i.to_string(); // ToolContext borrows this, so it needs a named binding
            let ctx = ToolContext::new("tour", "code-mode", &call_id, &[], usize::MAX);
            let r = runtime.execute_code(src, ctx).await?;
            println!("cell {i}: success={} tool_calls={} output={:?}", r.success, r.nested_calls.len(), r.output);
        }
        runtime.control().cancel().await;
        Ok(())
    })
}
