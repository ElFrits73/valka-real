pub mod info;
pub mod text;
pub mod search;
pub mod pages;
pub mod annotate;
pub mod check;
pub mod convert;
pub mod bench;

use std::path::{Path, PathBuf};

pub fn require_file(args: &[String]) -> Result<PathBuf, String> {
    args.first().map(|s| PathBuf::from(s))
        .ok_or_else(|| "No file specified. Usage: valka <command> <file>".to_string())
}

pub fn file_exists(path: &Path) -> Result<(), String> {
    if !path.exists() { Err(format!("File not found: {}", path.display())) }
    else { Ok(()) }
}

/// Format bytes as human-readable size.
pub fn human_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B","KB","MB","GB","TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() { size /= 1024.0; unit += 1; }
    if unit == 0 { format!("{} {}", bytes, UNITS[0]) }
    else         { format!("{:.1} {}", size, UNITS[unit]) }
}

/// Horizontal separator line.
pub fn separator() { println!("{}", "─".repeat(60)); }

/// Print a key-value row.
pub fn kv(key: &str, value: &str) { println!("  {:<20} {}", format!("{}:", key), value); }
