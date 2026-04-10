use valka_document::DocumentSession;
use super::{require_file, file_exists, separator};

pub fn run(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err("Usage: valka search <file> <query>".to_string());
    }
    let path = require_file(args)?;
    file_exists(&path)?;
    let query = args[1..].join(" ");

    let mut session = DocumentSession::open(&path).map_err(|e| e.to_string())?;
    let matches = session.search(&query);

    println!();
    println!("  Valka — Search Results");
    separator();
    println!("  File:  {}", path.display());
    println!("  Query: \"{}\"", query);
    println!("  Found: {} match{}", matches.len(), if matches.len() == 1 { "" } else { "es" });
    separator();

    if matches.is_empty() {
        println!("  No matches found.");
    } else {
        let show = matches.len().min(50);
        for (i, m) in matches.iter().take(show).enumerate() {
            // Highlight the match inside the snippet.
            let snippet = m.snippet.trim().replace('\n', " ").replace('\x0C', " ");
            let highlighted = highlight_match(&snippet, &query);
            println!("  [{:>3}] Line {:>5}, Col {:>3} │ {}",
                i + 1, m.line, m.column, highlighted);
        }
        if matches.len() > 50 {
            println!();
            println!("  ... {} more matches not shown (use a more specific query).",
                matches.len() - 50);
        }
    }

    separator();
    println!();
    Ok(())
}

/// Simple highlight: wrap match in [ ] markers for terminal display.
fn highlight_match(snippet: &str, query: &str) -> String {
    let lower_s = snippet.to_ascii_lowercase();
    let lower_q = query.to_ascii_lowercase();
    if let Some(pos) = lower_s.find(&lower_q) {
        let before = &snippet[..pos];
        let matched = &snippet[pos..pos + query.len().min(snippet.len() - pos)];
        let after   = &snippet[pos + matched.len()..];
        // Truncate before to at most 30 chars
        let before_trunc = if before.len() > 30 {
            format!("…{}", &before[before.len()-30..])
        } else { before.to_string() };
        format!("{}[{}]{}", before_trunc, matched, &after[..after.len().min(40)])
    } else {
        snippet[..snippet.len().min(70)].to_string()
    }
}
