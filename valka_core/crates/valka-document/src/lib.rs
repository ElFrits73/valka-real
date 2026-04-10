//! valka-document — unified document abstraction.
//! Wraps all format engines into a single DocumentSession.

use std::path::{Path, PathBuf};
use valka_search::SearchIndex;

pub mod annotation;
pub mod history;

pub use annotation::{Annotation, AnnotationKind};
pub use history::{EditHistory, EditCommand};

// ─── Document kind ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentKind { Pdf, Docx, Odt, Image, Text, Unknown }

impl DocumentKind {
    pub fn from_path(path: &Path) -> Self {
        match path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("pdf")           => Self::Pdf,
            Some("docx"|"docm")   => Self::Docx,
            Some("odt")           => Self::Odt,
            Some("jpg"|"jpeg"|"png"|"webp"|"gif"|"bmp"|"tiff"|"tif") => Self::Image,
            Some("txt"|"md"|"markdown"|"rst") => Self::Text,
            _ => Self::Unknown,
        }
    }
    pub fn from_magic(bytes: &[u8]) -> Self {
        if bytes.starts_with(b"%PDF-")                     { return Self::Pdf;   }
        if bytes.starts_with(&[0xFF,0xD8])                 { return Self::Image; }
        if bytes.starts_with(&[0x89,b'P',b'N',b'G'])       { return Self::Image; }
        if bytes.starts_with(b"PK\x03\x04")                { return Self::Docx;  } // refined later
        Self::Unknown
    }
    pub fn as_str(&self) -> &'static str {
        match self { Self::Pdf=>"PDF", Self::Docx=>"DOCX", Self::Odt=>"ODT",
                     Self::Image=>"Image", Self::Text=>"Text", Self::Unknown=>"Unknown" }
    }
}

// ─── Document metadata ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct DocumentMeta {
    pub title:    String,
    pub author:   String,
    pub subject:  String,
    pub keywords: String,
    pub page_count: usize,
    pub word_count: usize,
    pub file_size:  u64,
    pub version:    String,
}

// ─── Page info ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct PageInfo {
    pub width_pts:  f64,
    pub height_pts: f64,
    pub rotation:   i32,
}

// ─── DocumentSession ──────────────────────────────────────────────────────────

pub struct DocumentSession {
    pub kind:        DocumentKind,
    pub path:        PathBuf,
    pub meta:        DocumentMeta,
    pub pages:       Vec<PageInfo>,
    pub annotations: Vec<Annotation>,
    pub raw_bytes:   Vec<u8>,
    pub dirty:       bool,
    history:         EditHistory,
    search_index:    Option<SearchIndex>,
    plain_text_cache: Option<String>,
}

impl DocumentSession {
    /// Open a document from `path`, reading and parsing it.
    pub fn open(path: &Path) -> Result<Self, DocumentError> {
        let raw_bytes = std::fs::read(path)
            .map_err(|e| DocumentError::Io(e.to_string()))?;
        let file_size = raw_bytes.len() as u64;

        // Detect format.
        let kind = {
            let by_magic = DocumentKind::from_magic(&raw_bytes);
            if by_magic != DocumentKind::Unknown { by_magic } else { DocumentKind::from_path(path) }
        };

        // Refine ZIP-based formats.
        let kind = if kind == DocumentKind::Docx {
            if path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() == Some("odt") {
                DocumentKind::Odt
            } else { DocumentKind::Docx }
        } else { kind };

        let (meta, pages, plain_text) = Self::parse(&raw_bytes, &kind, file_size)?;

        let mut session = DocumentSession {
            kind, path: path.to_path_buf(), meta, pages, annotations: Vec::new(),
            raw_bytes, dirty: false, history: EditHistory::new(),
            search_index: None, plain_text_cache: None,
        };
        if let Some(text) = plain_text {
            session.search_index   = Some(SearchIndex::build(&text));
            session.plain_text_cache = Some(text);
        }
        Ok(session)
    }

