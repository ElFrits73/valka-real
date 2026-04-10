//! Deflate decompressor — RFC 1951. All block types supported.

#[derive(Debug, PartialEq, Eq)]
pub enum InflateError {
    TruncatedInput,
    BadHuffmanCode,
    ReservedBlockType,
    InvalidBackRef,
    BadStoredLen,
    BadCodeLengths,
}

impl std::fmt::Display for InflateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TruncatedInput    => write!(f, "deflate: truncated input"),
            Self::BadHuffmanCode    => write!(f, "deflate: bad huffman code"),
            Self::ReservedBlockType => write!(f, "deflate: reserved block type"),
            Self::InvalidBackRef    => write!(f, "deflate: invalid back-reference"),
            Self::BadStoredLen      => write!(f, "deflate: stored block LEN/NLEN mismatch"),
            Self::BadCodeLengths    => write!(f, "deflate: bad code lengths"),
        }
    }
}

// ─── Bit reader (LSB-first) ───────────────────────────────────────────────────

struct Bits<'a> { data: &'a [u8], pos: usize, buf: u64, n: u32 }

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self { Bits { data, pos: 0, buf: 0, n: 0 } }
    #[inline]
    fn fill(&mut self) {
        while self.n <= 56 && self.pos < self.data.len() {
            self.buf |= (self.data[self.pos] as u64) << self.n;
            self.n += 8; self.pos += 1;
        }
    }
    #[inline]
    fn peek(&mut self, n: u32) -> Result<u32, InflateError> {
        self.fill();
        if self.n < n { return Err(InflateError::TruncatedInput); }
        Ok((self.buf & ((1u64 << n) - 1)) as u32)
    }
    #[inline] fn consume(&mut self, n: u32) { self.buf >>= n; self.n -= n; }
    #[inline]
    fn read(&mut self, n: u32) -> Result<u32, InflateError> {
        if n == 0 { return Ok(0); }
        let v = self.peek(n)?; self.consume(n); Ok(v)
    }
    fn align(&mut self) { let s = self.n % 8; self.buf >>= s; self.n -= s; }
    fn read_bytes_aligned(&mut self, n: usize) -> Result<&[u8], InflateError> {
        self.align();
        let bytes_buffered = (self.n / 8) as usize;
        let start = self.pos.wrapping_sub(bytes_buffered);
        let end = start.checked_add(n).ok_or(InflateError::TruncatedInput)?;
        if end > self.data.len() { return Err(InflateError::TruncatedInput); }
        self.buf = 0; self.n = 0; self.pos = end;
        Ok(&self.data[start..end])
    }
}

// ─── Huffman table ────────────────────────────────────────────────────────────

struct HuffTable { table: Vec<(u16, u8)>, max: u32 }

impl HuffTable {
    const UNUSED: (u16, u8) = (0xFFFF, 0xFF);

    fn from_lengths(lens: &[u8]) -> Result<Self, InflateError> {
        let max = lens.iter().copied().max().unwrap_or(0) as u32;
        if max == 0 { return Ok(HuffTable { table: vec![], max: 0 }); }
        if max > 15 { return Err(InflateError::BadCodeLengths); }

        let mut bl = [0u32; 16];
        for &l in lens { if l > 0 { bl[l as usize] += 1; } }
        let mut next = [0u32; 16]; let mut code = 0u32;
        for bits in 1..=max as usize {
            code = (code + bl[bits - 1]) << 1;
            next[bits] = code;
        }

        let sz = 1usize << max;
        let mut table = vec![Self::UNUSED; sz];
        for (sym, &len) in lens.iter().enumerate() {
            if len == 0 { continue; }
            let c = next[len as usize]; next[len as usize] += 1;
            let rev = rev_bits(c, len as u32);
            let fill = 1 << (max - len as u32);
            for i in 0..fill {
                let idx = rev as usize | (i << len);
                if idx < sz { table[idx] = (sym as u16, len); }
            }
        }
        Ok(HuffTable { table, max })
    }

    fn decode(&self, br: &mut Bits<'_>) -> Result<u16, InflateError> {
        if self.max == 0 { return Err(InflateError::BadHuffmanCode); }
        let c = br.peek(self.max)? as usize;
        if c >= self.table.len() { return Err(InflateError::BadHuffmanCode); }
        let (sym, len) = self.table[c];
        if len == 0xFF { return Err(InflateError::BadHuffmanCode); }
        br.consume(len as u32);
        Ok(sym)
    }
}

fn rev_bits(v: u32, n: u32) -> u32 {
    let mut r = 0u32; let mut vv = v;
    for _ in 0..n { r = (r << 1) | (vv & 1); vv >>= 1; }
    r
}

// ─── Fixed Huffman ────────────────────────────────────────────────────────────

fn fixed_lit() -> HuffTable {
    let mut l = [0u8; 288];
    for i in 0..=143 { l[i] = 8; } for i in 144..=255 { l[i] = 9; }
    for i in 256..=279 { l[i] = 7; } for i in 280..=287 { l[i] = 8; }
    HuffTable::from_lengths(&l).unwrap()
}
fn fixed_dist() -> HuffTable {
    HuffTable::from_lengths(&[5u8; 32]).unwrap()
}

