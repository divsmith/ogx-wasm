//! NV2A register file: enough of xemu's `hw/xbox/nv2a` for the boot ROM and
//! early kernel. Unlisted registers store what was written and read it back
//! only where xemu does; everything else reads zero.

use std::collections::HashMap;

pub struct Nv2a {
    regs: HashMap<u32, u32>,
    pub ramin: Vec<u8>,
    raster: u32,
    fifo_status_low: u32,
}

impl Default for Nv2a {
    fn default() -> Self {
        let mut n = Nv2a {
            regs: HashMap::new(),
            ramin: vec![0; 0x10_0000],
            raster: 0,
            fifo_status_low: 0x10,
        };
        n.regs.insert(0x68_0500, 0x0001_1c01); // NVPLL
        n.regs.insert(0x68_0508, 0x0003_c20d); // VPLL
        n.regs.insert(0x00_3214, n.fifo_status_low); // CACHE1_STATUS low mark
        n
    }
}

impl Nv2a {
    fn stored(&self, offset: u32) -> u32 {
        self.regs.get(&offset).copied().unwrap_or(0)
    }

    pub fn read(&mut self, offset: u32, size: u8, ram_size: u32, pci: &[u8; 256], now: u64) -> u32 {
        if (0x70_0000..0x80_0000).contains(&offset) {
            let at = (offset - 0x70_0000) as usize;
            return (0..usize::from(size)).fold(0, |v, n| {
                v | u32::from(self.ramin[(at + n) & 0xf_ffff]) << (8 * n)
            });
        }
        let pci32 = |at: usize| u32::from_le_bytes(pci[at..at + 4].try_into().unwrap());
        match offset {
            0x00_0000 => 0x02a0_00a3, // PMC_BOOT_0
            0x00_0100 | 0x00_0140 => self.stored(offset),
            0x00_1800 => pci32(0),
            0x00_1804 => pci32(4),
            0x00_1808 => pci32(8),
            0x00_2400 => 0x10, // RUNOUT_STATUS low mark
            0x00_3220 => self.stored(offset) | 1,
            0x00_2000..0x00_4000 => self.stored(offset),
            0x00_9400 | 0x00_9410 => {
                // PTIMER: 233 MHz default core clock, internal tick = 32 reg units.
                let ticks = (u128::from(now) * 233_333_324 / 1_000_000_000) as u64;
                let t = ticks << 5;
                if offset == 0x00_9400 {
                    t as u32
                } else {
                    ((t >> 32) as u32) & 0x1fff_ffff
                }
            }
            0x10_020c => ram_size, // PFB_CSTATUS
            0x10_0410 => 0,        // PFB_WBC
            0x10_0000..0x10_1000 => self.stored(offset),
            0x40_0100 | 0x40_0140 => self.stored(offset),
            0x40_0000..0x40_2000 => self.stored(offset),
            0x60_0100 | 0x60_0140 | 0x60_0800 => self.stored(offset),
            0x60_0808 => {
                self.raster = self.raster.wrapping_add(1);
                self.raster - 1
            }
            // PRAMDAC: coefficient readback, PLL lock bits, sub-word access.
            0x68_0000..0x68_1000 => {
                let aligned = offset & !3;
                let v = match aligned {
                    0x68_050c => 0xf000_0000,
                    0x68_0500 | 0x68_0504 | 0x68_0508 | 0x68_0600 | 0x68_0800..0x68_0840 => {
                        self.stored(aligned)
                    }
                    _ => 0,
                };
                v >> (32 - 8 * u32::from(size) - 8 * (offset & 3))
            }
            _ => 0,
        }
    }

    pub fn write(&mut self, offset: u32, size: u8, val: u32) {
        if (0x70_0000..0x80_0000).contains(&offset) {
            let at = (offset - 0x70_0000) as usize;
            for n in 0..usize::from(size) {
                self.ramin[(at + n) & 0xf_ffff] = (val >> (8 * n)) as u8;
            }
            return;
        }
        match offset {
            // write-one-to-clear interrupt status registers
            0x00_0100 | 0x00_2100 | 0x00_9100 | 0x40_0100 | 0x60_0100 => {
                let v = self.stored(offset) & !val;
                self.regs.insert(offset, v);
            }
            _ => {
                self.regs.insert(offset, val);
            }
        }
    }
}
