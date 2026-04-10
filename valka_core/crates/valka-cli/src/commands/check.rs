use valka_document::{DocumentSession, DocumentKind};
use valka_image::detect_format;
use super::{require_file, file_exists, separator};

pub fn run(args: &[String]) -> Result<(), String> {
    let path = require_file(args)?;
    file_exists(&path)?;

    let raw = std::fs::read(&path).map_err(|e| e.to_string())?;

    println!();
    println!("  Valka — Document Check");
    separator();
    println!("  File: {}", path.display());
    separator();

    let mut checks: Vec<(&str, bool, String)> = Vec::new();

    // Check 1: Format detectable
    let kind = {
        let by_magic = DocumentKind::from_magic(&raw);
        if by_magic != DocumentKind::Unknown { by_magic } else { DocumentKind::from_path(&path) }
    };
    checks.push(("Format detected", kind != DocumentKind::Unknown,
        if kind != DocumentKind::Unknown { kind.as_str().to_string() } else { "unknown".to_string() }));

    // Check 2: Can open
    let session_result = DocumentSession::open(&path);
    let can_open = session_result.is_ok();
    checks.push(("Opens successfully", can_open,
        if can_open { "yes".to_string() } else { session_result.as_ref().err().unwrap().to_string() }));

    if let Ok(session) = &session_result {
        // Check 3: Has pages
        let has_pages = session.page_count() > 0;
        checks.push(("Has pages", has_pages, format!("{} pages", session.page_count())));

        // Check 4: Page dimensions valid
        let dims_ok = (0..session.page_count()).all(|i|
            session.page(i).map(|p| p.width_pts > 0.0 && p.height_pts > 0.0).unwrap_or(false));
        checks.push(("Page dimensions valid", dims_ok,
            if dims_ok { "all pages have valid dimensions".to_string() }
            else { "one or more pages have zero dimensions".to_string() }));

        // Check 5: Text extractable
        if matches!(session.kind, DocumentKind::Pdf | DocumentKind::Docx | DocumentKind::Odt | DocumentKind::Text) {
            let has_text = session.plain_text().map(|t| !t.trim().is_empty()).unwrap_or(false);
            checks.push(("Text extractable", has_text,
                if has_text {
                    format!("{} words", session.meta.word_count)
                } else { "no text extracted".to_string() }));
        }

        // Check 6: File size reasonable
        let size_ok = raw.len() > 0 && raw.len() < 512 * 1024 * 1024;
        checks.push(("File size", size_ok, format!("{} bytes", raw.len())));
    }

    // Check for images
    if kind == DocumentKind::Image {
        if let Some(fmt) = detect_format(&raw) {
            checks.push(("Image format", true, fmt.to_string()));
            if let Ok(info) = valka_image::read_info(&raw) {
                let dims_ok = info.width > 0 && info.height > 0;
                checks.push(("Image dimensions", dims_ok,
                    format!("{} × {} px", info.width, info.height)));
            }
        }
    }

    // Print results
    let mut all_ok = true;
    for (label, ok, detail) in &checks {
        let icon = if *ok { "✓" } else { "✗" };
        println!("  {}  {:<28} {}", icon, format!("{label}:"), detail);
        if !ok { all_ok = false; }
    }

    separator();
    if all_ok {
        println!("  ✓ All checks passed. Document appears valid.");
    } else {
        println!("  ✗ Some checks failed. Document may be corrupt or unsupported.");
    }
    separator();
    println!();

    if all_ok { Ok(()) } else { Err("validation failed".to_string()) }
}