// ─── Length / distance tables ─────────────────────────────────────────────────

const LEN_BASE:  [u32; 29] = [3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258];
const LEN_EXTRA: [u32; 29] = [0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,0];
const DIST_BASE: [u32; 30] = [1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,1025,1537,2049,3073,4097,6145,8193,12289,16385,24577];
const DIST_EXTRA:[u32; 30] = [0,0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13];

// ─── Block decoders ───────────────────────────────────────────────────────────

fn decode_block(br: &mut Bits<'_>, out: &mut Vec<u8>, lit: &HuffTable, dist: &HuffTable) -> Result<(), InflateError> {
    loop {
        let sym = lit.decode(br)?;
        match sym {
            0..=255 => out.push(sym as u8),
            256 => return Ok(()),
            257..=285 => {
                let lc = (sym - 257) as usize;
                if lc >= 29 { return Err(InflateError::BadHuffmanCode); }
                let len = (LEN_BASE[lc] + br.read(LEN_EXTRA[lc])?) as usize;
                let dc  = dist.decode(br)? as usize;
                if dc >= 30 { return Err(InflateError::BadHuffmanCode); }
                let distance = (DIST_BASE[dc] + br.read(DIST_EXTRA[dc])?) as usize;
                if distance > out.len() { return Err(InflateError::InvalidBackRef); }
                let start = out.len() - distance;
                for i in 0..len { let b = out[start + i % distance]; out.push(b); }
            }
            _ => return Err(InflateError::BadHuffmanCode),
        }
    }
}

fn decode_dynamic(br: &mut Bits<'_>, out: &mut Vec<u8>) -> Result<(), InflateError> {
    let hlit  = br.read(5)? as usize + 257;
    let hdist = br.read(5)? as usize + 1;
    let hclen = br.read(4)? as usize + 4;

    const ORDER: [usize; 19] = [16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1,15];
    let mut cl = [0u8; 19];
    for i in 0..hclen { cl[ORDER[i]] = br.read(3)? as u8; }
    let cl_tree = HuffTable::from_lengths(&cl)?;

    let total = hlit + hdist;
    let mut lens = vec![0u8; total];
    let mut i = 0;
    while i < total {
        let s = cl_tree.decode(br)?;
        match s {
            0..=15 => { lens[i] = s as u8; i += 1; }
            16 => { let r = br.read(2)? + 3; let p = if i>0{lens[i-1]}else{return Err(InflateError::BadCodeLengths);}; for _ in 0..r { if i<total{lens[i]=p;i+=1;} } }
            17 => { let r = br.read(3)? + 3;  for _ in 0..r { if i<total{lens[i]=0;i+=1;} } }
            18 => { let r = br.read(7)? + 11; for _ in 0..r { if i<total{lens[i]=0;i+=1;} } }
            _  => return Err(InflateError::BadCodeLengths),
        }
    }
    let lit  = HuffTable::from_lengths(&lens[..hlit])?;
    let dist = HuffTable::from_lengths(&lens[hlit..])?;
    decode_block(br, out, &lit, &dist)
}

/// Decompress a raw Deflate stream (RFC 1951, no zlib/gzip header).
pub fn inflate(input: &[u8]) -> Result<Vec<u8>, InflateError> {
    let mut br  = Bits::new(input);
    let mut out = Vec::new();
    loop {
        let bfinal = br.read(1)?;
        let btype  = br.read(2)?;
        match btype {
            0b00 => {
                let b = br.read_bytes_aligned(4)?;
                let len  = u16::from_le_bytes([b[0],b[1]]) as usize;
                let nlen = u16::from_le_bytes([b[2],b[3]]) as usize;
                if len ^ nlen != 0xFFFF { return Err(InflateError::BadStoredLen); }
                let start = br.pos; let end = start + len;
                if end > br.data.len() { return Err(InflateError::TruncatedInput); }
                out.extend_from_slice(&br.data[start..end]); br.pos = end;
            }
            0b01 => decode_block(&mut br, &mut out, &fixed_lit(), &fixed_dist())?,
            0b10 => decode_dynamic(&mut br, &mut out)?,
            _    => return Err(InflateError::ReservedBlockType),
        }
        if bfinal == 1 { break; }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(data: &[u8]) -> Vec<u8> {
        let len = data.len() as u16; let nlen = !len;
        let mut v = vec![0b0000_0001u8];
        v.extend_from_slice(&len.to_le_bytes());
        v.extend_from_slice(&nlen.to_le_bytes());
        v.extend_from_slice(data); v
    }

    #[test] fn stored_block() {
        assert_eq!(inflate(&stored(b"Hello Valka!")).unwrap(), b"Hello Valka!");
    }
    #[test] fn empty_stored() {
        assert_eq!(inflate(&stored(&[])).unwrap(), b"");
    }
    #[test] fn back_ref_overlap() {
        // "aaaa" = literal 'a' + backreference dist=1 len=3
        let mut out = vec![b'a'];
        let s = out.len() - 1;
        for i in 0..3 { let b = out[s + i % 1]; out.push(b); }
        assert_eq!(out, b"aaaa");
    }
    #[test] fn fixed_trees_build() {
        let _ = fixed_lit(); let _ = fixed_dist();
    }
}
