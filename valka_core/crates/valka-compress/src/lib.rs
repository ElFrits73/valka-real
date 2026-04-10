//! valka-compress — Deflate/Inflate, checksums, LZW, RLE. Zero dependencies.

mod deflate;
mod checksums;
mod lzw;

pub use deflate::{inflate, InflateError};
pub use checksums::{crc32, adler32, crc32_verify, adler32_verify};
pub use lzw::{lzw_decode, LzwError};

/// PackBits RLE decode (TIFF / PDF streams).
pub fn rle_decode(input: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::with_capacity(input.len() * 2);
    let mut i = 0;
    while i < input.len() {
        let n = input[i] as i8; i += 1;
        if n >= 0 {
            let count = n as usize + 1;
            if i + count > input.len() { return Err("rle: truncated"); }
            out.extend_from_slice(&input[i..i+count]); i += count;
        } else if n != -128 {
            let count = (-n) as usize + 1;
            if i >= input.len() { return Err("rle: missing byte"); }
            let b = input[i]; i += 1;
            for _ in 0..count { out.push(b); }
        }
    }
    Ok(out)
}
