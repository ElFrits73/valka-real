//! High-level text extraction from PDF documents.

use super::document::{PdfDocument, PdfError};
use super::content::{parse_content_stream, extract_text_runs};

/// Extract all text from a PDF file as a plain string.
/// Pages are separated by form-feed (\x0C).
pub fn extract_text(data: &[u8]) -> Result<String, PdfError> {
    let doc = PdfDocument::open(data)?;
    let mut out = String::new();
    for i in 0..doc.page_count() {
        let content = doc.page_content(i).unwrap_or_default();
        let ops  = parse_content_stream(&content);
        let runs = extract_text_runs(&ops);
        // Sort runs by Y (descending = top of page first), then X.
        let mut sorted = runs.clone();
        sorted.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)));
        for run in &sorted {
            if !run.text.trim().is_empty() {
                out.push_str(run.text.trim());
                out.push(' ');
            }
        }
        if i + 1 < doc.page_count() { out.push('\x0C'); } // page separator
    }
    Ok(out)
}

/// Extract text page by page.
pub fn extract_text_by_page(data: &[u8]) -> Result<Vec<String>, PdfError> {
    let doc = PdfDocument::open(data)?;
    let mut pages = Vec::new();
    for i in 0..doc.page_count() {
        let content = doc.page_content(i).unwrap_or_default();
        let ops  = parse_content_stream(&content);
        let runs = extract_text_runs(&ops);
        let mut sorted = runs; sorted.sort_by(|a,b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal));
        let text: String = sorted.iter().filter(|r| !r.text.trim().is_empty())
            .map(|r| format!("{} ", r.text.trim())).collect();
        pages.push(text);
    }
    Ok(pages)
}
