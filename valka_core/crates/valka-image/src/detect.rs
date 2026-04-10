//! Image format detection from magic bytes + dimension extraction.

use super::ImageError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat { Jpeg, Png, WebP, Gif, Bmp, Tiff, Ico }

impl std::fmt::Display for ImageFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Jpeg => write!(f, "JPEG"),
            Self::Png  => write!(f, "PNG"),
            Self::WebP => write!(f, "WebP"),
            Self::Gif  => write!(f, "GIF"),
            Self::Bmp  => write!(f, "BMP"),
            Self::Tiff => write!(f, "TIFF"),
            Self::Ico  => write!(f, "ICO"),
        }
    }
}

/// Detect image format from magic bytes.
pub fn detect_format(data: &[u8]) -> Option<ImageFormat> {
    if data.len() < 4 { return None; }
    match data {
        d if d.starts_with(&[0xFF, 0xD8])                                    => Some(ImageFormat::Jpeg),
        d if d.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) => Some(ImageFormat::Png),
        d if d.starts_with(b"RIFF") && d.get(8..12) == Some(b"WEBP")          => Some(ImageFormat::WebP),
        d if d.starts_with(b"GIF8")                                            => Some(ImageFormat::Gif),
        d if d.starts_with(&[0x42, 0x4D])                                      => Some(ImageFormat::Bmp),
        d if d.starts_with(&[0x49, 0x49, 0x2A, 0x00]) || d.starts_with(&[0x4D,0x4D,0x00,0x2A]) => Some(ImageFormat::Tiff),
        d if d.starts_with(&[0x00, 0x00, 0x01, 0x00])                         => Some(ImageFormat::Ico),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct ImageInfo {
    pub format:   ImageFormat,
    pub width:    u32,
    pub height:   u32,
    pub channels: u8,
    pub bit_depth: u8,
}

impl std::fmt::Display for ImageInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}x{} {}ch {}bit",
            self.format, self.width, self.height, self.channels, self.bit_depth)
    }
}

/// Read image dimensions and format without decoding pixels.
pub fn read_info(data: &[u8]) -> Result<ImageInfo, ImageError> {
    let format = detect_format(data).ok_or(ImageError::UnknownFormat)?;
    match format {
        ImageFormat::Jpeg => jpeg_info(data, format),
        ImageFormat::Png  => png_info(data, format),
        ImageFormat::WebP => webp_info(data, format),
        ImageFormat::Gif  => gif_info(data, format),
        ImageFormat::Bmp  => bmp_info(data, format),
        ImageFormat::Tiff => tiff_info(data, format),
        ImageFormat::Ico  => Ok(ImageInfo { format, width: 0, height: 0, channels: 4, bit_depth: 32 }),
    }
}

fn ru16_be(d: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(off)?, *d.get(off+1)?]))
}
fn ru16_le(d: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*d.get(off)?, *d.get(off+1)?]))
}
fn ru32_le(d: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*d.get(off)?,*d.get(off+1)?,*d.get(off+2)?,*d.get(off+3)?]))
}
fn ru32_be(d: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*d.get(off)?,*d.get(off+1)?,*d.get(off+2)?,*d.get(off+3)?]))
}

fn jpeg_info(data: &[u8], format: ImageFormat) -> Result<ImageInfo, ImageError> {
    let mut i = 2; // skip SOI
    while i + 3 < data.len() {
        if data[i] != 0xFF { break; }
        let marker = data[i+1];
        let len = ru16_be(data, i+2).ok_or(ImageError::Truncated)? as usize;
        if (0xC0..=0xC3).contains(&marker) || (0xC5..=0xC7).contains(&marker) || (0xC9..=0xCB).contains(&marker) {
            // SOF marker
            if i + 8 + 2 > data.len() { return Err(ImageError::Truncated); }
            let precision = data[i+4];
            let height = ru16_be(data, i+5).ok_or(ImageError::Truncated)? as u32;
            let width  = ru16_be(data, i+7).ok_or(ImageError::Truncated)? as u32;
            let comp   = data.get(i+9).copied().unwrap_or(3);
            return Ok(ImageInfo { format, width, height, channels: comp, bit_depth: precision });
        }
        i += 2 + len;
    }
    Err(ImageError::Malformed("no SOF marker"))
}

fn png_info(data: &[u8], format: ImageFormat) -> Result<ImageInfo, ImageError> {
    // IHDR chunk starts at offset 8 (after signature) + 4 (length) + 4 (type) = 16
    if data.len() < 24 { return Err(ImageError::Truncated); }
    let w   = ru32_be(data, 16).ok_or(ImageError::Truncated)?;
    let h   = ru32_be(data, 20).ok_or(ImageError::Truncated)?;
    let bd  = data.get(24).copied().unwrap_or(8);
    let ct  = data.get(25).copied().unwrap_or(2);
    let ch  = match ct { 0=>1, 2=>3, 3=>1, 4=>2, 6=>4, _=>3 };
    Ok(ImageInfo { format, width: w, height: h, channels: ch, bit_depth: bd })
}

