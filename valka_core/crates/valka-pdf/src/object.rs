//! PDF object model — ISO 32000-2 §7.3
//!
//! FIX E0499: parse_array and parse_dict_or_stream extract the token
//! before calling token_to_obj, so no two mutable borrows of `lex` coexist.

use super::lexer::{Lexer, Token, LexError};

#[derive(Debug, Clone, PartialEq)]
pub enum Object {
    Null, Bool(bool), Integer(i64), Real(f64),
    Str(Vec<u8>), Name(Vec<u8>),
    Array(Vec<Object>), Dict(Dict),
    Ref { num: u32, gen: u16 },
    Stream { dict: Dict, offset: usize, length: usize },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dict(pub Vec<(Vec<u8>, Object)>);

impl Dict {
    pub fn get(&self, key: &[u8]) -> Option<&Object> {
        self.0.iter().find(|(k,_)| k.as_slice()==key).map(|(_,v)| v)
    }
    pub fn insert(&mut self, k: Vec<u8>, v: Object) {
        if let Some(e) = self.0.iter_mut().find(|(kk,_)| kk==&k) { e.1 = v; }
        else { self.0.push((k,v)); }
    }
}

impl Object {
    pub fn as_i64(&self)   -> Option<i64>          { match self { Self::Integer(n)=>Some(*n), Self::Real(r)=>Some(*r as i64), _=>None } }
    pub fn as_f64(&self)   -> Option<f64>          { match self { Self::Real(r)=>Some(*r), Self::Integer(n)=>Some(*n as f64), _=>None } }
    pub fn as_bool(&self)  -> Option<bool>         { if let Self::Bool(b)=self{Some(*b)}else{None} }
    pub fn as_name(&self)  -> Option<&[u8]>        { if let Self::Name(n)=self{Some(n)}else{None} }
    pub fn as_str(&self)   -> Option<&[u8]>        { if let Self::Str(s)=self{Some(s)}else{None} }
    pub fn as_array(&self) -> Option<&Vec<Object>> { if let Self::Array(a)=self{Some(a)}else{None} }
    pub fn as_dict(&self)  -> Option<&Dict>        { match self { Self::Dict(d)=>Some(d), Self::Stream{dict,..}=>Some(dict), _=>None } }
    pub fn as_ref(&self)   -> Option<(u32,u16)>    { if let Self::Ref{num,gen}=self{Some((*num,*gen))}else{None} }
}

pub fn parse_object(data: &[u8], offset: usize) -> Result<(Object, usize), LexError> {
    let mut lex = Lexer::at(data, offset)?;
    let obj = parse_value(&mut lex, data)?;
    Ok((obj, lex.pos()))
}

pub fn parse_value(lex: &mut Lexer<'_>, data: &[u8]) -> Result<Object, LexError> {
    let tok = lex.next()?;
    token_to_obj(tok, lex, data)
}

// Key fix: token is extracted first (owned), then lex is free for recursive calls.
fn token_to_obj(tok: Token<'_>, lex: &mut Lexer<'_>, data: &[u8]) -> Result<Object, LexError> {
    match tok {
        Token::Eof                                 => Ok(Object::Null),
        Token::Bool(b)                             => Ok(Object::Bool(b)),
        Token::Integer(n)                          => {
            // Peek ahead for indirect ref: `num gen R`
            let t1 = lex.next()?;
            if let Token::Integer(gen) = t1 {
                let t2 = lex.next()?;
                if let Token::Keyword("R") = t2 {
                    return Ok(Object::Ref { num: n as u32, gen: gen as u16 });
                }
            }
            // Not a ref — return just the integer (lookahead tokens are discarded).
            Ok(Object::Integer(n))
        }
        Token::Real(r)                             => Ok(Object::Real(r)),
        Token::LitString(s) | Token::HexString(s) => Ok(Object::Str(s)),
        Token::Name(n)                             => Ok(Object::Name(n)),
        Token::ArrayStart                          => parse_array(lex, data),
        Token::DictStart                           => parse_dict_or_stream(lex, data),
        Token::Keyword("null") | Token::Keyword(_) => Ok(Object::Null),
        _ => Ok(Object::Null),
    }
}

/// Parse `[ ... ]`.
/// FIX: call `lex.next()` to get an *owned* Token, then pass it to
/// `token_to_obj` — this ends the first borrow before the second begins.
fn parse_array(lex: &mut Lexer<'_>, data: &[u8]) -> Result<Object, LexError> {
    let mut arr = Vec::new();
    loop {
        let tok = lex.next()?;          // borrow ends here — tok is owned
        match tok {
            Token::ArrayEnd | Token::Eof => break,
            other => arr.push(token_to_obj(other, lex, data)?),  // fresh borrow OK
        }
    }
    Ok(Object::Array(arr))
}

/// Parse `<< ... >>` and optional `stream`.
fn parse_dict_or_stream(lex: &mut Lexer<'_>, data: &[u8]) -> Result<Object, LexError> {
    let mut dict = Dict::default();
    loop {
        let tok = lex.next()?;          // owned
        match tok {
            Token::DictEnd | Token::Eof => break,
            Token::Name(k) => {
                let v = parse_value(lex, data)?;  // fresh borrow OK
                dict.insert(k, v);
            }
            _ => return Err(LexError("dict key must be name")),
        }
    }
    // Check for `stream` keyword following the dict.
    let stream_start = lex.pos();
    let remaining    = &data[stream_start.min(data.len())..];
    let trim_off     = remaining.iter()
        .position(|&b| !matches!(b, b' '|b'\t'|b'\r'|b'\n'))
        .unwrap_or(remaining.len());
    if remaining[trim_off..].starts_with(b"stream") {
        let kw_start   = stream_start + trim_off;
        let after_kw   = kw_start + 6;
        let data_start = if data.get(after_kw) == Some(&b'\r') && data.get(after_kw+1) == Some(&b'\n') {
            after_kw + 2
        } else { after_kw + 1 };
        let length = dict.get(b"Length").and_then(|l| l.as_i64()).unwrap_or(0) as usize;
        return Ok(Object::Stream { dict, offset: data_start, length });
    }
    Ok(Object::Dict(dict))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn null()    { assert_eq!(parse_object(b"null",0).unwrap().0, Object::Null); }
    #[test] fn integer() { assert_eq!(parse_object(b"42",0).unwrap().0.as_i64(), Some(42)); }
    #[test] fn real()    { assert!((parse_object(b"3.14",0).unwrap().0.as_f64().unwrap()-3.14).abs()<1e-5); }
    #[test] fn name()    { assert_eq!(parse_object(b"/Font",0).unwrap().0.as_name(), Some(b"Font".as_ref())); }
    #[test] fn string()  { assert_eq!(parse_object(b"(Hello)",0).unwrap().0.as_str(), Some(b"Hello".as_ref())); }
    #[test] fn dict()    {
        let (o,_) = parse_object(b"<</Type /Page /Width 100>>",0).unwrap();
        let d = o.as_dict().unwrap();
        assert_eq!(d.get(b"Type").unwrap().as_name(), Some(b"Page".as_ref()));
        assert_eq!(d.get(b"Width").unwrap().as_i64(), Some(100));
    }
    #[test] fn array()   {
        let (o,_) = parse_object(b"[1 2 3]",0).unwrap();
        assert_eq!(o.as_array().unwrap().len(), 3);
    }
    #[test] fn nested()  {
        let (o,_) = parse_object(b"[[1 2][3 4]]",0).unwrap();
        assert_eq!(o.as_array().unwrap().len(), 2);
    }
}
