use super::{require_file, file_exists};

pub fn run(args: &[String]) -> Result<(), String> {
    let path = require_file(args)?;
    file_exists(&path)?;

    // Parse optional -p <page>
    let page_filter: Option<usize> = {
        let mut p = None;
        let mut i = 1;
        while i < args.len() {
            if args[i] == "-p" || args[i] == "--page" {
                if let Some(n) = args.get(i + 1) {
                    p = n.parse::<usize>().ok().map(|n| n.saturating_sub(1));
                    i += 2; continue;
                }
            }
            i += 1;
        }
        p
    };

    let raw = std::fs::read(&path).map_err(|e| e.to_string())?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();

    match ext.as_str() {
        "pdf" => {
            use valka_pdf::{extract_text, text_extract::extract_text_by_page};
            match page_filter {
                Some(page_idx) => {
                    let pages = extract_text_by_page(&raw).map_err(|e| e.to_string())?;
                    if page_idx >= pages.len() {
                        return Err(format!("Page {} does not exist (document has {} pages)",
                            page_idx + 1, pages.len()));
                    }
                    print!("{}", pages[page_idx]);
                }
                None => {
                    let text = extract_text(&raw).map_err(|e| e.to_string())?;
                    print!("{}", text);
                }
            }
        }
        "docx" | "docm" => {
            let doc = valka_docx::read_docx(&raw).map_err(|e| e.to_string())?;
            print!("{}", doc.plain_text());
        }
        "odt" => {
            let doc = valka_docx::read_odt(&raw).map_err(|e| e.to_string())?;
            print!("{}", doc.plain_text());
        }
        "txt" | "md" | "markdown" | "rst" => {
            let text = String::from_utf8_lossy(&raw);
            print!("{}", text);
        }
        _ => {
            // Try PDF parser as fallback
            use valka_pdf::extract_text;
            if raw.starts_with(b"%PDF-") {
                let text = extract_text(&raw).map_err(|e| e.to_string())?;
                print!("{}", text);
            } else {
                return Err(format!("Cannot extract text from this format. Use 'valka info' to see document details."));
            }
        }
    }

    Ok(())
}
