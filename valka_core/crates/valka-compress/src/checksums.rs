//! CRC-32 and Adler-32 checksums.

const ADLER_MOD: u32 = 65521;

pub fn adler32(data: &[u8]) -> u32 {
    let mut s1: u32 = 1; let mut s2: u32 = 0;
    for chunk in data.chunks(5552) {
        for &b in chunk { s1 = s1.wrapping_add(b as u32); s2 = s2.wrapping_add(s1); }
        s1 %= ADLER_MOD; s2 %= ADLER_MOD;
    }
    (s2 << 16) | s1
}
pub fn adler32_verify(data: &[u8], expected: u32) -> bool { adler32(data) == expected }

const fn build_crc_table() -> [u32; 256] {
    let mut t = [0u32; 256]; let mut i = 0;
    while i < 256 {
        let mut c = i as u32; let mut k = 0;
        while k < 8 { if c & 1 != 0 { c = 0xEDB88320 ^ (c >> 1); } else { c >>= 1; } k += 1; }
        t[i] = c; i += 1;
    }
    t
}
static CRC_TABLE: [u32; 256] = build_crc_table();

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data { crc = CRC_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8); }
    crc ^ 0xFFFF_FFFF
}
#[allow(dead_code)]
pub fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    let mut c = crc ^ 0xFFFF_FFFF;
    for &b in data { c = CRC_TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8); }
    c ^ 0xFFFF_FFFF
}
pub fn crc32_verify(data: &[u8], expected: u32) -> bool { crc32(data) == expected }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn adler_empty() { assert_eq!(adler32(&[]), 1); }
    #[test] fn adler_wikipedia() { assert_eq!(adler32(b"Wikipedia"), 0x11E60398); }
    #[test] fn crc_empty() { assert_eq!(crc32(&[]), 0); }
    #[test] fn crc_known() { assert_eq!(crc32(b"123456789"), 0xCBF43926); }
    #[test] fn crc_incremental() {
        let data = b"valka engine";
        assert_eq!(crc32_update(crc32(&data[..6]), &data[6..]), crc32(data));
    }
}
