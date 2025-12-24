pub mod markdown;
pub mod typescript;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParserError {
    #[error("Failed to read file: {0}")]
    IoError(#[from] std::io::Error),
    #[error("Invalid or empty ID at {file}:{line}")]
    InvalidId { file: String, line: usize },
}
