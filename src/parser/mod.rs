pub mod markdown;
pub mod typescript;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParserError {
    #[error("Failed to read file: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Malformed glassware tag at {file}:{line}: {message}")]
    MalformedTag {
        file: String,
        line: usize,
        message: String,
    },

    #[error("Invalid or empty ID at {file}:{line}")]
    InvalidId { file: String, line: usize },
}
