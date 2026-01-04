use serde::{Serialize, Serializer};
use std::hash::{Hash, Hasher};

/// Serialize only the inner value of a SpannedValue, discarding the span.
/// Use with `#[serde(serialize_with = "serialize_spanned_value")]`.
pub fn serialize_spanned_value<T, S>(spanned: &SpannedValue<T>, serializer: S) -> Result<S::Ok, S::Error>
where
    T: Serialize,
    S: Serializer,
{
    spanned.value.serialize(serializer)
}

/// A span within a source file, using byte offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct SourceSpan {
    /// Byte offset from start of file.
    pub start: usize,
    /// Byte offset from start of file.
    pub end: usize,
}

impl SourceSpan {
    /// Create a new source span.
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

/// A value with its source location.
#[derive(Debug, Clone, Serialize)]
pub struct SpannedValue<T> {
    /// The actual value.
    pub value: T,
    /// The span in the source file where this value was found.
    pub span: SourceSpan,
}

impl<T> SpannedValue<T> {
    /// Create a new spanned value.
    pub fn new(value: T, span: SourceSpan) -> Self {
        Self { value, span }
    }
}

impl<T: PartialEq> PartialEq for SpannedValue<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value && self.span == other.span
    }
}

impl<T: Eq> Eq for SpannedValue<T> {}

impl<T: Hash> Hash for SpannedValue<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
        self.span.hash(state);
    }
}

impl<T: std::fmt::Display> std::fmt::Display for SpannedValue<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

impl<T> std::ops::Deref for SpannedValue<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}
