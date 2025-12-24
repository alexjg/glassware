mod annotation;
mod cli;
mod graph;
mod parser;
mod project;

use clap::Parser;

use cli::Cli;
use project::find_project_root;

fn main() {
    // Parse CLI args (validates flags/options)
    let _cli = Cli::parse();

    // Find project root
    let root = match find_project_root() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    };

    // Run the default command
    match cli::run_default_command(&root) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}
