//! Minimal ZIP reader — PKZIP spec. Zero external dependencies.

use valka_compress::{inflate, crc32_verify};

const MAX_OUT:    usize = 512 * 1024 * 1024;
const MAX_RATIO:  u64   = 1000;
const MAX_ENTRIES:usize = 65_535;

#[derive(Debug)]
pub enum ZipError {
    NotZip, Truncated, BadCrc, PathTraversal, ZipBomb,
    UnsupportedCompression(u16), Utf8, TooManyEntries,
}

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name:        String,
    pub method:      u16,
    pub crc32:       u32,
    pub comp_size:   u32,
    pub uncomp_size: u32,
    pub lh_offset:   u32,
}

pub struct ZipArchive<'a> {
    data:    &'a [u8],
    entries: Vec<ZipEntry>,
}

impl<'a> ZipArchive<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, ZipError> {
        let entries = parse_cd(data)?;
        Ok(ZipArchive { data, entries })
    }
    pub fn entries(&self) -> &[ZipEntry] { &self.entries }
    pub fn find(&self, name: &str) -> Option<&ZipEntry> {
        self.entries.iter().find(|e| e.name == name)
    }
    // FIX E0700: prefix lifetime tied to 'a so closure captures only 'a
    pub fn find_prefix<'b>(&'b self, prefix: &'b str) -> impl Iterator<Item = &'b ZipEntry> + 'b {
        self.entries.iter().filter(move |e| e.name.starts_with(prefix))
    }
    pub fn read(&self, e: &ZipEntry) -> Result<Vec<u8>, ZipError> {
        check_path(&e.name)?;
        bomb_check(e.comp_size as u64, e.uncomp_size as u64)?;
        let data_off = lh_data_offset(self.data, e.lh_offset as usize)?;
        let end = data_off + e.comp_size as usize;
        if end > self.data.len() { return Err(ZipError::Truncated); }
        let compressed = &self.data[data_off..end];
        let out = match e.method {
            0 => compressed.to_vec(),
            8 => inflate(compressed).map_err(|_| ZipError::Truncated)?,
            m => return Err(ZipError::UnsupportedCompression(m)),
        };
        if out.len() != e.uncomp_size as usize { return Err(ZipError::BadCrc); }
        if !crc32_verify(&out, e.crc32) { return Err(ZipError::BadCrc); }
        Ok(out)
    }
    pub fn read_name(&self, name: &str) -> Result<Vec<u8>, ZipError> {
        let e = self.find(name).ok_or(ZipError::NotZip)?;
        self.read(e)
    }
}

fn rl(data: &[u8], off: usize) -> Result<u16, ZipError> {
    data.get(off..off+2).ok_or(ZipError::Truncated).map(|b| u16::from_le_bytes([b[0],b[1]]))
}
fn rl32(data: &[u8], off: usize) -> Result<u32, ZipError> {
    data.get(off..off+4).ok_or(ZipError::Truncated)
        .map(|b| u32::from_le_bytes([b[0],b[1],b[2],b[3]]))
}
fn find_eocd(data: &[u8]) -> Option<usize> {
    let min = data.len().saturating_sub(65535 + 22);
    for i in (min..=data.len().saturating_sub(22)).rev() {
        if data[i..].starts_with(&[0x50,0x4B,0x05,0x06]) { return Some(i); }
    }
    None
}
fn parse_cd(data: &[u8]) -> Result<Vec<ZipEntry>, ZipError> {
    if data.len() < 22 { return Err(ZipError::NotZip); }
    let eocd      = find_eocd(data).ok_or(ZipError::NotZip)?;
    let total     = rl(data, eocd+10)? as usize;
    if total > MAX_ENTRIES { return Err(ZipError::TooManyEntries); }
    let cd_size   = rl32(data, eocd+12)? as usize;
    let cd_offset = rl32(data, eocd+16)? as usize;
    if cd_offset + cd_size > data.len() { return Err(ZipError::Truncated); }
    let mut entries = Vec::with_capacity(total);
    let mut pos = cd_offset;
    for _ in 0..total {
        if pos + 46 > data.len() { return Err(ZipError::Truncated); }
        if !data[pos..].starts_with(&[0x50,0x4B,0x01,0x02]) { return Err(ZipError::NotZip); }
        let method      = rl(data, pos+10)?;
        let crc32       = rl32(data, pos+16)?;
        let comp_size   = rl32(data, pos+20)?;
        let uncomp_size = rl32(data, pos+24)?;
        let name_len    = rl(data, pos+28)? as usize;
        let extra_len   = rl(data, pos+30)? as usize;
        let comment_len = rl(data, pos+32)? as usize;
        let lh_offset   = rl32(data, pos+42)?;
        let name_end    = pos + 46 + name_len;
        if name_end > data.len() { return Err(ZipError::Truncated); }
        let name = std::str::from_utf8(&data[pos+46..name_end])
            .map_err(|_| ZipError::Utf8)?.to_string();
        check_path(&name)?;
        entries.push(ZipEntry { name, method, crc32, comp_size, uncomp_size, lh_offset });
        pos = pos + 46 + name_len + extra_len + comment_len;
    }
    Ok(entries)
}
fn lh_data_offset(data: &[u8], lh: usize) -> Result<usize, ZipError> {
    if lh + 30 > data.len() { return Err(ZipError::Truncated); }
    let nl = rl(data, lh+26)? as usize;
    let el = rl(data, lh+28)? as usize;
    Ok(lh + 30 + nl + el)
}
fn check_path(name: &str) -> Result<(), ZipError> {
    if name.starts_with('/') || name.starts_with('\\') { return Err(ZipError::PathTraversal); }
    for c in name.split('/') { if c == ".." { return Err(ZipError::PathTraversal); } }
    Ok(())
}
fn bomb_check(comp: u64, uncomp: u64) -> Result<(), ZipError> {
    if uncomp > MAX_OUT as u64 { return Err(ZipError::ZipBomb); }
    if comp > 0 && uncomp / comp > MAX_RATIO { return Err(ZipError::ZipBomb); }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn path_traversal() {
        assert!(check_path("../etc/passwd").is_err());
        assert!(check_path("/abs/path").is_err());
        assert!(check_path("a/b/c.xml").is_ok());
    }
}
