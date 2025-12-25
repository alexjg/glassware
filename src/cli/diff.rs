use std::path::Path;

use crate::cli::OutputFormat;
use crate::git;
use crate::graph::{diff::compute_diff, Graph};
use crate::project::scan_all_files;

pub fn run_diff_command(root: &Path, commitish: &str, format: OutputFormat) -> anyhow::Result<i32> {
    // Build the current graph
    let current_annotations = scan_all_files(root)?;
    let current_graph = Graph::build(current_annotations)?;

    // Extract the old commit to a temp directory
    let temp_dir = git::extract_commit_to_temp(commitish, root)?;
    let old_root = temp_dir.path();

    // Build the old graph
    let old_annotations = scan_all_files(old_root)?;
    let old_graph = Graph::build(old_annotations)?;

    // Compute the diff
    let diff = compute_diff(&old_graph, &current_graph, old_root, root);

    // Output based on format
    match format {
        OutputFormat::Text => {
            // Display the diff in human-readable format
            display_diff(&diff, commitish);

            // Return exit code 1 if there are changes, 0 otherwise
            if diff.has_changes() {
                Ok(1)
            } else {
                Ok(0)
            }
        }
        OutputFormat::Json => {
            // Output JSON format
            let json = diff.to_json(commitish, "working tree");
            let json_str = serde_json::to_string_pretty(&json)?;
            println!("{}", json_str);

            // Always return 0 for JSON output (only errors return 1)
            Ok(0)
        }
    }
}

fn display_diff(diff: &crate::graph::diff::GraphDiff, commitish: &str) {
    println!("Comparing {} to current working tree\n", commitish);

    if !diff.has_changes() {
        println!("No changes to requirements");
        return;
    }

    // Show new requirements
    if !diff.new_requirements.is_empty() {
        println!("New Requirements ({}):", diff.new_requirements.len());
        for req in &diff.new_requirements {
            println!("  + {} at {}", req.id, req.location.display());
            if let Some(title) = req.attributes.get("title") {
                println!("    {}", title.join(", "));
            }
        }
        println!();
    }

    // Show deleted requirements
    if !diff.deleted_requirements.is_empty() {
        println!("Deleted Requirements ({}):", diff.deleted_requirements.len());
        for req in &diff.deleted_requirements {
            println!("  - {} at {}", req.id, req.location.display());
            if let Some(title) = req.attributes.get("title") {
                println!("    {}", title.join(", "));
            }
        }
        println!();
    }

    // Show changed requirements
    if !diff.changed_requirements.is_empty() {
        println!("Changed Requirements ({}):", diff.changed_requirements.len());
        for (old, new) in &diff.changed_requirements {
            println!("  ~ {} ", old.id);
            println!("    Old: {}", old.location.display());
            println!("    New: {}", new.location.display());

            // Show attribute changes
            if old.attributes != new.attributes {
                for (key, old_val) in &old.attributes {
                    if let Some(new_val) = new.attributes.get(key) {
                        if old_val != new_val {
                            println!("    {}: {} -> {}", key, old_val.join(", "), new_val.join(", "));
                        }
                    } else {
                        println!("    {}: {} (removed)", key, old_val.join(", "));
                    }
                }
                for (key, new_val) in &new.attributes {
                    if !old.attributes.contains_key(key) {
                        println!("    {}: {} (added)", key, new_val.join(", "));
                    }
                }
            }
        }
        println!();
    }

    // Summary
    println!("Summary:");
    println!("  {} new, {} deleted, {} changed, {} unchanged",
        diff.new_requirements.len(),
        diff.deleted_requirements.len(),
        diff.changed_requirements.len(),
        diff.unchanged_requirements.len()
    );
}
