//! A minimal PNG header reader: RuChat only needs each image's dimensions
//! (to lay glyphs out in the generated font) and to refuse obviously broken
//! files. Full decoding stays the client's job.

/// An image's dimensions and colour layout from a PNG header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    /// Colour type byte (2 = truecolour, 6 = truecolour+alpha, 3 = palette, 0/4 = grey).
    pub color_type: u8,
}

/// Parses the PNG signature and IHDR chunk. Refuses anything that is not a
/// well-formed PNG header with sane dimensions (1..=2048 on both sides).
pub fn parse_png(bytes: &[u8]) -> Result<ImageInfo, String> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < 33 {
        return Err("file is shorter than a PNG header".to_owned());
    }
    if bytes[..8] != SIGNATURE {
        return Err("not a PNG file (bad signature)".to_owned());
    }
    let ihdr_len = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if &bytes[12..16] != b"IHDR" {
        return Err("first chunk is not IHDR".to_owned());
    }
    if ihdr_len != 13 || bytes.len() < 16 + 13 {
        return Err("IHDR chunk is malformed".to_owned());
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    let color_type = bytes[25];
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err(format!("unsupported image size {}x{}", width, height));
    }
    Ok(ImageInfo {
        width,
        height,
        color_type,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny valid PNG header (1x1, truecolour+alpha), hand-assembled.
    fn sample_png() -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&1u32.to_be_bytes()); // width
        bytes.extend_from_slice(&1u32.to_be_bytes()); // height
        bytes.push(8); // bit depth
        bytes.push(6); // color type RGBA
        bytes.push(0); // compression
        bytes.push(0); // filter
        bytes.push(0); // interlace
        bytes.extend_from_slice(&[0; 4]); // CRC
        bytes
    }

    #[test]
    fn reads_dimensions() {
        let info = parse_png(&sample_png()).unwrap();
        assert_eq!(info.width, 1);
        assert_eq!(info.height, 1);
        assert_eq!(info.color_type, 6);
    }

    #[test]
    fn refuses_garbage() {
        assert!(parse_png(b"not a png at all.........").is_err());
        assert!(parse_png(&sample_png()[..20]).is_err());
    }
}
