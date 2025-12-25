use std::path::Path;

use crate::cli::OutputFormat;
use crate::git;
use crate::git::diff_parser::parse_unified_diff;
use crate::graph::{
    change_mapping::map_changes_to_requirements,
    diff::{change_mapping_to_json, compute_diff},
    Graph,
};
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

    // Get code-level changes
    let unified_diff = git::get_unified_diff(commitish, root)?;
    let file_diffs = parse_unified_diff(&unified_diff)?;
    let change_mapping = map_changes_to_requirements(&current_graph, file_diffs);

    // Output based on format
    match format {
        OutputFormat::Text => {
            // Display the diff in human-readable format
            display_diff(&diff, commitish, &change_mapping);

            // Return exit code 1 if there are changes, 0 otherwise
            if diff.has_changes() {
                Ok(1)
            } else {
                Ok(0)
            }
        }
        OutputFormat::Json => {
            // Output JSON format with code changes
            let mut json = diff.to_json(commitish, "working tree");
            json.code_changes = Some(change_mapping_to_json(&change_mapping));

            let json_str = serde_json::to_string_pretty(&json)?;
            println!("{}", json_str);

            // Always return 0 for JSON output (only errors return 1)
            Ok(0)
        }
    }
}

fn display_diff(
    diff: &crate::graph::diff::GraphDiff,
    commitish: &str,
    change_mapping: &crate::graph::change_mapping::ChangeMapping,
) {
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

    // Show code changes
    if !change_mapping.requirement_changes.is_empty() {
        println!("\nRequirements with Code Changes:");
        for (req_id, req_changes) in &change_mapping.requirement_changes {
            println!("\n  {}", req_id);
            if let Some(title) = req_changes.requirement.attributes.get("title") {
                println!("    {}", title.join(", "));
            }
            for impl_change in &req_changes.implementations {
                println!("    {} at {}",
                    impl_change.implementation.id,
                    impl_change.implementation.location.display()
                );
                for hunk in &impl_change.hunks {
                    let added = hunk.lines.iter().filter(|l| l.starts_with('+')).count();
                    let removed = hunk.lines.iter().filter(|l| l.starts_with('-')).count();
                    println!("      @@ -{},{} +{},{} @@ ({} added, {} removed)",
                        hunk.old_start, hunk.old_count,
                        hunk.new_start, hunk.new_count,
                        added, removed
                    );
                }
            }
        }
    }

    // Show orphaned changes
    if !change_mapping.orphaned_changes.is_empty() {
        println!("\nOrphaned Changes (not linked to requirements):");
        for orphaned in &change_mapping.orphaned_changes {
            println!("  {}", orphaned.file_path.display());
            for hunk in &orphaned.hunks {
                let added = hunk.lines.iter().filter(|l| l.starts_with('+')).count();
                let removed = hunk.lines.iter().filter(|l| l.starts_with('-')).count();
                println!("    @@ -{},{} +{},{} @@ ({} added, {} removed)",
                    hunk.old_start, hunk.old_count,
                    hunk.new_start, hunk.new_count,
                    added, removed
                );
            }
        }
    }
}
