use valka_document::DocumentSession;
use super::{require_file, file_exists, separator};

pub fn run(args: &[String]) -> Result<(), String> {
    let path = require_file(args)?;
    file_exists(&path)?;

    // Parse -o <output>
    let output_path = {
        let mut out = None;
        let mut i = 1;
        while i < args.len() {
            if (args[i] == "-o" || args[i] == "--output") && i + 1 < args.len() {
                out = Some(std::path::PathBuf::from(&args[i + 1]));
                i += 2; continue;
            }
            i += 1;
        }
        out.unwrap_or_else(|| {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            std::path::PathBuf::from(format!("{}.txt", stem))
        })
    };

    println!();
    println!("  Valka — Convert to Text");
    separator();
    println!("  Input:  {}", path.display());
    println!("  Output: {}", output_path.display());
    separator();

    let session = DocumentSession::open(&path).map_err(|e| e.to_string())?;

    let text = session.plain_text()
        .ok_or_else(|| "Cannot extract text from this document type.".to_string())?;

    if text.trim().is_empty() {
        return Err("Document contains no extractable text.".to_string());
    }

    std::fs::write(&output_path, text.as_bytes())
        .map_err(|e| format!("Could not write output file: {e}"))?;

    let out_size = std::fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
    let word_count = text.split_whitespace().count();

    println!("  ✓ Converted successfully.");
    println!("  Words:  {}", word_count);
    println!("  Size:   {} bytes", out_size);
    separator();
    println!();
    Ok(())
}
