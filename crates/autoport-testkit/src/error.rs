//! What a helper that can fail returns.

/// A helper's result: its error is what failed below it (vicerpf, the zip writer, an encoder).
pub type Fallible<T> = Result<T, Box<dyn std::error::Error>>;
