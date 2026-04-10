//! High-level PDF document API.

use valka_compress::inflate;
use super::object::Object;
use super::xref::{Xref, XrefEntry};

#[derive(Debug)]
pub enum PdfError {
    NotPdf, XrefError(&'static str), MissingObject(u32),
    Malformed(&'static str), Unsupported(&'static str),
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotPdf           => write!(f, "not a PDF file"),
            Self::XrefError(s)     => write!(f, "xref error: {s}"),
            Self::MissingObject(n) => write!(f, "missing object {n}"),
            Self::Malformed(s)     => write!(f, "malformed PDF: {s}"),
            Self::Unsupported(s)   => write!(f, "unsupported: {s}"),
        }
    }
}
impl std::error::Error for PdfError {}

#[derive(Debug, Clone)]
pub struct PdfPage {
    pub obj_num:    u32,
    pub media_box:  [f64; 4],
    pub crop_box:   Option<[f64; 4]>,
    pub rotation:   i32,
}

impl PdfPage {
    pub fn width(&self)  -> f64 { let w=self.media_box[2]-self.media_box[0]; let h=self.media_box[3]-self.media_box[1]; if self.rotation==90||self.rotation==270{h}else{w} }
    pub fn height(&self) -> f64 { let w=self.media_box[2]-self.media_box[0]; let h=self.media_box[3]-self.media_box[1]; if self.rotation==90||self.rotation==270{w}else{h} }
}

pub struct PdfDocument<'a> {
    data:  &'a [u8],
    xref:  Xref,
    pub pages: Vec<PdfPage>,
    pub version: String,
}

