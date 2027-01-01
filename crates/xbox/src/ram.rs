//! Guest RAM. Every device DMA goes through `dma_read`/`dma_write`, so there is
//! one place to invalidate translated code when a recompiler arrives.

pub struct Ram {
    pub bytes: Vec<u8>,
}

impl Ram {
    pub fn new(size: u32) -> Self {
        Ram {
            bytes: vec![0; size as usize],
        }
    }

    /// A CPU access of 1, 2 or 4 bytes that lies wholly inside RAM.
    #[inline]
    pub fn get(&self, addr: u32, size: u8) -> Option<u32> {
        let tail = self.bytes.get(addr as usize..)?;
        Some(match size {
            1 => u32::from(*tail.first()?),
            2 => u32::from(u16::from_le_bytes(*tail.first_chunk()?)),
            _ => u32::from_le_bytes(*tail.first_chunk()?),
        })
    }

    /// Returns false if the access is not wholly inside RAM.
    #[inline]
    pub fn set(&mut self, addr: u32, size: u8, v: u32) -> bool {
        let Some(tail) = self.bytes.get_mut(addr as usize..) else {
            return false;
        };
        let v = v.to_le_bytes();
        match size {
            1 => tail.first_mut().map(|b| *b = v[0]),
            2 => tail.first_chunk_mut().map(|b| *b = [v[0], v[1]]),
            _ => tail.first_chunk_mut().map(|b| *b = v),
        }
        .is_some()
    }

    /// Bytes past the end of RAM read as zero.
    pub fn dma_read(&self, addr: u32, out: &mut [u8]) {
        out.fill(0);
        let at = addr as usize;
        if at < self.bytes.len() {
            let n = out.len().min(self.bytes.len() - at);
            out[..n].copy_from_slice(&self.bytes[at..at + n]);
        }
    }

    /// Bytes past the end of RAM are dropped.
    pub fn dma_write(&mut self, addr: u32, data: &[u8]) {
        let at = addr as usize;
        if at < self.bytes.len() {
            let n = data.len().min(self.bytes.len() - at);
            self.bytes[at..at + n].copy_from_slice(&data[..n]);
        }
    }

    pub fn read32(&self, addr: u32) -> u32 {
        let mut b = [0; 4];
        self.dma_read(addr, &mut b);
        u32::from_le_bytes(b)
    }

    pub fn write32(&mut self, addr: u32, v: u32) {
        self.dma_write(addr, &v.to_le_bytes());
    }
}

impl xbox_nv2a::Memory for Ram {
    fn read32(&self, addr: u32) -> u32 {
        Ram::read32(self, addr)
    }

    fn write32(&mut self, addr: u32, val: u32) {
        Ram::write32(self, addr, val);
    }
}

impl xbox_apu::Memory for Ram {
    fn read32(&self, addr: u32) -> u32 {
        Ram::read32(self, addr)
    }

    fn write32(&mut self, addr: u32, val: u32) {
        Ram::write32(self, addr, val);
    }

    fn write8(&mut self, addr: u32, val: u8) {
        self.dma_write(addr, &[val]);
    }
}
