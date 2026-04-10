//! PDF content stream parser — graphics operators.

use super::lexer::{Lexer, Token};
use super::object::Object;

#[derive(Debug, Clone)]
pub struct GraphicsOp { pub operator: String, pub operands: Vec<Object> }

pub fn parse_content_stream(data: &[u8]) -> Vec<GraphicsOp> {
    let mut lex  = Lexer::new(data);
    let mut ops  = Vec::new();
    let mut args = Vec::new();
    loop {
        let tok = match lex.next() { Ok(t) => t, Err(_) => break };
        match tok {
            Token::Eof => break,
            Token::Keyword(kw) if is_op(kw) => {
                ops.push(GraphicsOp { operator: kw.to_string(), operands: std::mem::take(&mut args) });
            }
            Token::Keyword("BI") => skip_inline_image(&mut lex),
            t => if let Some(o) = tok_to_obj(t) { args.push(o); }
        }
    }
    ops
}

fn is_op(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b'*' || b == b'\'' || b == b'"')
}
fn tok_to_obj(t: Token<'_>) -> Option<Object> {
    match t {
        Token::Bool(b) => Some(Object::Bool(b)),
        Token::Integer(n) => Some(Object::Integer(n)),
        Token::Real(r) => Some(Object::Real(r)),
        Token::LitString(s) | Token::HexString(s) => Some(Object::Str(s)),
        Token::Name(n) => Some(Object::Name(n)),
        _ => None,
    }
}
fn skip_inline_image(lex: &mut Lexer<'_>) {
    loop { match lex.next() { Ok(Token::Keyword("EI")) | Ok(Token::Eof) | Err(_) => break, _ => {} } }
}

/// Text run extracted from a PDF page.
#[derive(Debug, Clone, Default)]
pub struct TextRun {
    pub text:      String,
    pub font_name: String,
    pub font_size: f64,
    pub x: f64, pub y: f64,
}

/// Extract text runs from parsed graphics operators.
pub fn extract_text_runs(ops: &[GraphicsOp]) -> Vec<TextRun> {
    let mut runs = Vec::new();
    let mut in_bt = false;
    let mut current = TextRun::default();

    for op in ops {
        match op.operator.as_str() {
            "BT" => { in_bt = true; current = TextRun::default(); }
            "ET" => {
                if in_bt && !current.text.is_empty() { runs.push(current.clone()); }
                in_bt = false;
            }
            "Tf" if in_bt => {
                current.font_name = op.operands.get(0)
                    .and_then(|o| o.as_name())
                    .map(|n| String::from_utf8_lossy(n).into_owned())
                    .unwrap_or_default();
                current.font_size = op.operands.get(1).and_then(|o| o.as_f64()).unwrap_or(12.0);
            }
            "Tm" if in_bt && op.operands.len() >= 6 => {
                current.x = op.operands[4].as_f64().unwrap_or(0.0);
                current.y = op.operands[5].as_f64().unwrap_or(0.0);
            }
            "Td" | "TD" if in_bt && op.operands.len() >= 2 => {
                current.x = op.operands[0].as_f64().unwrap_or(0.0);
                current.y = op.operands[1].as_f64().unwrap_or(0.0);
            }
            "Tj" | "'" if in_bt => {
                if let Some(s) = op.operands.get(0).and_then(|o| o.as_str()) {
                    let t = pdf_bytes_to_string(s);
                    if !t.is_empty() {
                        if current.text.is_empty() { current.text = t; }
                        else { current.text.push_str(&t); }
                    }
                }
            }
            "TJ" if in_bt => {
                if let Some(arr) = op.operands.get(0).and_then(|o| o.as_array()) {
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            current.text.push_str(&pdf_bytes_to_string(s));
                        }
                    }
                }
            }
            "\"" if in_bt && op.operands.len() >= 3 => {
                if let Some(s) = op.operands.get(2).and_then(|o| o.as_str()) {
                    current.text.push_str(&pdf_bytes_to_string(s));
                }
            }
            _ => {}
        }
    }
    runs
}

fn pdf_bytes_to_string(b: &[u8]) -> String {
    // Best-effort: try UTF-8, fall back to latin-1.
    if let Ok(s) = std::str::from_utf8(b) { return s.to_string(); }
    b.iter().map(|&c| c as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn parse_ops() {
        let ops = parse_content_stream(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        assert!(ops.iter().any(|o| o.operator == "BT"));
        assert!(ops.iter().any(|o| o.operator == "Tj"));
    }
    #[test] fn text_runs() {
        let ops = parse_content_stream(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let runs = extract_text_runs(&ops);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "Hello");
        assert_eq!(runs[0].font_size, 12.0);
    }
}
