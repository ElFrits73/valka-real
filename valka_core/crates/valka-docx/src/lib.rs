//! valka-docx — DOCX and ODT reader. Zero external dependencies.
//! DOCX/ODT are ZIP archives. We parse ZIP and XML from scratch.

mod zip;
mod xml;
pub mod docx;
pub mod odt;

pub use docx::{read_docx, DocError};
pub use odt::read_odt;

// ─── Shared document model ────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct RunProps {
    pub bold:          bool,
    pub italic:        bool,
    pub underline:     bool,
    pub strikethrough: bool,
    pub font_name:     Option<String>,
    /// Font size in half-points (24 = 12pt).
    pub font_size_hpt: Option<u32>,
    /// 0xRRGGBB color.
    pub color:         Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Run { pub text: String, pub props: RunProps }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alignment { #[default] Left, Center, Right, Justify }

#[derive(Debug, Clone, Default)]
pub struct ParaProps {
    pub alignment:   Alignment,
    pub style_name:  String,
    pub list_level:  u8,
    pub page_break:  bool,
}

#[derive(Debug, Clone)]
pub struct Paragraph { pub runs: Vec<Run>, pub props: ParaProps }

impl Paragraph {
    pub fn plain_text(&self) -> String { self.runs.iter().map(|r| r.text.as_str()).collect() }
    pub fn is_empty(&self)   -> bool   { self.runs.iter().all(|r| r.text.trim().is_empty()) }
}

#[derive(Debug, Clone)]
pub struct Cell    { pub blocks: Vec<Block>, pub col_span: u32 }
#[derive(Debug, Clone)]
pub struct Row     { pub cells: Vec<Cell> }
#[derive(Debug, Clone)]
pub struct Table   { pub rows: Vec<Row> }

#[derive(Debug, Clone)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
    PageBreak,
}

#[derive(Debug, Clone, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub title:  String,
    pub author: String,
}

impl Document {
    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        for block in &self.blocks {
            if let Block::Paragraph(p) = block {
                let t = p.plain_text();
                if !t.trim().is_empty() { s.push_str(t.trim()); s.push('\n'); }
            }
        }
        s
    }
    pub fn word_count(&self) -> usize { self.plain_text().split_whitespace().count() }
    pub fn paragraph_count(&self) -> usize {
        self.blocks.iter().filter(|b| matches!(b, Block::Paragraph(_))).count()
    }
}
