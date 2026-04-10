//! valka-io — I/O primitives. Zero external dependencies.
//! MmapFile: read-only memory-mapped file (Linux mmap syscall directly).
//! BufReader: cursor over &[u8] with typed binary read primitives.

use std::fmt;
use std::path::Path;

// ─── Error ────────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum IoError {
    Open(i32),
    Mmap(i32),
    UnexpectedEof { offset: usize, requested: usize, remaining: usize },
    InvalidData(&'static str),
    Overflow,
}

impl fmt::Display for IoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(e)         => write!(f, "open failed (errno={e})"),
            Self::Mmap(e)         => write!(f, "mmap failed (errno={e})"),
            Self::UnexpectedEof { offset, requested, remaining } =>
                write!(f, "EOF at {offset}: need {requested}, have {remaining}"),
            Self::InvalidData(m)  => write!(f, "invalid data: {m}"),
            Self::Overflow        => write!(f, "arithmetic overflow"),
        }
    }
}
impl std::error::Error for IoError {}

// ─── MmapFile ─────────────────────────────────────────────────────────────────

#[cfg(unix)]
mod unix_ffi {
    use std::ffi::c_void;
    pub const PROT_READ:  i32 = 0x01;
    pub const MAP_PRIVATE: i32 = 0x02;
    pub const MAP_FAILED: usize = usize::MAX;

    extern "C" {
        #[cfg(target_pointer_width = "64")]
        pub fn mmap(addr: *mut c_void, len: usize, prot: i32,
                    flags: i32, fd: i32, off: i64) -> *mut c_void;
        pub fn munmap(addr: *mut c_void, len: usize) -> i32;
    }
    pub fn errno() -> i32 {
        extern "C" { fn __errno_location() -> *mut i32; }
        unsafe { *__errno_location() }
    }
}

/// Read-only memory-mapped file — zero copy access to document bytes.
pub struct MmapFile {
    ptr: std::ptr::NonNull<u8>,
    len: usize,
}

unsafe impl Send for MmapFile {}
unsafe impl Sync for MmapFile {}

impl MmapFile {
    pub fn open(path: &Path) -> Result<Self, IoError> {
        use std::fs::File;
        use std::os::unix::io::AsRawFd;

        let file = File::open(path)
            .map_err(|e| IoError::Open(e.raw_os_error().unwrap_or(-1)))?;
        let len = file.metadata()
            .map_err(|e| IoError::Open(e.raw_os_error().unwrap_or(-1)))?.len() as usize;

        if len == 0 {
            return Ok(MmapFile { ptr: std::ptr::NonNull::dangling(), len: 0 });
        }

        use unix_ffi::*;
        let raw = unsafe {
            mmap(std::ptr::null_mut(), len, PROT_READ, MAP_PRIVATE, file.as_raw_fd(), 0)
        };
        if raw as usize == MAP_FAILED {
            return Err(IoError::Mmap(errno()));
        }
        Ok(MmapFile {
            ptr: std::ptr::NonNull::new(raw as *mut u8).unwrap(),
            len,
        })
    }

    #[inline] pub fn as_bytes(&self) -> &[u8] {
        if self.len == 0 { return &[]; }
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
    #[inline] pub fn len(&self) -> usize { self.len }
    #[inline] pub fn is_empty(&self) -> bool { self.len == 0 }
}

#[cfg(unix)]
impl Drop for MmapFile {
    fn drop(&mut self) {
        if self.len > 0 {
            unsafe { unix_ffi::munmap(self.ptr.as_ptr() as _, self.len); }
        }
    }
}

// ─── BufReader ────────────────────────────────────────────────────────────────

/// Cursor over `&[u8]` — typed binary read primitives, zero allocation.
/// Position does NOT advance on error.
pub struct BufReader<'a> { pub data: &'a [u8], pub pos: usize }

impl<'a> BufReader<'a> {
    #[inline] pub fn new(data: &'a [u8]) -> Self { BufReader { data, pos: 0 } }
    pub fn at(data: &'a [u8], offset: usize) -> Result<Self, IoError> {
        if offset > data.len() {
            return Err(IoError::UnexpectedEof { offset, requested: 0, remaining: data.len() });
        }
        Ok(BufReader { data, pos: offset })
    }

    #[inline] pub fn pos(&self)       -> usize { self.pos }
    #[inline] pub fn remaining(&self) -> usize { self.data.len().saturating_sub(self.pos) }
    #[inline] pub fn is_eof(&self)    -> bool  { self.pos >= self.data.len() }
    #[inline] pub fn full(&self)      -> &'a [u8] { self.data }

    pub fn seek(&mut self, off: usize) -> Result<(), IoError> {
        if off > self.data.len() {
            return Err(IoError::UnexpectedEof { offset: self.pos, requested: off, remaining: self.data.len() });
        }
        self.pos = off; Ok(())
    }
    pub fn seek_end(&mut self, back: usize) -> Result<(), IoError> {
        let t = self.data.len().checked_sub(back).ok_or(IoError::Overflow)?;
        self.seek(t)
    }
    pub fn skip(&mut self, n: usize) -> Result<(), IoError> {
        self.seek(self.pos.checked_add(n).ok_or(IoError::Overflow)?)
    }

