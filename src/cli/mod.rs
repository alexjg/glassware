pub mod diff;
pub mod output;

use clap::{Parser, Subcommand, ValueEnum};
use std::path::Path;

use crate::graph::Graph;
use crate::project::scan_all_files;

#[derive(Debug, Clone, ValueEnum)]
pub enum OutputFormat {
    Text,
    Json,
}

#[derive(Parser, Debug)]
#[command(name = "glassware")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Show details of a specific annotation as JSON
    Show {
        /// The annotation ID to show
        id: String,
    },
    /// Show changes to requirements between commits
    Diff {
        /// The commit, branch, or tag to compare against (e.g., HEAD~1, main, abc123)
        commitish: String,

        /// Output format (default: text)
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,
    },
}

/// Run a CLI command.
pub fn run_command(root: &Path, command: Option<Commands>) -> anyhow::Result<i32> {
    match command {
        Some(Commands::Show { id }) => run_show_command(root, &id),
        Some(Commands::Diff { commitish, format }) => diff::run_diff_command(root, &commitish, format),
        None => run_default_command(root),
    }
}

/// Run the default command: show requirements and their implementation status.
pub fn run_default_command(root: &Path) -> anyhow::Result<i32> {
    let annotations = scan_all_files(root)?;
    let graph = Graph::build(annotations)?;

    let requirements = graph.requirements();
    let implementations = graph.implementations();
    let unimplemented = graph.unimplemented_requirements();

    output::display_status(&requirements, &implementations, &unimplemented);

    // Exit with code 1 if any requirements are unimplemented
    if unimplemented.is_empty() {
        Ok(0)
    } else {
        Ok(1)
    }
}

/// Run the show command: output a specific annotation as JSON.
pub fn run_show_command(root: &Path, id: &str) -> anyhow::Result<i32> {
    let annotations = scan_all_files(root)?;
    let graph = Graph::build(annotations)?;
    let id = match id.parse() {
        Ok(aid) => aid,
        Err(_) => {
            eprintln!("Error: Invalid annotation ID '{}'", id);
            return Ok(1);
        }
    };

    // Find the annotation with the given ID
    if let Some(annotation) = graph.get_annotation(&id) {
        let json = serde_json::to_string_pretty(annotation)?;
        println!("{}", json);
        Ok(0)
    } else {
        eprintln!("Error: Annotation '{}' not found", id);
        Ok(1)
    }
}
