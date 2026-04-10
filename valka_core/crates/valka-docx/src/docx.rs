//! DOCX (Office Open XML) reader.

use std::collections::HashMap;
use super::zip::ZipArchive;
use super::xml::{XmlParser, Event, attr, decode_entities};
use super::*;

#[derive(Debug)]
pub enum DocError {
    NotDocx, Zip(super::zip::ZipError), Xml(super::xml::XmlError), Malformed(&'static str),
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotDocx       => write!(f, "not a DOCX file"),
            Self::Zip(_)        => write!(f, "ZIP error"),
            Self::Xml(e)        => write!(f, "XML error: {}", e.0),
            Self::Malformed(s)  => write!(f, "malformed DOCX: {s}"),
        }
    }
}
impl std::error::Error for DocError {}

pub fn read_docx(data: &[u8]) -> Result<Document, DocError> {
    let archive = ZipArchive::new(data).map_err(DocError::Zip)?;
    if archive.find("word/document.xml").is_none() { return Err(DocError::NotDocx); }

    let rels        = load_rels(&archive);
    let (title, author) = load_core_props(&archive);
    let doc_xml     = archive.read_name("word/document.xml").map_err(DocError::Zip)?;
    let src         = std::str::from_utf8(&doc_xml).map_err(|_| DocError::Malformed("UTF-8"))?;
    let blocks      = parse_body(src, &rels)?;

    Ok(Document { blocks, title, author })
}

fn load_rels(archive: &ZipArchive<'_>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = match archive.read_name("word/_rels/document.xml.rels") { Ok(b)=>b, Err(_)=>return map };
    let src   = match std::str::from_utf8(&bytes) { Ok(s)=>s, Err(_)=>return map };
    let mut p = XmlParser::new(src);
    while let Ok(Some(ev)) = p.next() {
        if let Event::Start { name: "Relationship", attrs, .. } = ev {
            let id     = attr(&attrs, "Id").to_string();
            let target = attr(&attrs, "Target").to_string();
            if !id.is_empty() { map.insert(id, target); }
        }
    }
    map
}

fn load_core_props(archive: &ZipArchive<'_>) -> (String, String) {
    let bytes = match archive.read_name("docProps/core.xml") { Ok(b)=>b, Err(_)=>return (String::new(),String::new()) };
    let src   = match std::str::from_utf8(&bytes) { Ok(s)=>s, Err(_)=>return (String::new(),String::new()) };
    let mut p = XmlParser::new(src);
    let mut title = String::new(); let mut author = String::new();
    let mut in_title = false; let mut in_author = false;
    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name, .. } => { in_title = name == "dc:title"; in_author = name == "dc:creator"; }
            Event::Text(t) => {
                if in_title  { title  = decode_entities(t); }
                if in_author { author = decode_entities(t); }
            }
            Event::End { .. } => { in_title = false; in_author = false; }
            _ => {}
        }
    }
    (title, author)
}

fn parse_body(src: &str, rels: &HashMap<String, String>) -> Result<Vec<Block>, DocError> {
    let mut p = XmlParser::new(src);
    let mut blocks = Vec::new();
    let mut in_body = false;
    let mut depth   = 0i32;

    while let Ok(Some(ev)) = p.next() {
        match &ev {
            Event::Start { name, .. } => {
                if *name == "w:body" { in_body = true; continue; }
                if in_body {
                    depth += 1;
                    if depth == 1 {
                        match *name {
                            "w:p"   => { let para = parse_para(&mut p, rels)?; blocks.push(Block::Paragraph(para)); depth -= 1; }
                            "w:tbl" => { let tbl  = parse_table(&mut p, rels)?; blocks.push(Block::Table(tbl)); depth -= 1; }
                            _ => {}
                        }
                    }
                }
            }
            Event::End { name } => {
                if in_body && *name != "w:body" { depth -= 1; if depth < 0 { depth = 0; } }
                if *name == "w:body" { break; }
            }
            _ => {}
        }
    }
    Ok(blocks)
}

