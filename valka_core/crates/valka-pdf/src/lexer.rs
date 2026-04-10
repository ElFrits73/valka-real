//! PDF tokenizer — ISO 32000-2 §7.2

use valka_io::BufReader;

#[derive(Debug, PartialEq, Clone)]
pub enum Token<'a> {
    Bool(bool), Integer(i64), Real(f64),
    LitString(Vec<u8>), HexString(Vec<u8>),
    Name(Vec<u8>),
    ArrayStart, ArrayEnd, DictStart, DictEnd,
    Keyword(&'a str), Eof,
}

#[derive(Debug)] pub struct LexError(pub &'static str);

pub struct Lexer<'a> { pub r: BufReader<'a> }

impl<'a> Lexer<'a> {
    pub fn new(data: &'a [u8]) -> Self { Lexer { r: BufReader::new(data) } }
    pub fn at(data: &'a [u8], off: usize) -> Result<Self, LexError> {
        BufReader::at(data, off).map(|r| Lexer { r }).map_err(|_| LexError("seek"))
    }
    pub fn pos(&self) -> usize { self.r.pos() }

    pub fn next(&mut self) -> Result<Token<'_>, LexError> {
        self.skip_ws_comments();
        if self.r.is_eof() { return Ok(Token::Eof); }
        let b = self.r.peek_u8().unwrap();
        match b {
            b'(' => self.lit_string(),
            b'<' => self.angle(),
            b'[' => { self.r.skip(1).ok(); Ok(Token::ArrayStart) }
            b']' => { self.r.skip(1).ok(); Ok(Token::ArrayEnd) }
            b'/' => self.name(),
            b'+' | b'-' | b'.' | b'0'..=b'9' => self.number(),
            _ => self.keyword(),
        }
    }

    fn skip_ws_comments(&mut self) {
        loop {
            self.r.skip_whitespace();
            if self.r.is_eof() { break; }
            if self.r.peek_u8().unwrap_or(0) == b'%' {
                while !self.r.is_eof() {
                    let c = self.r.peek_u8().unwrap_or(b'\n');
                    self.r.skip(1).ok();
                    if c == b'\n' || c == b'\r' { break; }
                }
            } else { break; }
        }
    }