    fn eof_err(&self, n: usize) -> IoError {
        IoError::UnexpectedEof { offset: self.pos, requested: n, remaining: self.remaining() }
    }

    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], IoError> {
        let end = self.pos.checked_add(n).ok_or(IoError::Overflow)?;
        if end > self.data.len() { return Err(self.eof_err(n)); }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    pub fn peek_bytes(&self, n: usize) -> Result<&'a [u8], IoError> {
        let end = self.pos.checked_add(n).ok_or(IoError::Overflow)?;
        if end > self.data.len() { return Err(IoError::UnexpectedEof { offset: self.pos, requested: n, remaining: self.remaining() }); }
        Ok(&self.data[self.pos..end])
    }
    pub fn slice_at(&self, off: usize, n: usize) -> Result<&'a [u8], IoError> {
        let end = off.checked_add(n).ok_or(IoError::Overflow)?;
        if end > self.data.len() { return Err(IoError::UnexpectedEof { offset: off, requested: n, remaining: self.data.len().saturating_sub(off) }); }
        Ok(&self.data[off..end])
    }

    pub fn read_u8(&mut self) -> Result<u8, IoError> {
        if self.pos >= self.data.len() { return Err(self.eof_err(1)); }
        let b = self.data[self.pos]; self.pos += 1; Ok(b)
    }
    pub fn peek_u8(&self) -> Result<u8, IoError> {
        if self.pos >= self.data.len() { return Err(IoError::UnexpectedEof { offset: self.pos, requested: 1, remaining: 0 }); }
        Ok(self.data[self.pos])
    }

    pub fn read_u16_le(&mut self) -> Result<u16, IoError> {
        let b = self.read_bytes(2)?; Ok(u16::from_le_bytes([b[0],b[1]]))
    }
    pub fn read_u32_le(&mut self) -> Result<u32, IoError> {
        let b = self.read_bytes(4)?; Ok(u32::from_le_bytes([b[0],b[1],b[2],b[3]]))
    }
    pub fn read_u64_le(&mut self) -> Result<u64, IoError> {
        let b = self.read_bytes(8)?; Ok(u64::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn read_u16_be(&mut self) -> Result<u16, IoError> {
        let b = self.read_bytes(2)?; Ok(u16::from_be_bytes([b[0],b[1]]))
    }
    pub fn read_u32_be(&mut self) -> Result<u32, IoError> {
        let b = self.read_bytes(4)?; Ok(u32::from_be_bytes([b[0],b[1],b[2],b[3]]))
    }
    pub fn read_u64_be(&mut self) -> Result<u64, IoError> {
        let b = self.read_bytes(8)?; Ok(u64::from_be_bytes(b.try_into().unwrap()))
    }
    pub fn read_i32_be(&mut self) -> Result<i32, IoError> { Ok(self.read_u32_be()? as i32) }
    pub fn read_f32_le(&mut self) -> Result<f32, IoError> { Ok(f32::from_bits(self.read_u32_le()?)) }

    pub fn skip_whitespace(&mut self) {
        while self.pos < self.data.len() && matches!(self.data[self.pos], b' '|b'\t'|b'\r'|b'\n'|0x0C) {
            self.pos += 1;
        }
    }
    pub fn read_until(&mut self, delim: u8) -> &'a [u8] {
        let s = self.pos;
        while self.pos < self.data.len() && self.data[self.pos] != delim { self.pos += 1; }
        let sl = &self.data[s..self.pos];
        if self.pos < self.data.len() { self.pos += 1; }
        sl
    }
    pub fn expect(&mut self, expected: &[u8]) -> Result<(), IoError> {
        if self.peek_bytes(expected.len())? != expected {
            return Err(IoError::InvalidData("magic mismatch"));
        }
        self.pos += expected.len(); Ok(())
    }
    pub fn read_utf8(&mut self, n: usize) -> Result<&'a str, IoError> {
        std::str::from_utf8(self.read_bytes(n)?)
            .map_err(|_| IoError::InvalidData("invalid UTF-8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn basic_reads() {
        let mut r = BufReader::new(&[0x34,0x12,0x78,0x56,0x34,0x12,0xAB]);
        assert_eq!(r.read_u16_le().unwrap(), 0x1234);
        assert_eq!(r.read_u32_le().unwrap(), 0x12345678);
        assert_eq!(r.read_u8().unwrap(), 0xAB);
        assert!(r.is_eof());
    }
    #[test] fn eof_no_advance() {
        let mut r = BufReader::new(&[1]);
        r.read_u8().unwrap();
        let before = r.pos();
        assert!(r.read_u32_le().is_err());
        assert_eq!(r.pos(), before);
    }
    #[test] fn expect_ok() {
        let mut r = BufReader::new(b"%PDF-1.7");
        r.expect(b"%PDF").unwrap();
        assert_eq!(r.pos(), 4);
    }
    #[test] fn skip_ws() {
        let mut r = BufReader::new(b"   token");
        r.skip_whitespace();
        assert_eq!(r.peek_u8().unwrap(), b't');
    }
}
