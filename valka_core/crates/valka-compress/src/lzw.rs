//! LZW decompressor (GIF/PDF variant, LSB-first).

#[derive(Debug)]
pub enum LzwError { TruncatedInput, InvalidCode, OutputLimit }

const MAX_OUT: usize = 256 * 1024 * 1024;

pub fn lzw_decode(input: &[u8], min_code_size: u8) -> Result<Vec<u8>, LzwError> {
    if !(2..=8).contains(&min_code_size) { return Err(LzwError::InvalidCode); }
    let clear = 1u16 << min_code_size;
    let eoi   = clear + 1;
    let mut code_sz = min_code_size as u32 + 1;
    let mut dict: Vec<(Option<u16>, u8)> = (0..clear).map(|i|(None,i as u8)).collect();
    dict.push((None,0)); dict.push((None,0));
    let mut out = Vec::new();
    let mut prev: Option<u16> = None;
    let mut buf: u32 = 0; let mut bits: u32 = 0; let mut pos = 0;

    macro_rules! rd { () => {{
        while bits < code_sz {
            if pos >= input.len() { return Err(LzwError::TruncatedInput); }
            buf |= (input[pos] as u32) << bits; bits += 8; pos += 1;
        }
        let c = (buf & ((1 << code_sz)-1)) as u16;
        buf >>= code_sz; bits -= code_sz; c
    }};}

    loop {
        let code = rd!();
        if code == clear {
            dict.truncate(eoi as usize + 1); code_sz = min_code_size as u32 + 1; prev = None; continue;
        }
        if code == eoi { break; }

        let s = if (code as usize) < dict.len() {
            decode_str(&dict, code)?
        } else if let Some(p) = prev {
            let mut s = decode_str(&dict, p)?; let f = s[0]; s.push(f); s
        } else { return Err(LzwError::InvalidCode); };

        if out.len() + s.len() > MAX_OUT { return Err(LzwError::OutputLimit); }
        out.extend_from_slice(&s);

        if let Some(p) = prev {
            if dict.len() < 4096 {
                dict.push((Some(p), s[0]));
                if dict.len() == (1 << code_sz) && code_sz < 12 { code_sz += 1; }
            }
        }
        prev = Some(code);
    }
    Ok(out)
}

fn decode_str(dict: &[(Option<u16>, u8)], mut c: u16) -> Result<Vec<u8>, LzwError> {
    let mut s = Vec::new();
    loop {
        if c as usize >= dict.len() { return Err(LzwError::InvalidCode); }
        let (p, b) = dict[c as usize]; s.push(b);
        match p { Some(n) => c = n, None => break }
        if s.len() > 4096 { return Err(LzwError::InvalidCode); }
    }
    s.reverse(); Ok(s)
}
