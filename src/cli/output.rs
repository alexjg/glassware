use crate::annotation::Annotation;

/// Display the project status: requirements, implementations, and unimplemented requirements.
pub fn display_status(
    requirements: &[&Annotation],
    implementations: &[&Annotation],
    unimplemented: &[&Annotation],
) {
    let implemented_count = requirements.len() - unimplemented.len();

    println!("Requirements: {} total, {} implemented, {} unimplemented",
        requirements.len(),
        implemented_count,
        unimplemented.len()
    );
    println!("Implementations: {}", implementations.len());
    println!();

    if !unimplemented.is_empty() {
        println!("Unimplemented requirements:");
        for annotation in unimplemented {
            println!(
                "  - {} ({}:{})",
                annotation.id,
                annotation.location.file_path.display(),
                annotation.location.start_line
            );
        }
    } else if !requirements.is_empty() {
        println!("All requirements are implemented!");
    }
}

/// Display requirements to stdout.
#[allow(dead_code)]
pub fn display_requirements(annotations: &[&Annotation]) {
    println!("Found {} requirements", annotations.len());
    for annotation in annotations {
        println!(
            "  - {} ({}:{})",
            annotation.id,
            annotation.location.file_path.display(),
            annotation.location.start_line
        );
    }
}
