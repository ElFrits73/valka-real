use valka_document::{DocumentSession, Annotation};
use super::{require_file, file_exists, separator};

pub fn run(args: &[String]) -> Result<(), String> {
    if args.len() < 3 {
        return Err("Usage: valka annotate <file> <page> <text>".to_string());
    }
    let path  = require_file(args)?;
    file_exists(&path)?;
    let page: usize = args[1].parse::<usize>()
        .map_err(|_| "Page must be a number")?.saturating_sub(1);
    let text = args[2..].join(" ");

    let mut session = DocumentSession::open(&path).map_err(|e| e.to_string())?;

    if page >= session.page_count() {
        return Err(format!("Page {} does not exist (document has {} pages)",
            page + 1, session.page_count()));
    }

    let ann = Annotation::note(page, [0.1, 0.1, 0.5, 0.15], &text);
    let id  = session.add_annotation(ann);

    println!();
    separator();
    println!("  Annotation added.");
    separator();
    println!("  File:  {}", path.display());
    println!("  Page:  {}", page + 1);
    println!("  Text:  {}", text);
    println!("  ID:    {}", id);
    println!();
    println!("  Note: annotations are stored in-session only.");
    println!("  PDF annotation writing is a Premium feature (coming in next release).");
    separator();
    println!();
    Ok(())
}
