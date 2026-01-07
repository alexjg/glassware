mod annotation;
mod cli;
mod config;
mod filter;
mod git;
mod graph;
mod parser;
mod project;
mod query;

use clap::Parser;

use cli::Cli;
use config::Config;
use tracing_subscriber::EnvFilter;

fn main() {
    tracing_subscriber::fmt().with_env_filter(EnvFilter::from_default_env()).init();
    // Parse CLI args (validates flags/options)
    let cli = Cli::parse();

    // Handle init command separately (doesn't require existing config)
    if let Some(cli::Commands::Init { force }) = &cli.command {
        match cli::run_init_command(*force) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }
    }

    // Load config and find project root
    let (config, root) = match Config::load() {
        Ok((c, r)) => (c, r),
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    };

    // Run the command
    match cli::run_command(&root, &config, cli.command) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}
