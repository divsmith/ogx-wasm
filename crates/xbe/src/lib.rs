//! Xbox executable (XBE) headers, from a file or from a title loaded in memory.

/// What the tools need from an XBE header and its certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub base: u32,
    /// Bytes the title occupies in memory from `base`.
    pub image_size: u32,
    pub title_id: u32,
    pub title: String,
}

impl Header {
    /// `image` starts at the XBE's first byte. `None` if it is not an XBE or its
    /// certificate lies outside `image`.
    pub fn parse(image: &[u8]) -> Option<Header> {
        if image.get(..4)? != b"XBEH" {
            return None;
        }
        let word = |at: usize| {
            let b = image.get(at..at.checked_add(4)?)?;
            Some(u32::from_le_bytes(b.try_into().ok()?))
        };
        let base = word(0x104)?;
        let certificate = word(0x118)?.checked_sub(base)? as usize;
        let name = image.get(certificate + 12..certificate + 92)?;
        let units = name
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&c| c != 0);
        Some(Header {
            base,
            image_size: word(0x10c)?,
            title_id: word(certificate + 8)?,
            title: char::decode_utf16(units)
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_fields() {
        let mut x = vec![0u8; 0x200];
        x[..4].copy_from_slice(b"XBEH");
        x[0x104..0x108].copy_from_slice(&0x10000u32.to_le_bytes());
        x[0x10c..0x110].copy_from_slice(&0x5000u32.to_le_bytes());
        x[0x118..0x11c].copy_from_slice(&0x10178u32.to_le_bytes());
        x[0x180..0x184].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        x[0x184..0x188].copy_from_slice(&[b'O', 0, b'K', 0]);
        let h = Header::parse(&x).unwrap();
        assert_eq!((h.base, h.image_size), (0x10000, 0x5000));
        assert_eq!((h.title_id, h.title.as_str()), (0x1234_5678, "OK"));
    }

    #[test]
    fn damaged_headers_are_rejected() {
        assert_eq!(Header::parse(b"XBEH"), None);
        assert_eq!(Header::parse(&[0; 0x400]), None);
        let mut x = vec![0u8; 0x200];
        x[..4].copy_from_slice(b"XBEH");
        x[0x118..0x11c].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Header::parse(&x), None);
    }
}