impl<'a> PdfDocument<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, PdfError> {
        if data.len() < 5 || !data.starts_with(b"%PDF-") { return Err(PdfError::NotPdf); }
        let version = std::str::from_utf8(&data[5..data.len().min(10)])
            .unwrap_or("?")
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .next().unwrap_or("?")
            .to_string();
        let xref = Xref::parse(data).map_err(PdfError::XrefError)?;
        let mut doc = PdfDocument { data, xref, pages: Vec::new(), version };
        doc.load_pages()?;
        Ok(doc)
    }

    pub fn page_count(&self) -> usize { self.pages.len() }
    pub fn page(&self, i: usize) -> Option<&PdfPage> { self.pages.get(i) }

    /// Return the decoded content stream bytes for page `index`.
    pub fn page_content(&self, index: usize) -> Result<Vec<u8>, PdfError> {
        let page = self.pages.get(index).ok_or(PdfError::MissingObject(index as u32))?;
        let page_obj = self.resolve(page.obj_num)?;
        let dict = page_obj.as_dict().ok_or(PdfError::Malformed("page not dict"))?;
        match dict.get(b"Contents") {
            Some(Object::Ref { num, .. }) => {
                let s = self.resolve(*num)?;
                self.decode_stream(&s)
            }
            Some(Object::Array(refs)) => {
                let mut out = Vec::new();
                for r in refs {
                    if let Some((num,_)) = r.as_ref() {
                        let s = self.resolve(num)?;
                        out.extend(self.decode_stream(&s)?);
                        out.push(b' ');
                    }
                }
                Ok(out)
            }
            None => Ok(Vec::new()),
            _ => Err(PdfError::Malformed("bad Contents")),
        }
    }

    pub fn resolve(&self, num: u32) -> Result<Object, PdfError> {
        let entry = self.xref.get(num).ok_or(PdfError::MissingObject(num))?;
        match entry {
            XrefEntry::InUse { offset, .. } => {
                // Skip "num gen obj" header.
                let mut lex = super::lexer::Lexer::at(self.data, offset as usize)
                    .map_err(|_| PdfError::MissingObject(num))?;
                // Consume num, gen, obj
                for _ in 0..3 { let _ = lex.next(); }
                super::object::parse_value(&mut lex, self.data)
                    .map_err(|_| PdfError::MissingObject(num))
            }
            XrefEntry::Free { .. } => Err(PdfError::MissingObject(num)),
            XrefEntry::Compressed { .. } => Err(PdfError::Unsupported("compressed objects")),
        }
    }

    fn decode_stream(&self, obj: &Object) -> Result<Vec<u8>, PdfError> {
        if let Object::Stream { dict, offset, length } = obj {
            let end = offset + length;
            if end > self.data.len() { return Err(PdfError::Malformed("stream beyond EOF")); }
            let raw = &self.data[*offset..end];
            match dict.get(b"Filter").and_then(|f| f.as_name()) {
                Some(b"FlateDecode") => inflate(raw).map_err(|_| PdfError::Malformed("inflate failed")),
                Some(b"ASCIIHexDecode") => Ok(ascii_hex_decode(raw)),
                None => Ok(raw.to_vec()),
                _ => Ok(raw.to_vec()),
            }
        } else {
            Err(PdfError::Malformed("expected stream"))
        }
    }

    fn load_pages(&mut self) -> Result<(), PdfError> {
        let root_ref = self.xref.trailer.get(b"Root")
            .and_then(|r| r.as_ref())
            .ok_or(PdfError::Malformed("no Root"))?;
        let catalog = self.resolve(root_ref.0)?;
        let pages_ref = catalog.as_dict()
            .and_then(|d| d.get(b"Pages"))
            .and_then(|r| r.as_ref())
            .ok_or(PdfError::Malformed("no Pages"))?;
        let default_box = [0.0, 0.0, 612.0, 792.0];
        let mut pages = Vec::new();
        self.collect_pages(pages_ref.0, &default_box, 0, &mut pages)?;
        self.pages = pages;
        Ok(())
    }

    fn collect_pages(&self, num: u32, inherited: &[f64;4], depth: usize, pages: &mut Vec<PdfPage>) -> Result<(), PdfError> {
        if depth > 64 { return Err(PdfError::Malformed("page tree too deep")); }
        let node = self.resolve(num)?;
        let dict = node.as_dict().ok_or(PdfError::Malformed("page node not dict"))?;
        let kind = dict.get(b"Type").and_then(|t| t.as_name());

        let media_box = dict.get(b"MediaBox").and_then(|b| b.as_array())
            .and_then(|a| if a.len()>=4 { Some([a[0].as_f64()?,a[1].as_f64()?,a[2].as_f64()?,a[3].as_f64()?]) } else { None })
            .unwrap_or(*inherited);
        let crop_box = dict.get(b"CropBox").and_then(|b| b.as_array())
            .and_then(|a| if a.len()>=4 { Some([a[0].as_f64()?,a[1].as_f64()?,a[2].as_f64()?,a[3].as_f64()?]) } else { None });
        let rotation = dict.get(b"Rotate").and_then(|r| r.as_i64()).unwrap_or(0) as i32;

        if kind == Some(b"Pages") {
            let kids = dict.get(b"Kids").and_then(|k| k.as_array())
                .ok_or(PdfError::Malformed("no Kids"))?.clone();
            for kid in &kids {
                if let Some((knum,_)) = kid.as_ref() {
                    self.collect_pages(knum, &media_box, depth+1, pages)?;
                }
            }
        } else {
            pages.push(PdfPage { obj_num: num, media_box, crop_box, rotation });
        }
        Ok(())
    }
}

fn ascii_hex_decode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new(); let mut hi: Option<u8> = None;
    for &b in data {
        if b == b'>' { break; }
        let v = match b {
            b'0'..=b'9' => b - b'0', b'a'..=b'f' => b-b'a'+10, b'A'..=b'F' => b-b'A'+10,
            _ => continue,
        };
        match hi { None => hi = Some(v), Some(h) => { out.push((h<<4)|v); hi = None; } }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn not_pdf() { assert!(matches!(PdfDocument::open(b"not pdf"), Err(PdfError::NotPdf))); }
    #[test] fn page_dims() {
        let p = PdfPage { obj_num: 1, media_box: [0.0,0.0,612.0,792.0], crop_box: None, rotation: 0 };
        assert!((p.width()-612.0).abs()<0.01);
        assert!((p.height()-792.0).abs()<0.01);
    }
    #[test] fn page_rotated() {
        let p = PdfPage { obj_num: 1, media_box: [0.0,0.0,612.0,792.0], crop_box: None, rotation: 90 };
        assert!((p.width()-792.0).abs()<0.01);
    }
}
