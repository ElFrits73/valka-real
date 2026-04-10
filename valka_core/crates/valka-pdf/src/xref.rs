//! PDF cross-reference table parser — traditional + xref streams.

use super::object::{parse_object, Object};

#[derive(Debug, Clone, Copy)]
pub enum XrefEntry {
    Free { next: u32, gen: u16 },
    InUse { offset: u64, gen: u16 },
    Compressed { stream_num: u32, index: u32 },
}

pub struct Xref {
    pub entries: Vec<Option<XrefEntry>>,
    pub trailer: super::object::Dict,
}

impl Xref {
    pub fn parse(data: &[u8]) -> Result<Self, &'static str> {
        let startxref = find_startxref(data).ok_or("no startxref")?;
        let mut xref = Xref { entries: Vec::new(), trailer: Default::default() };
        let mut visited = std::collections::HashSet::new();
        xref.load(data, startxref, &mut visited)?;
        Ok(xref)
    }

    pub fn get(&self, num: u32) -> Option<XrefEntry> {
        self.entries.get(num as usize).and_then(|e| *e)
    }

    fn ensure(&mut self, n: usize) {
        if self.entries.len() < n { self.entries.resize(n, None); }
    }

    fn load(&mut self, data: &[u8], off: usize, visited: &mut std::collections::HashSet<usize>) -> Result<(), &'static str> {
        if !visited.insert(off) { return Ok(()); }
        if off >= data.len() { return Err("bad offset"); }
        if data[off..].starts_with(b"xref") {
            self.parse_traditional(data, off, visited)
        } else {
            self.parse_xref_stream(data, off, visited)
        }
    }

    fn parse_traditional(&mut self, data: &[u8], off: usize, visited: &mut std::collections::HashSet<usize>) -> Result<(), &'static str> {
        let sec = &data[off..];
        let mut pos = 4; // skip "xref"
        while pos < sec.len() && matches!(sec[pos], b' '|b'\t'|b'\r'|b'\n') { pos += 1; }

        while pos < sec.len() {
            if sec[pos..].starts_with(b"trailer") { pos += 7; break; }
            // Parse "first count\n"
            let s1 = pos;
            while pos < sec.len() && sec[pos] != b' ' { pos += 1; }
            let first: u32 = std::str::from_utf8(&sec[s1..pos]).unwrap_or("0").trim().parse().unwrap_or(0);
            pos += 1;
            let s2 = pos;
            while pos < sec.len() && !matches!(sec[pos], b'\r'|b'\n') { pos += 1; }
            let count: u32 = std::str::from_utf8(&sec[s2..pos]).unwrap_or("0").trim().parse().unwrap_or(0);
            while pos < sec.len() && matches!(sec[pos], b'\r'|b'\n') { pos += 1; }

            self.ensure((first + count) as usize);
            for i in 0..count {
                if pos + 20 > sec.len() { return Err("xref truncated"); }
                let line = &sec[pos..pos+20];
                let of: u64 = std::str::from_utf8(&line[..10]).unwrap_or("0").trim().parse().unwrap_or(0);
                let gen: u16 = std::str::from_utf8(&line[11..16]).unwrap_or("0").trim().parse().unwrap_or(0);
                let kind = line[17];
                self.entries[(first+i) as usize] = Some(if kind == b'f' {
                    XrefEntry::Free { next: of as u32, gen }
                } else {
                    XrefEntry::InUse { offset: of, gen }
                });
                pos += 20;
            }
        }
        while pos < sec.len() && matches!(sec[pos], b' '|b'\t'|b'\r'|b'\n') { pos += 1; }
        let abs = off + pos;
        if let Ok((Object::Dict(dict), _)) = parse_object(data, abs) {
            if let Some(prev) = dict.get(b"Prev").and_then(|p| p.as_i64()) {
                self.load(data, prev as usize, visited)?;
            }
            self.trailer = dict;
        }
        Ok(())
    }

    fn parse_xref_stream(&mut self, data: &[u8], off: usize, visited: &mut std::collections::HashSet<usize>) -> Result<(), &'static str> {
        use valka_compress::inflate;
        let (obj, _) = parse_object(data, off).map_err(|_| "bad xref stream")?;
        if let Object::Stream { dict, offset, length } = obj {
            let end = offset + length;
            if end > data.len() { return Err("stream truncated"); }
            let raw = &data[offset..end];
            let decoded = if dict.get(b"Filter").and_then(|f| f.as_name()) == Some(b"FlateDecode") {
                inflate(raw).map_err(|_| "inflate failed")?
            } else { raw.to_vec() };

            let w: Vec<usize> = dict.get(b"W").and_then(|a| a.as_array())
                .map(|a| a.iter().map(|n| n.as_i64().unwrap_or(0) as usize).collect())
                .unwrap_or_else(|| vec![1,4,2]);
            if w.len() < 3 { return Err("bad W"); }
            let (w0,w1,w2) = (w[0],w[1],w[2]); let row = w0+w1+w2;
            if row == 0 { return Err("zero row size"); }

            let index: Vec<u32> = dict.get(b"Index").and_then(|a| a.as_array())
                .map(|a| a.iter().map(|n| n.as_i64().unwrap_or(0) as u32).collect())
                .unwrap_or_else(|| { let sz = dict.get(b"Size").and_then(|s| s.as_i64()).unwrap_or(0) as u32; vec![0,sz] });

            let size = dict.get(b"Size").and_then(|s| s.as_i64()).unwrap_or(0) as usize;
            self.ensure(size);

            let mut pos = 0; let mut pi = 0;
            while pi + 1 < index.len() {
                let first = index[pi] as usize; let count = index[pi+1] as usize; pi += 2;
                for i in 0..count {
                    if pos + row > decoded.len() { break; }
                    let f0 = be_int(&decoded[pos..pos+w0], w0);
                    let f1 = be_int(&decoded[pos+w0..pos+w0+w1], w1);
                    let f2 = be_int(&decoded[pos+w0+w1..pos+row], w2);
                    pos += row;
                    let idx = first + i; if idx >= self.entries.len() { self.ensure(idx+1); }
                    self.entries[idx] = Some(match f0 {
                        0 => XrefEntry::Free { next: f1 as u32, gen: f2 as u16 },
                        1 => XrefEntry::InUse { offset: f1 as u64, gen: f2 as u16 },
                        2 => XrefEntry::Compressed { stream_num: f1 as u32, index: f2 as u32 },
                        _ => continue,
                    });
                }
            }
            if let Some(prev) = dict.get(b"Prev").and_then(|p| p.as_i64()) {
                self.load(data, prev as usize, visited)?;
            }
            self.trailer = dict;
        }
        Ok(())
    }
}

fn find_startxref(data: &[u8]) -> Option<usize> {
    let kw = b"startxref";
    let from = data.len().saturating_sub(1024);
    for i in (from..data.len().saturating_sub(kw.len())).rev() {
        if data[i..].starts_with(kw) {
            let rest = &data[i+kw.len()..];
            let s = rest.iter().position(|&b| b.is_ascii_digit()).map(|p| &rest[p..]).unwrap_or(rest);
            let e = s.iter().position(|&b| !b.is_ascii_digit()).unwrap_or(s.len());
            return std::str::from_utf8(&s[..e]).ok()?.parse().ok();
        }
    }
    None
}

fn be_int(b: &[u8], n: usize) -> u64 {
    let mut v = 0u64;
    for &byte in &b[..n.min(b.len())] { v = (v<<8) | byte as u64; }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn startxref_found() {
        assert_eq!(find_startxref(b"%PDF-1.7\nstartxref\n42\n%%EOF"), Some(42));
    }
    #[test] fn startxref_missing() {
        assert!(find_startxref(b"no xref here").is_none());
    }
}
