//! The Xbox GPU's register interface, after xemu `hw/xbox/nv2a`: interrupt
//! control, timer, CRTC, VGA aliases, the command FIFO and the parts of the
//! graphics engine that software can observe. Nothing is drawn.
//!
//! Registers xemu does not model read as zero and ignore writes.

mod fifo;
mod graph;
mod timer;
mod vga;

use fifo::Fifo;
use graph::Graph;
use timer::Timer;
use vga::Vga;

/// Physical memory, shared with the CPU.
pub trait Memory {
    fn read32(&self, addr: u32) -> u32;
    fn write32(&mut self, addr: u32, val: u32);
}

const RAMIN_SIZE: u32 = 0x10_0000;
const VBLANK_NS: u64 = 16_683_333; // 59.94 Hz
const CRYSTAL_HZ: u64 = 16_666_666;

const INTR_PFIFO: u32 = 1 << 8;
const INTR_PGRAPH: u32 = 1 << 12;
const INTR_PTIMER: u32 = 1 << 20;
const INTR_PCRTC: u32 = 1 << 24;

/// Interrupt status and enable pair found in most blocks.
#[derive(Default, Clone, Copy)]
struct Interrupt {
    pending: u32,
    enabled: u32,
}

impl Interrupt {
    fn active(self) -> bool {
        self.pending & self.enabled != 0
    }
}

/// A block of registers that mostly just store their value.
struct Regs(Vec<u32>);

impl Regs {
    fn new(bytes: u32) -> Self {
        Regs(vec![0; bytes as usize / 4])
    }

    fn get(&self, at: u32) -> u32 {
        self.0[at as usize / 4]
    }

    fn set(&mut self, at: u32, v: u32) {
        self.0[at as usize / 4] = v;
    }

    fn field(&self, at: u32, mask: u32) -> u32 {
        (self.get(at) & mask) >> mask.trailing_zeros()
    }

    fn set_field(&mut self, at: u32, mask: u32, v: u32) {
        let v = v << mask.trailing_zeros() & mask;
        self.set(at, self.get(at) & !mask | v);
    }
}

/// Instance memory: object descriptions, the handle table, saved contexts.
struct Ramin(Vec<u8>);

impl Ramin {
    fn read(&self, at: u32, size: u8) -> u32 {
        (0..u32::from(size)).fold(0, |v, n| {
            v | u32::from(self.0[((at + n) & (RAMIN_SIZE - 1)) as usize]) << (8 * n)
        })
    }

    fn write(&mut self, at: u32, size: u8, val: u32) {
        for n in 0..u32::from(size) {
            self.0[((at + n) & (RAMIN_SIZE - 1)) as usize] = (val >> (8 * n)) as u8;
        }
    }

    /// Resolve a DMA object to its physical address and limit.
    fn dma_object(&self, instance: u32) -> (u32, u32) {
        let flags = self.read(instance, 4);
        let limit = self.read(instance + 4, 4);
        let frame = self.read(instance + 8, 4);
        ((frame & 0xffff_f000 | flags >> 20) & 0x07ff_ffff, limit)
    }
}

pub struct Nv2a {
    ramin: Ramin,
    /// PMC interrupt enable; its status is derived from the other blocks.
    enabled: u32,
    timer: Timer,
    fifo: Fifo,
    graph: Graph,
    vga: Vga,
    video: Regs,
    memory_control: Regs,
    dac: Regs,
    crtc: Interrupt,
    scanout: u32,
    raster: u32,
    next_vblank: u64,
    palette: [u8; 768],
    palette_at: usize,
}

impl Default for Nv2a {
    fn default() -> Self {
        let mut dac = Regs::new(0x1000);
        dac.set(0x500, 0x0001_1c01); // core clock, 233 MHz
        dac.set(0x508, 0x0003_c20d); // pixel clock
        Nv2a {
            ramin: Ramin(vec![0; RAMIN_SIZE as usize]),
            enabled: 0,
            timer: Timer::default(),
            fifo: Fifo::default(),
            graph: Graph::default(),
            vga: Vga::default(),
            video: Regs::new(0x1000),
            memory_control: Regs::new(0x1000),
            dac,
            crtc: Interrupt::default(),
            scanout: 0,
            raster: 0,
            next_vblank: VBLANK_NS,
            palette: std::array::from_fn(|i| (i / 3) as u8),
            palette_at: 0,
        }
    }
}

impl Nv2a {
    fn pending(&self) -> u32 {
        [
            (self.fifo.interrupt, INTR_PFIFO),
            (self.graph.interrupt, INTR_PGRAPH),
            (self.timer.interrupt, INTR_PTIMER),
            (self.crtc, INTR_PCRTC),
        ]
        .into_iter()
        .filter(|(i, _)| i.active())
        .fold(0, |v, (_, bit)| v | bit)
    }

    /// Interrupt level.
    pub fn irq(&self) -> bool {
        self.enabled != 0 && self.pending() != 0
    }

