//! Xbox audio, after xemu `hw/xbox/mcpx/apu` and `hw/audio/ac97.c`.
//!
//! Voices run in virtual time with the state changes, notifications and
//! interrupts software can see, but no samples are produced yet, and the two
//! DSPs do not execute: their memories are plain storage.

mod ac97;
mod voice;

pub use ac97::Ac97;
use voice::Voices;

/// Physical memory, shared with the CPU.
pub trait Memory {
    fn read32(&self, addr: u32) -> u32;
    fn write32(&mut self, addr: u32, val: u32);
    fn write8(&mut self, addr: u32, val: u8);
}

const ISTS: u32 = 0x1000;
const IEN: u32 = 0x1004;
const FECTL: u32 = 0x1100;
const FEMEMADDR: u32 = 0x1324;
const FEMEMDATA: u32 = 0x1334;
const SECTL: u32 = 0x2000;
const XGSCNT: u32 = 0x200c;

const ISTS_GLOBAL: u32 = 1;
const ISTS_TRAP: u32 = 1 << 4;
const ISTS_NOTIFY: u32 = 3 << 5;
/// Front-end mode: anything but free-running (0) stops voice processing.
const FECTL_MODE: u32 = 0xe0;
const FECTL_TRAPPED: u32 = 0xe0;
const FECTL_REASON: u32 = 0xf00;
const SECTL_COUNTER: u32 = 0x18;
/// Samples per frame, at 48 kHz.
const SAMPLES: u32 = 32;
const FRAME_NS: u64 = 666_667;

/// The registers below 0x20000.
struct Regs(Vec<u32>);

impl Regs {
    fn get(&self, at: u32) -> u32 {
        self.0[at as usize / 4]
    }

    fn set(&mut self, at: u32, v: u32) {
        self.0[at as usize / 4] = v;
    }
}

pub struct Apu {
    /// The whole 512 KiB window; the voice processor's part (0x20000) is unused.
    regs: Regs,
    voices: Voices,
    frames: u32,
    next_frame: u64,
    irq: bool,
    /// Interrupt state must be worked out again.
    changed: bool,
}

impl Default for Apu {
    fn default() -> Self {
        Apu {
            regs: Regs(vec![0; 0x8_0000 / 4]),
            voices: Voices::default(),
            frames: 0,
            next_frame: 0,
            irq: false,
            changed: false,
        }
    }
}

impl Apu {
    /// Interrupt level.
    pub fn irq(&self) -> bool {
        self.irq
    }

    fn update_irq(&mut self) {
        self.changed = false;
        let mut status = self.regs.get(ISTS) & !ISTS_GLOBAL;
        if self.regs.get(FECTL) & FECTL_MODE != 0 {
            status |= ISTS_TRAP;
        }
        let enabled = self.regs.get(IEN);
        self.irq = enabled & ISTS_GLOBAL != 0 && status & enabled != 0;
        self.regs.set(ISTS, status | u32::from(self.irq));
    }

    pub fn advance(&mut self, now: u64, mem: &mut impl Memory) {
        if self.changed {
            self.update_irq();
        }
        while now >= self.next_frame {
            let running =
                self.regs.get(SECTL) & SECTL_COUNTER != 0 && self.regs.get(FECTL) & FECTL_MODE == 0;
            if !running {
                self.next_frame = now + FRAME_NS;
                break;
            }
            self.next_frame += FRAME_NS;
            self.frames = self.frames.wrapping_add(1);
            if self.voices.frame(&mut self.regs, mem) {
                self.update_irq();
            }
        }
    }

    pub fn read(&self, offset: u32) -> u32 {
        match offset & !3 {
            XGSCNT => self.frames.wrapping_mul(SAMPLES),
            0x2_0010 => 0x80, // method queue: always empty
            0x2_0000..0x3_0000 => 0,
            at => self.regs.get(at),
        }
    }

    pub fn write(&mut self, offset: u32, val: u32, mem: &mut impl Memory) {
        match offset & !3 {
            ISTS => {
                self.regs.set(ISTS, self.regs.get(ISTS) & !val);
                self.update_irq();
            }
            FEMEMDATA => {
                // The value lands in memory when the front end finishes; it does at once.
                mem.write32(self.regs.get(FEMEMADDR), val);
                self.regs.set(FEMEMDATA, val);
            }
            at @ 0x2_0000..0x3_0000 => {
                self.changed |= self.voices.method(at - 0x2_0000, val, &mut self.regs, mem);
            }
            at => {
                self.regs.set(at, val);
                self.changed |= matches!(at, IEN | FECTL | SECTL);
            }
        }
    }
}

#[cfg(test)]
mod tests;
