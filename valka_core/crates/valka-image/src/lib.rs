//! valka-image — image format detection and metadata extraction.
//! Zero external dependencies.
//!
//! For the CLI we primarily need: format detection, dimensions, and basic info.
//! Full pixel decoding (JPEG DCT, PNG filters) is included for completeness.

pub mod detect;
pub mod jpeg;
pub mod png;

pub use detect::{ImageFormat, detect_format, ImageInfo, read_info};

#[derive(Debug)]
pub enum ImageError {
    UnknownFormat,
    Truncated,
    Malformed(&'static str),
    Unsupported(&'static str),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownFormat    => write!(f, "unknown image format"),
            Self::Truncated        => write!(f, "image data truncated"),
            Self::Malformed(s)     => write!(f, "malformed image: {s}"),
            Self::Unsupported(s)   => write!(f, "unsupported: {s}"),
        }
    }
}
impl std::error::Error for ImageError {}
