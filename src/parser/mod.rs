pub mod markdown;
pub mod rust;
pub mod typescript;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParserError {
    #[error("Failed to read file: {0}")]
    IoError(#[from] std::io::Error),
    #[error("Invalid or empty ID at {file}:{line}: {details}")]
    InvalidId { file: String, line: usize, details: String },
    #[error("Parse error in {file}: {message}")]
    ParseError { file: String, message: String },
    #[error("Annotation at {file}:{line} is not followed by a valid statement")]
    AnnotationWithoutStatement { file: String, line: usize },
    #[error("Annotation without an ID at {file}:{line}")]
    AnnotationWithoutId { file: String, line: usize },
    #[error("Invalid type: {type_name} at {file}:{line}")]
    InvalidType {
        type_name: String,
        file: String,
        line: usize,
    },

    #[error("missing type at {file}:{line}")]
    MissingType { file: String, line: usize },

    #[error("Invalid reference '{value}' for attribute '{attribute}' at {file}:{line}: {details}")]
    InvalidReference {
        value: String,
        attribute: String,
        file: String,
        line: usize,
        details: String,
    },
}
