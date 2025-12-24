pub mod output;

use clap::Parser;
use std::path::Path;

use crate::graph::Graph;
use crate::project::scan_all_files;

#[derive(Parser, Debug)]
#[command(name = "glassware")]
#[command(about = "Link prose documents to their implementations in source code")]
pub struct Cli {}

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