    fn parse(bytes: &[u8], kind: &DocumentKind, file_size: u64) -> Result<(DocumentMeta, Vec<PageInfo>, Option<String>), DocumentError> {
        match kind {
            DocumentKind::Pdf => {
                let doc = valka_pdf::PdfDocument::open(bytes)
                    .map_err(|e| DocumentError::Parse(e.to_string()))?;
                let pages: Vec<PageInfo> = (0..doc.page_count())
                    .map(|i| doc.page(i).map(|p| PageInfo {
                        width_pts: p.width(), height_pts: p.height(), rotation: p.rotation,
                    }).unwrap_or(PageInfo { width_pts: 612.0, height_pts: 792.0, rotation: 0 }))
                    .collect();
                let plain = valka_pdf::extract_text(bytes).ok();
                let wc    = plain.as_deref().map(|t| t.split_whitespace().count()).unwrap_or(0);
                let meta  = DocumentMeta {
                    title: String::new(), author: String::new(),
                    subject: String::new(), keywords: String::new(),
                    page_count: doc.page_count(), word_count: wc,
                    file_size, version: doc.version.clone(),
                };
                Ok((meta, pages, plain))
            }
            DocumentKind::Docx => {
                let doc = valka_docx::read_docx(bytes)
                    .map_err(|e| DocumentError::Parse(e.to_string()))?;
                let wc   = doc.word_count();
                let text = doc.plain_text();
                let meta = DocumentMeta {
                    title: doc.title, author: doc.author,
                    page_count: 1, word_count: wc, file_size,
                    ..Default::default()
                };
                let pages = vec![PageInfo { width_pts: 612.0, height_pts: 792.0, rotation: 0 }];
                Ok((meta, pages, Some(text)))
            }
            DocumentKind::Odt => {
                let doc = valka_docx::read_odt(bytes)
                    .map_err(|e| DocumentError::Parse(e.to_string()))?;
                let wc   = doc.word_count();
                let text = doc.plain_text();
                let meta = DocumentMeta {
                    title: doc.title, author: doc.author,
                    page_count: 1, word_count: wc, file_size,
                    ..Default::default()
                };
                let pages = vec![PageInfo { width_pts: 612.0, height_pts: 792.0, rotation: 0 }];
                Ok((meta, pages, Some(text)))
            }
            DocumentKind::Image => {
                let info = valka_image::read_info(bytes)
                    .map_err(|e| DocumentError::Parse(e.to_string()))?;
                let meta = DocumentMeta {
                    title: String::new(), page_count: 1, file_size,
                    version: info.format.to_string(),
                    ..Default::default()
                };
                let (wp, hp) = (info.width as f64 * 0.75, info.height as f64 * 0.75); // px → pt (96dpi)
                let pages = vec![PageInfo { width_pts: wp, height_pts: hp, rotation: 0 }];
                Ok((meta, pages, None))
            }
            DocumentKind::Text => {
                let text = String::from_utf8_lossy(bytes).into_owned();
                let wc   = text.split_whitespace().count();
                let meta = DocumentMeta { page_count: 1, word_count: wc, file_size, ..Default::default() };
                let pages = vec![PageInfo { width_pts: 612.0, height_pts: 792.0, rotation: 0 }];
                Ok((meta, pages, Some(text)))
            }
            DocumentKind::Unknown => {
                Err(DocumentError::UnsupportedFormat)
            }
        }
    }

    pub fn page_count(&self)                 -> usize        { self.pages.len() }
    pub fn page(&self, i: usize)             -> Option<&PageInfo> { self.pages.get(i) }
    pub fn plain_text(&self)                 -> Option<&str>  { self.plain_text_cache.as_deref() }

    /// Full-text search. Returns matches sorted by byte offset.
    pub fn search(&mut self, query: &str) -> Vec<valka_search::SearchMatch> {
        if let Some(idx) = &self.search_index { return idx.find(query); }
        Vec::new()
    }

    pub fn add_annotation(&mut self, ann: Annotation) -> usize {
        let id = self.annotations.len();
        self.annotations.push(ann);
        self.dirty = true;
        id
    }
    pub fn remove_annotation(&mut self, id: usize) -> bool {
        if id < self.annotations.len() { self.annotations.remove(id); self.dirty = true; true }
        else { false }
    }

    pub fn rotate_page(&mut self, index: usize, delta: i32) {
        if let Some(p) = self.pages.get_mut(index) {
            p.rotation = ((p.rotation + delta) % 360 + 360) % 360;
            self.dirty = true;
        }
    }

    pub fn can_undo(&self) -> bool { self.history.can_undo() }
    pub fn can_redo(&self) -> bool { self.history.can_redo() }

    pub fn undo(&mut self) -> bool {
        if let Some(cmd) = self.history.undo() {
            let _ = cmd.unapply(self); self.dirty = true; true
        } else { false }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(cmd) = self.history.redo() {
            let _ = cmd.apply(self); self.dirty = true; true
        } else { false }
    }

    pub fn mark_saved(&mut self) { self.dirty = false; }
}

// ─── Error ────────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum DocumentError {
    Io(String), Parse(String), UnsupportedFormat,
}
impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(s)      => write!(f, "I/O error: {s}"),
            Self::Parse(s)   => write!(f, "parse error: {s}"),
            Self::UnsupportedFormat => write!(f, "unsupported format"),
        }
    }
}
impl std::error::Error for DocumentError {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn kind_from_ext() {
        assert_eq!(DocumentKind::from_path(Path::new("doc.pdf")),  DocumentKind::Pdf);
        assert_eq!(DocumentKind::from_path(Path::new("doc.docx")), DocumentKind::Docx);
        assert_eq!(DocumentKind::from_path(Path::new("img.png")),  DocumentKind::Image);
    }
    #[test] fn kind_from_magic_pdf() {
        assert_eq!(DocumentKind::from_magic(b"%PDF-1.7"), DocumentKind::Pdf);
    }
    #[test] fn kind_from_magic_jpeg() {
        assert_eq!(DocumentKind::from_magic(&[0xFF,0xD8,0xFF,0xE0]), DocumentKind::Image);
    }
}
