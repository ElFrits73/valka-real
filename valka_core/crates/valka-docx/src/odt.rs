//! ODT (OpenDocument Text) reader.

use super::zip::ZipArchive;
use super::xml::{XmlParser, Event, attr, decode_entities};
use super::*;

pub fn read_odt(data: &[u8]) -> Result<Document, super::docx::DocError> {
    let archive = ZipArchive::new(data).map_err(DocError::Zip)?;
    if archive.find("content.xml").is_none() { return Err(DocError::NotDocx); }

    let (title, author) = load_meta(&archive);
    let bytes  = archive.read_name("content.xml").map_err(DocError::Zip)?;
    let src    = std::str::from_utf8(&bytes).map_err(|_| DocError::Malformed("UTF-8"))?;
    let blocks = parse_odt_body(src)?;

    Ok(Document { blocks, title, author })
}

fn load_meta(archive: &ZipArchive<'_>) -> (String, String) {
    let bytes = match archive.read_name("meta.xml") { Ok(b)=>b, Err(_)=>return (String::new(),String::new()) };
    let src   = match std::str::from_utf8(&bytes) { Ok(s)=>s, Err(_)=>return (String::new(),String::new()) };
    let mut p = XmlParser::new(src);
    let mut title = String::new(); let mut author = String::new();
    let mut in_t = false; let mut in_a = false;
    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name, .. } => { in_t = name == "dc:title"; in_a = name == "dc:creator"; }
            Event::Text(t) => { if in_t { title = decode_entities(t); } if in_a { author = decode_entities(t); } }
            Event::End { .. } => { in_t = false; in_a = false; }
            _ => {}
        }
    }
    (title, author)
}

fn parse_odt_body(src: &str) -> Result<Vec<Block>, super::docx::DocError> {
    let mut p = XmlParser::new(src);
    let mut blocks = Vec::new();
    let mut in_body = false;

    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name, attrs, .. } => {
                if name == "office:text" { in_body = true; continue; }
                if in_body {
                    match name {
                        "text:p" | "text:h" => {
                            let style = attr(&attrs, "text:style-name");
                            blocks.push(Block::Paragraph(parse_odt_para(&mut p, style)?));
                        }
                        "table:table" => blocks.push(Block::Table(parse_odt_table(&mut p)?)),
                        _ => {}
                    }
                }
            }
            Event::End { name } if name == "office:text" => break,
            _ => {}
        }
    }
    Ok(blocks)
}

fn parse_odt_para(p: &mut XmlParser<'_>, style: &str) -> Result<Paragraph, super::docx::DocError> {
    let mut runs = Vec::new();
    let mut props = ParaProps::default();
    props.style_name = style.to_string();
    props.alignment = if style.contains("Center") { Alignment::Center }
                      else if style.contains("Right") { Alignment::Right }
                      else if style.contains("Justify") { Alignment::Justify }
                      else { Alignment::Left };

    let mut cur_text = String::new();
    let mut cur_props = RunProps::default();

    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name, attrs, .. } => {
                match name {
                    "text:span" => {
                        if !cur_text.is_empty() {
                            runs.push(Run { text: cur_text.clone(), props: cur_props.clone() });
                            cur_text.clear();
                        }
                    }
                    "text:s"         => { let n: usize = attr(&attrs,"text:c").parse().unwrap_or(1); for _ in 0..n { cur_text.push(' '); } }
                    "text:tab"       => { cur_text.push('\t'); }
                    "text:line-break"=> { cur_text.push('\n'); }
                    _ => {}
                }
            }
            Event::Text(t) => { cur_text.push_str(&decode_entities(t)); }
            Event::End { name } => {
                match name {
                    "text:span" => {
                        if !cur_text.is_empty() {
                            runs.push(Run { text: cur_text.clone(), props: cur_props.clone() });
                            cur_text.clear(); cur_props = RunProps::default();
                        }
                    }
                    "text:p" | "text:h" => {
                        if !cur_text.is_empty() { runs.push(Run { text: cur_text, props: cur_props }); }
                        break;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(Paragraph { runs, props })
}

fn parse_odt_table(p: &mut XmlParser<'_>) -> Result<Table, super::docx::DocError> {
    let mut rows = Vec::new();
    while let Ok(Some(ev)) = p.next() {
        match ev {
            Event::Start { name: "table:table-row", .. } => {
                let mut cells = Vec::new();
                while let Ok(Some(ce)) = p.next() {
                    match ce {
                        Event::Start { name: "table:table-cell", attrs, .. } => {
                            let col_span: u32 = attr(&attrs,"table:number-columns-spanned").parse().unwrap_or(1);
                            let mut blocks = Vec::new();
                            while let Ok(Some(pe)) = p.next() {
                                match pe {
                                    Event::Start { name: "text:p", attrs: a, .. } => {
                                        let style = attr(&a, "text:style-name");
                                        blocks.push(Block::Paragraph(parse_odt_para(p, style)?));
                                    }
                                    Event::End { name: "table:table-cell" } => break,
                                    _ => {}
                                }
                            }
                            cells.push(Cell { blocks, col_span });
                        }
                        Event::End { name: "table:table-row" } => break,
                        _ => {}
                    }
                }
                rows.push(Row { cells });
            }
            Event::End { name: "table:table" } => break,
            _ => {}
        }
    }
    Ok(Table { rows })
}
