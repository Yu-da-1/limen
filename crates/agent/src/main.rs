mod banner;
mod inference;
mod llm;
mod runtime;
mod tools;

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use inference::ensure_local_http_inference;
use llm::{LlmClient, LlmOverrides};
use runtime::AgentRuntime;
use std::io::{self, Write};

/// 概要:
/// CLI引数を解釈し、one-shot実行またはinteractiveモード案内を行う。
///
/// # Returns
/// - `Result<()>`: 正常終了時は `Ok(())`。
///
/// # Errors
/// - one-shotでprompt引数が不足している場合。
/// - LLM設定解決やクライアント初期化に失敗した場合。
/// - ランタイム実行中にエラーが発生した場合。
#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let overrides = LlmOverrides {
        provider: cli.provider.clone(),
        endpoint: cli.endpoint.clone(),
        model: cli.model.clone(),
    };
    let (llm_client, resolved) = LlmClient::from_overrides(&overrides)?;
    let _inference_guard = ensure_local_http_inference(&resolved).await?;

    banner::print_banner();
    println!("Hello Limen");
    println!("mode: {}, provider: {}", cli.mode.as_str(), resolved.provider);
    println!();

    let runtime = AgentRuntime::with_llm(llm_client);

    match cli.mode {
        Mode::OneShot => {
            let input = cli.prompt.context(
                "one-shot mode requires <prompt>\nexample: limen --mode one-shot \"hello\"",
            )?;
            match runtime.run_once(&input).await {
                Ok(answer) => println!("{answer}"),
                Err(err) => anyhow::bail!(format_runtime_error(&err)),
            }
        }
        Mode::Interactive => {
            run_interactive(&runtime).await?;
        }
    }

    Ok(())
}

async fn run_interactive(runtime: &AgentRuntime) -> Result<()> {
    let mut session = runtime.start_session()?;
    println!("Interactive mode started. Type 'exit' or 'quit' to finish.");
    print_interactive_help();

    loop {
        print!("limen> ");
        io::stdout().flush()?;

        let mut input = String::new();
        let bytes = io::stdin().read_line(&mut input)?;
        if bytes == 0 {
            println!();
            break;
        }

        let input = input.trim();
        if input.is_empty() {
            continue;
        }
        if matches!(input, "exit" | "quit") {
            break;
        }
        if input == "/help" {
            print_interactive_help();
            continue;
        }
        if input == "/reset" {
            session.reset()?;
            println!("session context reset.");
            continue;
        }

        match session.send_user_input(input).await {
            Ok(answer) => println!("{answer}"),
            Err(err) => eprintln!("{}", format_runtime_error(&err)),
        }
    }

    Ok(())
}

fn format_runtime_error(err: &anyhow::Error) -> String {
    let detail = err.to_string();
    if detail.starts_with('[') {
        detail
    } else {
        format!(
            "[Runtime Failure]\nCause: {detail}\nNext action: Check configuration values and server logs."
        )
    }
}

fn print_interactive_help() {
    println!("Commands:");
    println!("  /help   show this help");
    println!("  /reset  clear current session context");
    println!("  exit    quit interactive mode");
    println!("  quit    quit interactive mode");
    println!("Usage:");
    println!("  type any prompt and press Enter to send");
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Mode {
    OneShot,
    Interactive,
}

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Self::OneShot => "one-shot",
            Self::Interactive => "interactive",
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "limen",
    version,
    about = "Limen agent CLI",
    long_about = "Limen CLI supports one-shot and interactive modes.\n\nExamples:\n  limen \"hello\"\n  limen --mode interactive --provider mock\n  limen --mode one-shot --provider http --endpoint http://127.0.0.1:8080/v1/chat/completions --model local-model \"summarize this\""
)]
struct Cli {
    #[arg(
        long,
        value_enum,
        default_value_t = Mode::OneShot,
        help = "Execution mode: one-shot (single request) or interactive (REPL)"
    )]
    mode: Mode,
    #[arg(long, help = "LLM provider override (e.g., mock, http)")]
    provider: Option<String>,
    #[arg(long, help = "HTTP provider endpoint override")]
    endpoint: Option<String>,
    #[arg(long, help = "HTTP provider model override")]
    model: Option<String>,
    #[arg(help = "Prompt text for one-shot mode")]
    prompt: Option<String>,
}