    fn lit_string(&mut self) -> Result<Token<'_>, LexError> {
        self.r.skip(1).ok();
        let mut out = Vec::new(); let mut depth = 1i32;
        while !self.r.is_eof() {
            let b = self.r.read_u8().map_err(|_| LexError("eof in string"))?;
            match b {
                b'(' => { depth += 1; out.push(b); }
                b')' => { depth -= 1; if depth == 0 { break; } out.push(b); }
                b'\\' => {
                    let e = self.r.read_u8().unwrap_or(b'\\');
                    match e {
                        b'n' => out.push(b'\n'), b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'), b'b' => out.push(8),
                        b'f' => out.push(12),    b'(' => out.push(b'('),
                        b')' => out.push(b')'),  b'\\' => out.push(b'\\'),
                        b'\n'|b'\r' => {}
                        b'0'..=b'7' => {
                            let mut oct = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.r.peek_u8() {
                                    Ok(c) if c >= b'0' && c <= b'7' => { self.r.skip(1).ok(); oct = oct*8+(c-b'0') as u32; }
                                    _ => break,
                                }
                            }
                            out.push((oct & 0xFF) as u8);
                        }
                        _ => { out.push(b'\\'); out.push(e); }
                    }
                }
                _ => out.push(b),
            }
        }
        Ok(Token::LitString(out))
    }

    fn angle(&mut self) -> Result<Token<'_>, LexError> {
        self.r.skip(1).ok();
        if self.r.peek_u8().unwrap_or(0) == b'<' { self.r.skip(1).ok(); return Ok(Token::DictStart); }
        let mut out = Vec::new(); let mut hi: Option<u8> = None;
        while !self.r.is_eof() {
            let b = self.r.read_u8().map_err(|_| LexError("eof in hex"))?;
            if b == b'>' { if let Some(h) = hi { out.push(h << 4); } break; }
            let v = hex(b).ok_or(LexError("bad hex"))?;
            match hi { None => hi = Some(v), Some(h) => { out.push((h<<4)|v); hi = None; } }
        }
        Ok(Token::HexString(out))
    }

    fn name(&mut self) -> Result<Token<'_>, LexError> {
        self.r.skip(1).ok();
        let mut n = Vec::new();
        while !self.r.is_eof() {
            let b = self.r.peek_u8().unwrap_or(0);
            if is_delim(b) || is_ws(b) { break; }
            self.r.skip(1).ok();
            if b == b'#' {
                let hi = self.r.read_u8().unwrap_or(0);
                let lo = self.r.read_u8().unwrap_or(0);
                n.push((hex(hi).unwrap_or(0)<<4)|hex(lo).unwrap_or(0));
            } else { n.push(b); }
        }
        Ok(Token::Name(n))
    }

    fn number(&mut self) -> Result<Token<'_>, LexError> {
        let start = self.r.pos(); let mut real = false;
        if matches!(self.r.peek_u8().unwrap_or(0), b'+'|b'-') { self.r.skip(1).ok(); }
        while !self.r.is_eof() {
            let b = self.r.peek_u8().unwrap_or(0);
            if b == b'.' && !real { real = true; self.r.skip(1).ok(); }
            else if b.is_ascii_digit() { self.r.skip(1).ok(); }
            else { break; }
        }
        let text = std::str::from_utf8(self.r.full().get(start..self.r.pos()).unwrap_or(b"0")).unwrap_or("0");
        if real { Ok(Token::Real(text.parse().unwrap_or(0.0))) }
        else    { Ok(Token::Integer(text.parse().unwrap_or(0))) }
    }

    fn keyword(&mut self) -> Result<Token<'_>, LexError> {
        let start = self.r.pos();
        while !self.r.is_eof() {
            let b = self.r.peek_u8().unwrap_or(0);
            if is_delim(b) || is_ws(b) { break; }
            self.r.skip(1).ok();
        }
        let w = std::str::from_utf8(self.r.full().get(start..self.r.pos()).unwrap_or(b"")).unwrap_or("");
        match w {
            "true"  => Ok(Token::Bool(true)),
            "false" => Ok(Token::Bool(false)),
            kw      => Ok(Token::Keyword(kw)),
        }
    }
}

fn is_ws(b: u8) -> bool { matches!(b, 0|9|10|12|13|32) }
fn is_delim(b: u8) -> bool { matches!(b, b'('|b')'|b'<'|b'>'|b'['|b']'|b'{'|b'}'|b'/'|b'%') }
fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b-b'0'),
        b'a'..=b'f' => Some(b-b'a'+10),
        b'A'..=b'F' => Some(b-b'A'+10),
        b' '|b'\t'|b'\r'|b'\n' => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tok(s: &[u8]) -> Token<'_> { Lexer::new(s).next().unwrap() }

    #[test] fn integer() { assert_eq!(tok(b"42"), Token::Integer(42)); }
    #[test] fn negative() { assert_eq!(tok(b"-7"), Token::Integer(-7)); }
    #[test] fn real()    { if let Token::Real(v) = tok(b"3.14") { assert!((v-3.14).abs()<1e-5); } else { panic!(); } }
    #[test] fn name()    { assert_eq!(tok(b"/Font"), Token::Name(b"Font".to_vec())); }
    #[test] fn lit_str() { assert_eq!(tok(b"(Hello)"), Token::LitString(b"Hello".to_vec())); }
    #[test] fn hex_str() { assert_eq!(tok(b"<48656C6C6F>"), Token::HexString(b"Hello".to_vec())); }
    #[test] fn dict()    { let mut l = Lexer::new(b"<< >>"); assert_eq!(l.next().unwrap(), Token::DictStart); assert_eq!(l.next().unwrap(), Token::DictEnd); }
    #[test] fn comment() { assert_eq!(tok(b"% hi\n42"), Token::Integer(42)); }
}
