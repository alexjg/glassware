pub mod diff;
pub mod wire_up;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use std::path::Path;

use crate::config::Config;
use crate::graph::Graph;
use crate::project::scan_all_files;
use crate::query::{execute_query, format_grouped_query_results, format_query_results, GroupMode};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum OutputFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
pub(crate) enum CliGroupMode {
    /// Node appears only in the first matching group
    Unique,
    /// Node appears in all matching groups
    #[default]
    Duplicate,
}

impl From<CliGroupMode> for GroupMode {
    fn from(mode: CliGroupMode) -> Self {
        match mode {
            CliGroupMode::Unique => GroupMode::Unique,
            CliGroupMode::Duplicate => GroupMode::Duplicate,
        }
    }
}

#[derive(Parser, Debug)]
#[command(name = "glassware")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Initialize a new glassware project with default configuration
    Init {
        /// Overwrite existing glassware.toml if present
        #[arg(long)]
        force: bool,
    },
    /// Show details of a specific annotation as JSON
    Show {
        /// The annotation ID to show
        id: String,
    },
    /// Show changes to annotations between commits for a named query
    Diff {
        /// The name of the query to execute (defined in glassware.toml)
        query_name: String,

        /// The commit to compare from (default: HEAD)
        #[arg(long)]
        from: Option<String>,

        /// The commit to compare to (default: working tree)
        #[arg(long)]
        to: Option<String>,

        /// Output format (default: text)
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,

        /// How to handle nodes that match multiple groups (default: duplicate)
        #[arg(long, value_enum, default_value = "duplicate")]
        group_mode: CliGroupMode,
    },
    /// Execute a named query from the configuration
    Query {
        /// The name of the query to execute (defined in glassware.toml)
        name: String,

        /// Output format (default: text)
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,

        /// Group results by a path expression (e.g., "outgoing.implements")
        #[arg(long)]
        group_by: Option<String>,

        /// How to handle nodes that match multiple groups (default: duplicate)
        #[arg(long, value_enum, default_value = "duplicate")]
        group_mode: CliGroupMode,
    },
    /// Wire up WIP annotation IDs and references
    #[command(name = "wire-up-annotations")]
    WireUp {
        /// Show what would be changed without modifying files
        #[arg(long)]
        dry_run: bool,
        /// Enable interactive prompts for ambiguous references (auto-detected from TTY by default)
        #[arg(long, conflicts_with = "no_interactive")]
        interactive: bool,
        /// Disable interactive prompts (fail on ambiguous references)
        #[arg(long, conflicts_with = "interactive")]
        no_interactive: bool,
        /// Output format (text or json)
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,
    },
}

/// Run the init command: create a glassware.toml file.
// glassware[type="implementation", id="init--a6e29610", requirements="requirement-cli-init--7450e121"]
pub fn run_init_command(force: bool) -> anyhow::Result<i32> {
    let config_path = std::env::current_dir()?.join("glassware.toml");

    // glassware-begin[type="implementation", id="init-throw-if-existing--17bfc3e3", requirements="requirement-cli-init-throw-if-existing--cd8dcfa1"]
    // Check if config already exists
    if config_path.exists() && !force {
        eprintln!("Error: glassware.toml already exists in this directory.");
        eprintln!("Use --force to overwrite.");
        return Ok(1);
    }
    // glassware-end[id="init-throw-if-existing--17bfc3e3"]

    // Create default config
    // glassware-begin[type="implementation", id="init-create-default-config--b2cfa7eb", requirements="requirement-cli-init-create-default-config--286dff67"]
    let config = Config::default_config();

    // Write to file
    config.write_to_file(&config_path)?;
    // glassware-end[id="init-create-default-config--b2cfa7eb"]

    // glassware-begin[id="init-force-overwrite--a4ff72fb", type="implementation", requirements="requirement-cli-init-force-overwrite--4a897c3b"]
    if force && config_path.exists() {
        println!("glassware.toml overwritten successfully.");
    } else {
        println!("glassware.toml created successfully.");
    }
    // glassware-end[id="init-force-overwrite--a4ff72fb"]
    println!("\nNext steps:");
    println!("  1. Add annotations to your code (markdown or TypeScript files)");
    println!("  2. Run 'glassware query unmet-requirements' to see unimplemented requirements");

    Ok(0)
}

/// Run a CLI command.
pub fn run_command(root: &Path, config: &Config, command: Option<Commands>) -> anyhow::Result<i32> {
    match command {
        Some(Commands::Init { .. }) => {
            // Already handled in main.rs before config is loaded
            unreachable!("Init command should be handled before config loading")
        }
        Some(Commands::Show { id }) => run_show_command(root, config, &id),
        Some(Commands::Diff {
            query_name,
            from,
            to,
            format,
            group_mode,
        }) => diff::run_diff_command(
            root,
            config,
            &query_name,
            from.as_deref(),
            to.as_deref(),
            format,
            group_mode,
        ),
        Some(Commands::Query {
            name,
            format,
            group_by,
            group_mode,
        }) => run_query_command(root, config, &name, format, group_by.as_deref(), group_mode),
        Some(Commands::WireUp {
            dry_run,
            interactive,
            no_interactive,
            format,
        }) => {
            // Determine effective interactive mode:
            // - --interactive forces interactive mode
            // - --no-interactive forces non-interactive mode
            // - Default: auto-detect from TTY
            let effective_interactive = if interactive {
                true
            } else if no_interactive {
                false
            } else {
                wire_up::is_interactive()
            };
            wire_up::run_wire_up_command(root, config, dry_run, effective_interactive, format)
        }
        None => {
            // No subcommand provided - print help
            Cli::command().print_help()?;
            println!(); // Add newline after help
            Ok(0)
        }
    }
}

/// Run the show command: output a specific annotation as JSON.
pub fn run_show_command(root: &Path, config: &Config, id: &str) -> anyhow::Result<i32> {
    let annotations = scan_all_files(root, config)?;
    let graph = Graph::build(annotations, config)?;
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

/// Run the query command: execute a named query and display results.
fn run_query_command(
    root: &Path,
    config: &Config,
    query_name: &str,
    format: OutputFormat,
    group_by_flag: Option<&str>,
    group_mode: CliGroupMode,
) -> anyhow::Result<i32> {
    let annotations = scan_all_files(root, config)?;
    let graph = Graph::build(annotations, config)?;

    match execute_query(query_name, config, &graph) {
        Ok(result) => {
            // Determine group_by: CLI flag overrides config
            let group_by = group_by_flag.or_else(|| {
                config
                    .queries
                    .get(query_name)
                    .and_then(|q| q.group_by.as_deref())
            });

            let output = if let Some(group_by_path) = group_by {
                match format_grouped_query_results(
                    &result,
                    group_by_path,
                    group_mode.into(),
                    &graph,
                    format,
                    root,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("Error: {}", e);
                        return Ok(1);
                    }
                }
            } else {
                format_query_results(&result, &graph, format, root)
            };
            println!("{}", output);
            Ok(0)
        }
        Err(e) => {
            eprintln!("Error: {}", e);
            Ok(1)
        }
    }
}
