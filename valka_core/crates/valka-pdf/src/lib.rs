//! valka-pdf — PDF engine. ISO 32000-2. Zero external dependencies.

pub mod lexer;
pub mod object;
pub mod xref;
pub mod document;
pub mod content;
pub mod text_extract;

pub use document::{PdfDocument, PdfPage, PdfError};
pub use text_extract::extract_text;
