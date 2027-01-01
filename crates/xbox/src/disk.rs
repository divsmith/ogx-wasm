//! Disk images: raw files and qcow2 (v2/v3, uncompressed, no backing file).
//! The image itself is never written: changed clusters live in memory.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};

const COMPRESSED: u64 = 1 << 62;
const ZERO: u64 = 1;
const OFFSET: u64 = 0x00ff_ffff_ffff_fe00;

enum Layout {
    Raw,
    Qcow2 { l1: Vec<u64> },
}

pub struct DiskImage<F> {
    file: F,
    layout: Layout,
    size: u64,
    cluster_bits: u32,
    l2_cache: HashMap<u64, Vec<u64>>,
    overlay: HashMap<u64, Vec<u8>>,
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

impl<F: Read + Seek> DiskImage<F> {
    pub fn open(mut file: F) -> io::Result<Self> {
        let len = file.seek(SeekFrom::End(0))?;
        let mut h = [0u8; 104];
        file.seek(SeekFrom::Start(0))?;
        let qcow2 = len >= 104 && {
            file.read_exact(&mut h)?;
            &h[..4] == b"QFI\xfb"
        };
        let mut disk = DiskImage {
            file,
            layout: Layout::Raw,
            size: len,
            cluster_bits: 16,
            l2_cache: HashMap::new(),
            overlay: HashMap::new(),
        };
        if !qcow2 {
            return Ok(disk);
        }
        let be32 = |at: usize| u32::from_be_bytes(h[at..at + 4].try_into().unwrap());
        let be64 = |at: usize| u64::from_be_bytes(h[at..at + 8].try_into().unwrap());
        let version = be32(4);
        if !(2..=3).contains(&version) {
            return Err(invalid("unsupported qcow2 version"));
        }
        if be64(8) != 0 || be32(32) != 0 {
            return Err(invalid(
                "qcow2 backing files and encryption are unsupported",
            ));
        }
        // Bit 0 (dirty refcounts) does not affect reading.
        if version == 3 && be64(72) & !1 != 0 {
            return Err(invalid("qcow2 image needs an unsupported feature"));
        }
        disk.cluster_bits = be32(20);
        if !(9..=21).contains(&disk.cluster_bits) {
            return Err(invalid("bad qcow2 cluster size"));
        }
        disk.size = be64(24);
        let covered = disk.size.div_ceil(1 << (2 * disk.cluster_bits - 3));
        if u64::from(be32(36)) < covered || covered > 1 << 22 {
            return Err(invalid("bad qcow2 L1 table size"));
        }
        let l1 = disk.table(be64(40), covered as usize)?;
        disk.layout = Layout::Qcow2 { l1 };
        Ok(disk)
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    fn table(&mut self, at: u64, entries: usize) -> io::Result<Vec<u64>> {
        let mut raw = vec![0; entries * 8];
        self.file.seek(SeekFrom::Start(at))?;
        self.file.read_exact(&mut raw)?;
        Ok(raw
            .chunks_exact(8)
            .map(|b| u64::from_be_bytes(b.try_into().unwrap()))
            .collect())
    }

    /// File offset of a guest cluster, or `None` if it reads as zeros.
    fn locate(&mut self, cluster: u64) -> io::Result<Option<u64>> {
        let Layout::Qcow2 { l1 } = &self.layout else {
            return Ok(Some(cluster << self.cluster_bits));
        };
        let l2_bits = self.cluster_bits - 3;
        let l2_at = l1[(cluster >> l2_bits) as usize] & OFFSET;
        if l2_at == 0 {
            return Ok(None);
        }
        if !self.l2_cache.contains_key(&l2_at) {
            let t = self.table(l2_at, 1 << l2_bits)?;
            self.l2_cache.insert(l2_at, t);
        }
        let entry = self.l2_cache[&l2_at][(cluster & ((1 << l2_bits) - 1)) as usize];
        if entry & COMPRESSED != 0 {
            return Err(invalid("compressed qcow2 clusters are unsupported"));
        }
        let at = entry & OFFSET;
        Ok((at != 0 && entry & ZERO == 0).then_some(at))
    }

    fn check(&self, offset: u64, len: usize) -> io::Result<()> {
        match offset.checked_add(len as u64) {
            Some(end) if end <= self.size => Ok(()),
            _ => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "access past the end of the disk",
            )),
        }
    }

    pub fn read(&mut self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        self.check(offset, out.len())?;
        let size = 1u64 << self.cluster_bits;
        let (mut at, mut done) = (offset, 0);
        while done < out.len() {
            let within = at & (size - 1);
            let n = (size - within).min((out.len() - done) as u64) as usize;
            let part = &mut out[done..done + n];
            let cluster = at >> self.cluster_bits;
            if let Some(c) = self.overlay.get(&cluster) {
                part.copy_from_slice(&c[within as usize..within as usize + n]);
            } else if let Some(base) = self.locate(cluster)? {
                self.file.seek(SeekFrom::Start(base + within))?;
                self.file.read_exact(part)?;
            } else {
                part.fill(0);
            }
            at += n as u64;
            done += n;
        }
        Ok(())
    }

    pub fn write(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
        self.check(offset, data.len())?;
        let size = 1u64 << self.cluster_bits;
        let (mut at, mut done) = (offset, 0);
        while done < data.len() {
            let within = (at & (size - 1)) as usize;
            let n = (size as usize - within).min(data.len() - done);
            let cluster = at >> self.cluster_bits;
            if !self.overlay.contains_key(&cluster) {
                let start = cluster << self.cluster_bits;
                let mut c = vec![0; size as usize];
                let valid = (self.size - start).min(size) as usize;
                self.read(start, &mut c[..valid])?;
                self.overlay.insert(cluster, c);
            }
            let c = self.overlay.get_mut(&cluster).expect("just inserted");
            c[within..within + n].copy_from_slice(&data[done..done + n]);
            at += n as u64;
            done += n;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn raw_overlay_leaves_image_alone() {
        let image: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
        let mut d = DiskImage::open(Cursor::new(image.clone())).unwrap();
        d.write(65_530, &[9; 12]).unwrap();
        let mut b = [0; 14];
        d.read(65_529, &mut b).unwrap();
        assert_eq!(b[0], image[65_529]);
        assert_eq!(&b[1..13], &[9; 12]);
        assert_eq!(b[13], image[65_542]);
        assert!(d.read(199_999, &mut [0; 2]).is_err());
        assert_eq!(d.file.get_ref(), &image);
    }

    #[test]
    fn qcow2_maps_clusters() {
        // 512-byte clusters: header, L1 at 1, L2 at 2, data at 3.
        let mut f = vec![0u8; 2048];
        f[..4].copy_from_slice(b"QFI\xfb");
        f[7] = 2;
        f[23] = 9;
        f[24..32].copy_from_slice(&4096u64.to_be_bytes());
        f[39] = 1;
        f[40..48].copy_from_slice(&512u64.to_be_bytes());
        f[512..520].copy_from_slice(&(1024u64 | 1 << 63).to_be_bytes());
        f[1024 + 16..1024 + 24].copy_from_slice(&(1536u64 | 1 << 63).to_be_bytes());
        f[1536..2048].fill(0x5a);
        let mut d = DiskImage::open(Cursor::new(f)).unwrap();
        assert_eq!(d.size(), 4096);
        let mut b = [1; 4];
        d.read(1022, &mut b).unwrap();
        assert_eq!(b, [0, 0, 0x5a, 0x5a]);
    }
}
