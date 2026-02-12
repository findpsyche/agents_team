mod orchestrator;

use clap::Parser;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "forge", about = "Multi-agent project building system")]
struct Cli {
    /// User input describing what to build (optional for REPL mode)
    #[arg(short, long)]
    input: Option<String>,

    /// Path to config file
    #[arg(short, long, default_value = "forge.toml")]
    config: String,

    /// Verbosity level
    #[arg(short, long, default_value = "info")]
    log_level: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new(&cli.log_level))
        )
        .init();

    let config = forge_core::config::ForgeConfig::from_file(&cli.config)
        .map_err(|e| anyhow::anyhow!("{}", e))?;

    if let Some(input) = cli.input {
        // Single-shot mode (backward compatible)
        tracing::info!("Forge starting (single-shot mode)...");
        let result = orchestrator::run(config, &input).await
            .map_err(|e| anyhow::anyhow!("{}", e))?;

        println!("\n{}", "=".repeat(60));
        println!("FORGE — Final Report");
        println!("{}\n", "=".repeat(60));
        println!("{}", result);
    } else {
        // REPL mode
        tracing::info!("Forge starting (interactive mode)...");
        run_repl(config).await?;
    }

    Ok(())
}

async fn run_repl(config: forge_core::config::ForgeConfig) -> anyhow::Result<()> {
    use std::io::{self, BufRead, Write};

    println!("Forge Interactive Mode");
    println!("Type your request, or 'quit' to exit.\n");

    let mut session = orchestrator::Session::new(config).await
        .map_err(|e| anyhow::anyhow!("{}", e))?;

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    loop {
        print!("forge> ");
        stdout.flush()?;

        let mut line = String::new();
        if stdin.lock().read_line(&mut line)? == 0 {
            break; // EOF
        }

        let input = line.trim();
        if input.is_empty() {
            continue;
        }
        if input == "quit" || input == "exit" {
            println!("Goodbye!");
            break;
        }

        match session.handle_input(input).await {
            Ok(output) => {
                println!("\n{}\n", output);
            }
            Err(e) => {
                eprintln!("Error: {}\n", e);
            }
        }
    }

    Ok(())
}