fn parse_para(p: &mut XmlParser<'_>, rels: &HashMap<String, String>) -> Result<Paragraph, DocError> {
    let mut props    = ParaProps::default();
    let mut runs     = Vec::new();
    let mut run_p    = RunProps::default();
    let mut in_r     = false;
    let mut in_rpr   = false;
    let mut in_ppr   = false;
    let mut run_text = String::new();
    let mut hyperlink_url: Option<String> = None;
    let mut in_link  = false;

    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name, attrs, self_closing } => {
                match name {
                    "w:pPr"      => { in_ppr = true; }
                    "w:rPr"      => { in_rpr = true; }
                    "w:r"        => { in_r = true; run_text.clear(); }
                    "w:hyperlink" => {
                        in_link = true;
                        let rid = attr(&attrs, "r:id");
                        hyperlink_url = if rid.is_empty() { None } else { rels.get(rid).cloned() };
                    }
                    // Paragraph props
                    "w:jc" if in_ppr => {
                        props.alignment = match attr(&attrs, "w:val") {
                            "center"|"centre" => Alignment::Center,
                            "right"           => Alignment::Right,
                            "both"|"justify"  => Alignment::Justify,
                            _                 => Alignment::Left,
                        };
                    }
                    "w:pStyle" if in_ppr => { props.style_name = attr(&attrs, "w:val").to_string(); }
                    "w:ilvl"   if in_ppr => { props.list_level = attr(&attrs, "w:val").parse().unwrap_or(0); }
                    "w:pageBreakBefore" if in_ppr => { props.page_break = true; }
                    // Run props
                    "w:b"  if in_rpr => { run_p.bold         = true; }
                    "w:i"  if in_rpr => { run_p.italic       = true; }
                    "w:u"  if in_rpr => { run_p.underline    = attr(&attrs,"w:val") != "none"; }
                    "w:strike"|"w:dstrike" if in_rpr => { run_p.strikethrough = true; }
                    "w:sz"    if in_rpr => { run_p.font_size_hpt = attr(&attrs,"w:val").parse().ok(); }
                    "w:color" if in_rpr => {
                        let v = attr(&attrs,"w:val");
                        if v != "auto" { run_p.color = u32::from_str_radix(v,16).ok(); }
                    }
                    "w:rFonts" if in_rpr => {
                        let n = attr(&attrs,"w:ascii");
                        if !n.is_empty() { run_p.font_name = Some(n.to_string()); }
                    }
                    // Line break
                    "w:br" if in_r => {
                        if attr(&attrs,"w:type") == "page" {
                            if !run_text.is_empty() {
                                runs.push(Run { text: run_text.clone(), props: run_p.clone() });
                                run_text.clear();
                            }
                            runs.push(Run { text: "\x0C".to_string(), props: RunProps::default() });
                        } else { run_text.push('\n'); }
                    }
                    _ => {}
                }
                if self_closing {
                    // handle self-closing elements that need post-processing
                    if name == "w:r" && in_r && !run_text.is_empty() {
                        runs.push(Run { text: run_text.clone(), props: run_p.clone() });
                        run_text.clear(); in_r = false;
                        run_p = RunProps::default();
                    }
                }
            }
            Event::Text(t) => { if in_r { run_text.push_str(&decode_entities(t)); } }
            Event::End { name } => {
                match name {
                    "w:pPr" => { in_ppr = false; }
                    "w:rPr" => { in_rpr = false; }
                    "w:r"   => {
                        if !run_text.is_empty() {
                            runs.push(Run { text: run_text.clone(), props: run_p.clone() });
                            run_text.clear();
                        }
                        in_r = false;
                        run_p = if in_link { RunProps { underline: true, ..RunProps::default() } } else { RunProps::default() };
                    }
                    "w:hyperlink" => { in_link = false; hyperlink_url = None; run_p = RunProps::default(); }
                    "w:p" => break,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    let _ = hyperlink_url;
    Ok(Paragraph { runs, props })
}

fn parse_table(p: &mut XmlParser<'_>, rels: &HashMap<String, String>) -> Result<Table, DocError> {
    let mut rows = Vec::new();
    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name: "w:tr", .. } => rows.push(parse_row(p, rels)?),
            Event::End   { name: "w:tbl" }    => break,
            _ => {}
        }
    }
    Ok(Table { rows })
}

fn parse_row(p: &mut XmlParser<'_>, rels: &HashMap<String, String>) -> Result<Row, DocError> {
    let mut cells = Vec::new();
    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name: "w:tc", attrs, .. } => {
                let col_span: u32 = attr(&attrs,"w:gridSpan").parse().unwrap_or(1);
                let mut blocks = Vec::new();
                while let Ok(Some(e)) = p.next() {
                    match e {
                        Event::Start { name: "w:p", .. } => { blocks.push(Block::Paragraph(parse_para(p, rels)?)); }
                        Event::End { name: "w:tc" } => break,
                        _ => {}
                    }
                }
                cells.push(Cell { blocks, col_span });
            }
            Event::End { name: "w:tr" } => break,
            _ => {}
        }
    }
    Ok(Row { cells })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn not_docx() { assert!(read_docx(b"not a zip").is_err()); }
    #[test] fn plain_text_paragraph() {
        let p = Paragraph {
            runs: vec![
                Run { text: "Hello ".to_string(), props: RunProps::default() },
                Run { text: "World".to_string(),  props: RunProps { bold: true, ..Default::default() } },
            ],
            props: ParaProps::default(),
        };
        assert_eq!(p.plain_text(), "Hello World");
    }
    #[test] fn word_count() {
        let doc = Document {
            blocks: vec![Block::Paragraph(Paragraph {
                runs: vec![Run { text: "one two three".to_string(), props: RunProps::default() }],
                props: ParaProps::default(),
            })],
            title: String::new(), author: String::new(),
        };
        assert_eq!(doc.word_count(), 3);
    }
}