    /// Run commands and timers up to `now`. True if a vertical blank began.
    pub fn advance(&mut self, now: u64, mem: &mut impl Memory) -> bool {
        self.fifo.run(&mut self.graph, &mut self.ramin, mem);
        self.timer.advance(now);
        if now < self.next_vblank {
            return false;
        }
        while now >= self.next_vblank {
            self.next_vblank += VBLANK_NS;
        }
        self.crtc.pending |= 1;
        self.raster = 0;
        true
    }

    /// Physical address of the displayed frame.
    pub fn scanout(&self) -> u32 {
        self.scanout
    }

    /// Frames the guest has finished and queued for display.
    pub fn flips(&self) -> u64 {
        self.graph.flips
    }

    /// Commands executed, and the error that stopped the FIFO, if any.
    pub fn fifo_state(&self) -> (u64, Option<&str>) {
        (self.fifo.executed, self.fifo.error.as_deref())
    }

    /// `pci` is the device's configuration space, `ram_size` in bytes.
    pub fn read(&mut self, offset: u32, size: u8, ram_size: u32, pci: &[u8; 256], now: u64) -> u32 {
        let pci32 = |at: usize| u32::from_le_bytes(pci[at..at + 4].try_into().unwrap());
        let (block, at) = (offset & !0xfff, offset & 0xfff);
        match block {
            0x00_0000 => match at {
                0x000 => 0x02a0_00a3, // chip identity
                0x100 => self.pending(),
                0x140 => self.enabled,
                _ => 0,
            },
            0x00_1000 if matches!(at, 0x800 | 0x804 | 0x808) => pci32(at as usize & 15),
            0x00_2000 | 0x00_3000 => self.fifo.read(offset - 0x2000),
            0x00_8000 if at != 0x704 => self.video.get(at),
            0x00_9000 => self.timer.read(at, now),
            0x0c_0000 | 0x60_1000 => self.vga.read(at).into(),
            0x10_0000 => match at {
                0x20c => ram_size,
                0x410 => 0, // write-back cache flush: always finished
                _ => self.memory_control.get(at),
            },
            0x40_0000 | 0x40_1000 => self.graph.read(offset - 0x40_0000),
            0x60_0000 => match at {
                0x100 => self.crtc.pending,
                0x140 => self.crtc.enabled,
                0x800 => self.scanout,
                0x808 => {
                    self.raster = self.raster.wrapping_add(1);
                    self.raster - 1
                }
                _ => 0,
            },
            0x68_0000 => {
                let v = match at & !3 {
                    0x514 => 0xe800_0000, // every PLL locked
                    n => self.dac.get(n),
                };
                v.checked_shr(32u32.wrapping_sub(8 * u32::from(size) + 8 * (at & 3)))
                    .unwrap_or(0)
            }
            0x68_1000 if at == 0x3c8 => (self.palette_at / 3) as u32,
            0x70_0000..0x80_0000 => self.ramin.read(offset - 0x70_0000, size),
            0x80_0000.. => self.fifo.read_user(offset - 0x80_0000),
            _ => 0,
        }
    }

    pub fn write(&mut self, offset: u32, size: u8, val: u32, now: u64) {
        let (block, at) = (offset & !0xfff, offset & 0xfff);
        match block {
            0x00_0000 if at == 0x140 => self.enabled = val,
            0x00_2000 | 0x00_3000 => self.fifo.write(offset - 0x2000, val),
            0x00_8000 => match at {
                0x704 if val & 1 != 0 => self.video.set(0x700, 0), // overlay off
                0x704 => {}
                _ => self.video.set(at, val),
            },
            0x00_9000 => self.timer.write(at, val, now),
            0x0c_0000 | 0x60_1000 => self.vga.write(at, val as u8, block == 0x60_1000),
            0x10_0000 => self.memory_control.set(at, val),
            0x40_0000 | 0x40_1000 => {
                self.graph.write(offset - 0x40_0000, val, &mut self.ramin);
            }
            0x60_0000 => match at {
                0x100 => self.crtc.pending &= !val,
                0x140 => self.crtc.enabled = val,
                0x800 => self.scanout = val & 0x07ff_ffff,
                _ => {}
            },
            0x68_0000 => {
                let stored = matches!(at, 0x500 | 0x504 | 0x508 | 0x600)
                    || matches!(at, 0x800 | 0x808 | 0x810 | 0x818 | 0x820 | 0x828 | 0x838);
                if stored {
                    self.dac.set(at, val);
                }
                if at == 0x500 {
                    let (m, n, p) = (val & 0xff, val >> 8 & 0xff, val >> 16 & 7);
                    let hz = ((CRYSTAL_HZ * u64::from(n)) >> p).checked_div(m.into());
                    self.timer.set_core_clock(hz.unwrap_or(0), now);
                }
            }
            0x68_1000 => match at {
                0x3c8 => self.palette_at = (val & 0xff) as usize * 3,
                0x3c9 => {
                    self.palette[self.palette_at % 768] = val as u8;
                    self.palette_at = (self.palette_at + 1) % 768;
                }
                _ => {}
            },
            0x70_0000..0x80_0000 => self.ramin.write(offset - 0x70_0000, size, val),
            0x80_0000.. => self.fifo.write_user(offset - 0x80_0000, val),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
