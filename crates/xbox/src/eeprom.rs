//! Builds a valid 1.0-console EEPROM image, after xemu
//! `hw/xbox/eeprom_generation.c`. The caller supplies all randomness.

pub const SIZE: usize = 256;

/// SHA-1 states after hashing the 1.0 key blocks; 64 bytes are already counted.
const FIRST: [u32; 5] = [
    0x7212_7625,
    0x3364_72b9,
    0xbe60_9bea,
    0xf55e_226b,
    0x9995_8dac,
];
const SECOND: [u32; 5] = [
    0x7644_1d41,
    0x4de8_2659,
    0x2e8e_f85e,
    0xb256_faca,
    0xc4fe_2de8,
];

fn sha1_block(h: &mut [u32; 5], block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for (w, b) in w.iter_mut().zip(block.chunks_exact(4)) {
        *w = u32::from_be_bytes(b.try_into().unwrap());
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *h;
    for (i, &w) in w.iter().enumerate() {
        let (f, k) = match i / 20 {
            0 => (b & c | !b & d, 0x5a82_7999),
            1 => (b ^ c ^ d, 0x6ed9_eba1),
            2 => (b & c | b & d | c & d, 0x8f1b_bcdc),
            _ => (b ^ c ^ d, 0xca62_c1d6u32),
        };
        let t = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add(k)
            .wrapping_add(w);
        (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
    }
    for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
        *h = h.wrapping_add(v);
    }
}

/// Finish a SHA-1 that has already consumed `consumed` bytes with a final
/// message of at most 55 bytes.
fn sha1_finish(state: &[u32; 5], consumed: u64, tail: &[u8]) -> [u8; 20] {
    let mut h = *state;
    let mut block = [0u8; 64];
    block[..tail.len()].copy_from_slice(tail);
    block[tail.len()] = 0x80;
    block[56..].copy_from_slice(&((consumed + tail.len() as u64) * 8).to_be_bytes());
    sha1_block(&mut h, &block);
    let mut out = [0; 20];
    for (o, h) in out.chunks_exact_mut(4).zip(h) {
        o.copy_from_slice(&h.to_be_bytes());
    }
    out
}

fn keyed_hash(data: &[u8]) -> [u8; 20] {
    sha1_finish(&SECOND, 64, &sha1_finish(&FIRST, 64, data))
}

fn rc4(key: &[u8], data: &mut [u8]) {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, usize::from(j));
    }
    let (mut i, mut j) = (0u8, 0u8);
    for b in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[usize::from(i)]);
        s.swap(usize::from(i), usize::from(j));
        *b ^= s[usize::from(s[usize::from(i)].wrapping_add(s[usize::from(j)]))];
    }
}

fn checksum(data: &[u8]) -> [u8; 4] {
    let sum: u64 = data
        .chunks_exact(4)
        .map(|w| u64::from(u32::from_le_bytes(w.try_into().unwrap())))
        .sum();
    (!((sum >> 32) as u32).wrapping_add(sum as u32)).to_le_bytes()
}

/// An NTSC-M, North America console with English and default settings.
pub fn generate(random: &[u8; 55]) -> [u8; SIZE] {
    let mut e = [0u8; SIZE];
    // Encrypted section: confounder, HDD key, region.
    e[0x14..0x1c].copy_from_slice(&random[..8]);
    e[0x1c..0x2c].copy_from_slice(&random[8..24]);
    e[0x2c] = 1;
    let hash = keyed_hash(&e[0x14..0x30]);
    e[..0x14].copy_from_slice(&hash);
    rc4(&keyed_hash(&hash), &mut e[0x14..0x30]);
    // Factory section: serial number, MAC address, online key, video standard.
    for (d, r) in e[0x34..0x40].iter_mut().zip(&random[24..36]) {
        *d = b'0' + r % 10;
    }
    e[0x40..0x43].copy_from_slice(&[0x00, 0x50, 0xf2]);
    e[0x43..0x46].copy_from_slice(&random[36..39]);
    e[0x48..0x58].copy_from_slice(&random[39..]);
    e[0x58..0x5c].copy_from_slice(&0x0040_0100u32.to_le_bytes());
    let sum = checksum(&e[0x34..0x60]);
    e[0x30..0x34].copy_from_slice(&sum);
    // User section: GMT with British summer time, English.
    e[0x68..0x6c].copy_from_slice(b"GMT\0");
    e[0x6c..0x70].copy_from_slice(b"BST\0");
    e[0x78..0x7c].copy_from_slice(&[10, 5, 0, 2]);
    e[0x7c..0x80].copy_from_slice(&[3, 5, 0, 1]);
    e[0x8c..0x90].copy_from_slice(&(-60i32).to_le_bytes());
    e[0x90] = 1;
    let sum = checksum(&e[0x64..0xc0]);
    e[0x60..0x64].copy_from_slice(&sum);
    e
}

/// Whether both checksums and the encrypted section's hash are right.
pub fn is_valid(e: &[u8; SIZE]) -> bool {
    let mut secret: [u8; 0x1c] = e[0x14..0x30].try_into().unwrap();
    rc4(&keyed_hash(&e[..0x14]), &mut secret);
    keyed_hash(&secret) == e[..0x14]
        && checksum(&e[0x34..0x60]) == e[0x30..0x34]
        && checksum(&e[0x64..0xc0]) == e[0x60..0x64]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_known_answer() {
        const INIT: [u32; 5] = [
            0x6745_2301,
            0xefcd_ab89,
            0x98ba_dcfe,
            0x1032_5476,
            0xc3d2_e1f0,
        ];
        let d = sha1_finish(&INIT, 0, b"abc");
        assert_eq!(&d[..4], &[0xa9, 0x99, 0x3e, 0x36]);
        assert_eq!(&d[16..], &[0x9c, 0xd0, 0xd8, 0x9d]);
    }

    #[test]
    fn rc4_known_answer() {
        let mut d = *b"Plaintext";
        rc4(b"Key", &mut d);
        assert_eq!(d, [0xbb, 0xf3, 0x16, 0xe8, 0xd9, 0x40, 0xaf, 0x0a, 0xd3]);
    }

    #[test]
    fn generated_image_validates() {
        let random = std::array::from_fn(|i| (i * 37 + 11) as u8);
        let mut e = generate(&random);
        assert!(is_valid(&e));
        e[0x20] ^= 1;
        assert!(!is_valid(&e));
    }
}