fn webp_info(data: &[u8], format: ImageFormat) -> Result<ImageInfo, ImageError> {
    if data.len() < 30 { return Err(ImageError::Truncated); }
    // VP8 or VP8L or VP8X
    let fourcc = data.get(12..16).unwrap_or(b"    ");
    let (w, h) = if fourcc == b"VP8 " {
        // Lossy: keyframe at offset 20
        let raw_w = ru16_le(data, 26).ok_or(ImageError::Truncated)?;
        let raw_h = ru16_le(data, 28).ok_or(ImageError::Truncated)?;
        ((raw_w & 0x3FFF) as u32, (raw_h & 0x3FFF) as u32)
    } else if fourcc == b"VP8L" {
        let bits = ru32_le(data, 21).ok_or(ImageError::Truncated)?;
        let w = (bits & 0x3FFF) + 1;
        let h = ((bits >> 14) & 0x3FFF) + 1;
        (w, h)
    } else if fourcc == b"VP8X" {
        let w = (data.get(24).copied().unwrap_or(0) as u32
              | (data.get(25).copied().unwrap_or(0) as u32) << 8
              | (data.get(26).copied().unwrap_or(0) as u32) << 16) + 1;
        let h = (data.get(27).copied().unwrap_or(0) as u32
              | (data.get(28).copied().unwrap_or(0) as u32) << 8
              | (data.get(29).copied().unwrap_or(0) as u32) << 16) + 1;
        (w, h)
    } else { (0, 0) };
    Ok(ImageInfo { format, width: w, height: h, channels: 3, bit_depth: 8 })
}

fn gif_info(data: &[u8], format: ImageFormat) -> Result<ImageInfo, ImageError> {
    if data.len() < 10 { return Err(ImageError::Truncated); }
    let w = ru16_le(data, 6).ok_or(ImageError::Truncated)? as u32;
    let h = ru16_le(data, 8).ok_or(ImageError::Truncated)? as u32;
    Ok(ImageInfo { format, width: w, height: h, channels: 3, bit_depth: 8 })
}

fn bmp_info(data: &[u8], format: ImageFormat) -> Result<ImageInfo, ImageError> {
    if data.len() < 26 { return Err(ImageError::Truncated); }
    let w = ru32_le(data, 18).ok_or(ImageError::Truncated)?;
    let h = ru32_le(data, 22).ok_or(ImageError::Truncated)?;
    let bd = ru16_le(data, 28).ok_or(ImageError::Truncated)? as u8;
    Ok(ImageInfo { format, width: w, height: h, channels: 3, bit_depth: bd })
}

fn tiff_info(data: &[u8], format: ImageFormat) -> Result<ImageInfo, ImageError> {
    if data.len() < 8 { return Err(ImageError::Truncated); }
    let le = data[0] == b'I';
    let rd16 = |off: usize| if le { ru16_le(data,off) } else { ru16_be(data,off) };
    let rd32 = |off: usize| if le { ru32_le(data,off) } else { ru32_be(data,off) };
    let ifd_off = rd32(4).ok_or(ImageError::Truncated)? as usize;
    if ifd_off + 2 > data.len() { return Err(ImageError::Truncated); }
    let n = rd16(ifd_off).ok_or(ImageError::Truncated)? as usize;
    let mut w = 0u32; let mut h = 0u32; let mut bd = 8u8;
    for i in 0..n {
        let e = ifd_off + 2 + i * 12;
        if e + 12 > data.len() { break; }
        let tag = rd16(e).unwrap_or(0);
        let val = rd32(e+8).unwrap_or(0);
        match tag { 256 => w = val, 257 => h = val, 258 => bd = val as u8, _ => {} }
    }
    Ok(ImageInfo { format, width: w, height: h, channels: 3, bit_depth: bd })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn detect_jpeg() { assert_eq!(detect_format(&[0xFF,0xD8,0xFF,0xE0]), Some(ImageFormat::Jpeg)); }
    #[test] fn detect_png()  { assert_eq!(detect_format(&[0x89,b'P',b'N',b'G',0x0D,0x0A,0x1A,0x0A]), Some(ImageFormat::Png)); }
    #[test] fn detect_bmp()  { assert_eq!(detect_format(&[0x42,0x4D,0,0]), Some(ImageFormat::Bmp)); }
    #[test] fn detect_gif()  { assert_eq!(detect_format(b"GIF89a"), Some(ImageFormat::Gif)); }
    #[test] fn detect_unknown() { assert_eq!(detect_format(b"????"), None); }

    #[test] fn png_dims() {
        // Minimal PNG header (not a full valid PNG, just enough for info).
        let mut data = vec![0x89u8,b'P',b'N',b'G',0x0D,0x0A,0x1A,0x0A];
        data.extend_from_slice(&[0,0,0,13]); // chunk length
        data.extend_from_slice(b"IHDR");
        data.extend_from_slice(&100u32.to_be_bytes()); // width=100
        data.extend_from_slice(&200u32.to_be_bytes()); // height=200
        data.push(8);  // bit depth
        data.push(2);  // color type RGB
        data.extend_from_slice(&[0,0,0]); // compression, filter, interlace
        let info = read_info(&data).unwrap();
        assert_eq!(info.width, 100);
        assert_eq!(info.height, 200);
        assert_eq!(info.channels, 3);
    }
}
