//! Minimal pull XML parser — zero dependencies, zero-copy on the hot path.

#[derive(Debug, PartialEq)]
pub enum Event<'s> {
    Start { name: &'s str, attrs: Vec<(&'s str, &'s str)>, self_closing: bool },
    End   { name: &'s str },
    Text  (&'s str),
    CData (&'s str),
}

#[derive(Debug)]
pub struct XmlError(pub &'static str);

pub struct XmlParser<'s> { src: &'s str, pos: usize }

impl<'s> XmlParser<'s> {
    pub fn new(src: &'s str) -> Self { XmlParser { src, pos: 0 } }

    pub fn next(&mut self) -> Result<Option<Event<'s>>, XmlError> {
        self.skip_ws();
        if self.pos >= self.src.len() { return Ok(None); }
        if self.peek() == '<' { self.advance(1); self.parse_tag().map(Some) }
        else { self.parse_text().map(Some) }
    }

    fn rem(&self)        -> &'s str { &self.src[self.pos..] }
    fn peek(&self)       -> char   { self.src[self.pos..].chars().next().unwrap_or('\0') }
    fn advance(&mut self, n: usize){ self.pos += n; }
    fn advance_char(&mut self)     { if let Some(c) = self.rem().chars().next() { self.pos += c.len_utf8(); } }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.peek().is_ascii_whitespace() { self.advance_char(); }
    }
    fn skip_to(&mut self, needle: &str) -> bool {
        if let Some(i) = self.rem().find(needle) { self.pos += i + needle.len(); true }
        else { self.pos = self.src.len(); false }
    }

    fn parse_tag(&mut self) -> Result<Event<'s>, XmlError> {
        // End tag
        if self.peek() == '/' {
            self.advance(1);
            let name = self.parse_name()?;
            self.skip_to(">");
            return Ok(Event::End { name });
        }
        // Comment
        if self.rem().starts_with("!--") { self.skip_to("-->"); return self.next().map(|e| e.unwrap_or(Event::Text(""))); }
        // CDATA
        if self.rem().starts_with("![CDATA[") {
            self.advance(8);
            let s = self.pos;
            self.skip_to("]]>");
            let text = &self.src[s..self.pos.saturating_sub(3)];
            return Ok(Event::CData(text));
        }
        // DOCTYPE / PI — skip
        if self.rem().starts_with('!') || self.rem().starts_with('?') { self.skip_to(">"); return self.next().map(|e| e.unwrap_or(Event::Text(""))); }

        let name = self.parse_name()?;
        self.skip_ws();
        let mut attrs = Vec::new();
        loop {
            self.skip_ws();
            if self.pos >= self.src.len() { break; }
            let c = self.peek();
            if c == '>' { self.advance(1); return Ok(Event::Start { name, attrs, self_closing: false }); }
            if c == '/' { self.advance(1); self.skip_ws(); if self.peek()=='>'{self.advance(1);} return Ok(Event::Start { name, attrs, self_closing: true }); }
            let aname = self.parse_name()?;
            self.skip_ws();
            if self.peek() == '=' {
                self.advance(1); self.skip_ws();
                let q = self.peek();
                if q == '"' || q == '\'' {
                    self.advance_char();
                    let s = self.pos;
                    while self.pos < self.src.len() && self.peek() != q { self.advance_char(); }
                    let val = &self.src[s..self.pos];
                    self.advance_char();
                    attrs.push((aname, val));
                } else {
                    attrs.push((aname, ""));
                }
            } else {
                attrs.push((aname, ""));
            }
        }
        Ok(Event::Start { name, attrs, self_closing: false })
    }

    fn parse_name(&mut self) -> Result<&'s str, XmlError> {
        let s = self.pos;
        while self.pos < self.src.len() {
            let c = self.peek();
            if c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == ':' { self.advance_char(); }
            else { break; }
        }
        if self.pos == s { return Err(XmlError("expected name")); }
        Ok(&self.src[s..self.pos])
    }

    fn parse_text(&mut self) -> Result<Event<'s>, XmlError> {
        let s = self.pos;
        while self.pos < self.src.len() && self.peek() != '<' { self.advance_char(); }
        Ok(Event::Text(&self.src[s..self.pos]))
    }
}

pub fn attr<'a>(attrs: &[(&'a str, &'a str)], key: &str) -> &'a str {
    attrs.iter().find(|(k,_)| *k == key).map(|(_,v)| *v).unwrap_or("")
}

pub fn decode_entities(s: &str) -> String {
    s.replace("&amp;","&").replace("&lt;","<").replace("&gt;",">")
     .replace("&quot;","\"").replace("&apos;","'")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(s: &str) -> Vec<Event<'_>> {
        let mut p = XmlParser::new(s); let mut ev = Vec::new();
        while let Ok(Some(e)) = p.next() { ev.push(e); }
        ev
    }

    #[test] fn simple_element() {
        let ev = events("<root/>");
        assert!(matches!(&ev[0], Event::Start{name:"root",self_closing:true,..}));
    }
    #[test] fn start_end() {
        let ev = events("<p>hello</p>");
        assert!(matches!(&ev[0], Event::Start{name:"p",..}));
        assert!(matches!(&ev[1], Event::Text("hello")));
        assert!(matches!(&ev[2], Event::End{name:"p"}));
    }
    #[test] fn attrs() {
        let ev = events(r#"<node val="42" x='y'/>"#);
        if let Event::Start{attrs,..} = &ev[0] {
            assert_eq!(attr(attrs,"val"), "42");
            assert_eq!(attr(attrs,"x"),   "y");
        } else { panic!(); }
    }
    #[test] fn cdata() {
        let ev = events("<r><![CDATA[<b>raw</b>]]></r>");
        assert!(matches!(&ev[1], Event::CData("<b>raw</b>")));
    }
    #[test] fn entities() {
        assert_eq!(decode_entities("a &amp; b &lt; c"), "a & b < c");
    }
}
