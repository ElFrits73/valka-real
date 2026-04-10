//! valka — CLI document engine
//!
//! Usage:
//!   valka info     <file>              — Document metadata
//!   valka text     <file>              — Extract plain text
//!   valka text     <file> -p <page>   — Text from specific page (PDF)
//!   valka search   <file> <query>     — Full-text search
//!   valka pages    <file>             — List all pages with dimensions
//!   valka annotate <file> <page> <text> — Add a note annotation
//!   valka check    <file>             — Validate document structure
//!   valka convert  <file> -o <out>    — Convert to text file
//!   valka bench    <file>             — Performance benchmark
//!   valka help                        — Show help

mod commands;

use std::process;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        print_help();
        process::exit(0);
    }

    let result = match args[1].as_str() {
        "info"     => commands::info::run(&args[2..]),
        "text"     => commands::text::run(&args[2..]),
        "search"   => commands::search::run(&args[2..]),
        "pages"    => commands::pages::run(&args[2..]),
        "annotate" => commands::annotate::run(&args[2..]),
        "check"    => commands::check::run(&args[2..]),
        "convert"  => commands::convert::run(&args[2..]),
        "bench"    => commands::bench::run(&args[2..]),
        "help" | "--help" | "-h" => { print_help(); Ok(()) }
        cmd => {
            eprintln!("valka: unknown command '{cmd}'. Run 'valka help' for usage.");
            process::exit(1);
        }
    };

    if let Err(e) = result {
        eprintln!("Error: {e}");
        process::exit(1);
    }
}

fn print_help() {
    println!("{}", r#"
Valka — Document Engine v0.1.0 — Holskyn Lab
Zero external dependencies. All code is original.

USAGE:
  valka <command> [arguments]

COMMANDS:
  info     <file>                   Document metadata (format, pages, size, etc.)
  text     <file> [-p <page>]       Extract plain text. -p: specific page (1-based)
  search   <file> <query>           Full-text search with line/column numbers
  pages    <file>                   List pages with dimensions (PDF)
  annotate <file> <page> <text>     Add a note annotation to a page
  check    <file>                   Validate document structure
  convert  <file> -o <output.txt>   Convert to plain text file
  bench    <file>                   Benchmark: open, parse, extract timing
  help                              Show this message

SUPPORTED FORMATS:
  PDF   — ISO 32000-2 (PDF 2.0), backward compatible to 1.0
  DOCX  — Office Open XML
  ODT   — OpenDocument Text
  JPEG, PNG, WebP, GIF, BMP, TIFF — Images (metadata + dimensions)
  TXT   — Plain text and Markdown

EXAMPLES:
  valka info document.pdf
  valka text document.pdf
  valka text document.pdf -p 3
  valka search document.pdf "annual report"
  valka pages document.pdf
  valka convert document.pdf -o output.txt
  valka bench document.pdf
"#);
}
