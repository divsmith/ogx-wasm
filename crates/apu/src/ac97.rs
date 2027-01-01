//! AC97 controller registers (mixer at 0, bus masters at 0x100), after xemu
//! `hw/audio/ac97.c`. The PCM output channel consumes its buffers in virtual
//! time; nothing is heard yet. As in xemu, no other channel moves.

use crate::Memory;

const SR_HALTED: u16 = 0x01;
const SR_CELV: u16 = 0x02;
const SR_LAST: u16 = 0x04;
const SR_COMPLETE: u16 = 0x08;
const SR_CLEARABLE: u16 = 0x1c;
const INTERRUPT_ON_COMPLETION: u32 = 1 << 31;
const PCM_OUT: usize = 1;
const STATUS_PCM_OUT: u32 = 1 << 6;
/// 16-bit units per second: 48 kHz stereo.
const UNITS_PER_SECOND: u64 = 96_000;
const CR_RUN: u8 = 0x01;
const CR_RESET: u8 = 0x02;
const CR_MASK: u8 = 0x1f;
const CR_KEPT: u8 = 0x1c;
const CR_LAST_ENABLE: u8 = 0x04;
const CR_COMPLETE_ENABLE: u8 = 0x10;
const CODEC_READY: u32 = 0x100;

#[derive(Clone, Copy)]
struct Channel {
    base: u32,
    civ: u8,
    lvi: u8,
    sr: u16,
    picb: u16,
    piv: u8,
    cr: u8,
    descriptor: u32,
}

impl Channel {
    /// Load the next buffer descriptor.
    fn next_buffer(&mut self, mem: &impl Memory) {
        self.civ = self.piv;
        self.piv = (self.piv + 1) & 31;
        let at = self.base.wrapping_add(8 * u32::from(self.civ) + 4);
        self.descriptor = mem.read32(at);
        self.picb = self.descriptor as u16;
    }
}

pub struct Ac97 {
    mixer: [u8; 0x100],
    /// PCM in, PCM out, microphone; then S/PDIF at 0x70.
    channels: [Channel; 8],
    control: u32,
    status: u32,
    semaphore: u8,
    irq: bool,
    /// Units played so far, by the clock.
    clock: u64,
}

impl Default for Ac97 {
    fn default() -> Self {
        let mut a = Ac97 {
            mixer: [0; 0x100],
            channels: [Channel {
                base: 0,
                civ: 0,
                lvi: 0,
                sr: SR_HALTED,
                picb: 0,
                piv: 0,
                cr: 0,
                descriptor: 0,
            }; 8],
            control: 0,
            status: 0,
            semaphore: 0,
            irq: false,
            clock: 0,
        };
        a.reset_mixer();
        a
    }
}

impl Ac97 {
    fn reset_mixer(&mut self) {
        self.mixer.fill(0);
        for (at, v) in [
            (0x02, 0x8000u16),
            (0x18, 0x8808),
            (0x1c, 0x8808),
            (0x26, 0x000f),
            (0x28, 0x0809),
            (0x2a, 0x0009),
            (0x2c, 0xbb80),
            (0x2e, 0xbb80),
            (0x30, 0xbb80),
            (0x32, 0xbb80),
            (0x34, 0xbb80),
            (0x7c, 0x8384),
            (0x7e, 0x7600),
        ] {
            self.mixer[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    /// Interrupt level.
    pub fn irq(&self) -> bool {
        self.irq
    }

    /// Change a channel's status, updating its interrupt when a cause changes.
    fn set_status(&mut self, index: usize, sr: u16) {
        let c = &mut self.channels[index];
        let changed = (c.sr ^ sr) & SR_CLEARABLE != 0;
        c.sr = sr;
        if !changed || index != PCM_OUT {
            return;
        }
        if sr & SR_CLEARABLE == 0 {
            self.irq = false;
            self.status &= !STATUS_PCM_OUT;
        } else if (sr & SR_LAST != 0 && c.cr & CR_LAST_ENABLE != 0)
            || (sr & SR_COMPLETE != 0 && c.cr & CR_COMPLETE_ENABLE != 0)
        {
            self.irq = true;
            self.status |= STATUS_PCM_OUT;
        }
    }

    pub fn advance(&mut self, now: u64, mem: &impl Memory) {
        let clock = (u128::from(now) * u128::from(UNITS_PER_SECOND) / 1_000_000_000) as u64;
        let mut units = clock - self.clock;
        self.clock = clock;
        while units > 0 && self.channels[PCM_OUT].sr & SR_HALTED == 0 {
            let c = &mut self.channels[PCM_OUT];
            if c.picb == 0 {
                // The descriptor itself was empty.
                if c.civ == c.lvi {
                    c.sr |= SR_HALTED;
                } else {
                    c.sr &= !SR_CELV;
                    c.next_buffer(mem);
                }
                break;
            }
            let n = units.min(c.picb.into());
            units -= n;
            c.picb -= n as u16;
            if c.picb != 0 {
                break;
            }
            let mut sr = c.sr & !SR_CELV;
            if c.descriptor & INTERRUPT_ON_COMPLETION != 0 {
                sr |= SR_COMPLETE;
            }
            if c.civ == c.lvi {
                sr |= SR_LAST | SR_HALTED | SR_CELV;
            } else {
                c.next_buffer(mem);
            }
            self.set_status(PCM_OUT, sr);
        }
    }

    fn read_byte(&mut self, at: u32) -> u8 {
        if at < 0x100 {
            self.semaphore = 0; // released when the codec access completes
            return self.mixer[at as usize];
        }
        let at = at - 0x100;
        match at {
            0x2c..=0x2f => return self.control.to_le_bytes()[at as usize & 3],
            0x30..=0x33 => return (self.status | CODEC_READY).to_le_bytes()[at as usize & 3],
            0x34 => return std::mem::replace(&mut self.semaphore, 1),
            0x80.. => return 0,
            _ => {}
        }
        let c = &self.channels[at as usize >> 4];
        match at & 15 {
            n @ 0..=3 => c.base.to_le_bytes()[n as usize],
            4 => c.civ,
            5 => c.lvi,
            n @ (6 | 7) => c.sr.to_le_bytes()[n as usize & 1],
            n @ (8 | 9) => c.picb.to_le_bytes()[n as usize & 1],
            0xa => c.piv,
            0xb => c.cr,
            _ => 0,
        }
    }

    fn write_byte(&mut self, at: u32, v: u8, mem: &impl Memory) {
        if at < 0x100 {
            self.semaphore = 0;
            match at {
                0x00 | 0x01 => self.reset_mixer(),
                0x26 => {} // power-down status is read-only: everything stays ready
                0x28 | 0x29 | 0x7c..=0x7f => {}
                _ => self.mixer[at as usize] = v,
            }
            return;
        }
        let at = at - 0x100;
        let shift = 8 * (at & 3);
        match at {
            0x2c..=0x2f => return, // whole register only, see `write`
            0x30..=0x33 => {
                // Resume and wake status bits are write-one-to-clear.
                self.status &= !(u32::from(v) << shift & 0x8c01);
                return;
            }
            0x34 | 0x80.. => return,
            _ => {}
        }
        let index = at as usize >> 4;
        let c = &mut self.channels[index];
        match at & 15 {
            0..=3 => c.base = (c.base & !(0xff << shift) | u32::from(v) << shift) & !3,
            5 => {
                if c.cr & CR_RUN != 0 && c.sr & SR_HALTED != 0 {
                    c.sr &= !(SR_HALTED | SR_CELV);
                    c.next_buffer(mem);
                }
                c.lvi = v & 31;
            }
            6 => {
                let sr = c.sr & !(u16::from(v) & SR_CLEARABLE);
                self.set_status(index, sr);
            }
            0xb if v & CR_RESET != 0 => {
                c.cr &= CR_KEPT;
                (c.base, c.civ, c.lvi, c.picb, c.piv) = (0, 0, 0, 0, 0);
                self.set_status(index, SR_HALTED);
            }
            0xb => {
                c.cr = v & CR_MASK;
                if v & CR_RUN != 0 {
                    c.next_buffer(mem);
                    c.sr &= !SR_HALTED;
                } else {
                    c.sr |= SR_HALTED;
                }
            }
            _ => {}
        }
    }

    pub fn read(&mut self, offset: u32, size: u8) -> u32 {
        (0..u32::from(size)).fold(0, |v, n| {
            v | u32::from(self.read_byte((offset + n) & 0x1ff)) << (8 * n)
        })
    }

    pub fn write(&mut self, offset: u32, size: u8, val: u32, mem: &impl Memory) {
        if offset & 0x1ff == 0x12c && size == 4 {
            // Reset requests complete at once and are not stored.
            if val & 6 == 0 {
                self.control = val & 0x3f;
            }
            return;
        }
        for n in 0..u32::from(size) {
            self.write_byte((offset + n) & 0x1ff, (val >> (8 * n)) as u8, mem);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two descriptors of 96 units (1 ms) each; the second interrupts.
    struct Descriptors;

    impl Memory for Descriptors {
        fn read32(&self, addr: u32) -> u32 {
            match addr {
                0x1004 => 96,
                0x100c => INTERRUPT_ON_COMPLETION | 96,
                _ => 0,
            }
        }
        fn write32(&mut self, _: u32, _: u32) {}
        fn write8(&mut self, _: u32, _: u8) {}
    }

    #[test]
    fn codec_semaphore_is_taken_by_reading_and_released_by_access() {
        let mut a = Ac97::default();
        assert_eq!((a.read(0x134, 1), a.read(0x134, 1)), (0, 1));
        a.write(0x18, 2, 0x0808, &Descriptors);
        assert_eq!(a.read(0x134, 1), 0);
        assert_eq!(a.read(0x18, 2), 0x0808);
    }

    #[test]
    fn output_plays_descriptors_then_interrupts() {
        let mut a = Ac97::default();
        a.write(0x110, 4, 0x1000, &Descriptors);
        a.write(0x115, 1, 1, &Descriptors);
        a.write(0x11b, 1, 0x1d, &Descriptors);
        assert_eq!((a.read(0x116, 2), a.read(0x114, 1)), (0, 0));
        a.advance(1_500_000, &Descriptors);
        assert_eq!((a.read(0x114, 1), a.read(0x118, 2)), (1, 48));
        assert!(!a.irq());
        a.advance(2_000_000, &Descriptors);
        assert!(a.irq());
        assert_eq!((a.read(0x116, 2), a.read(0x130, 4)), (0xf, 0x140));
        a.write(0x116, 2, 0xf, &Descriptors);
        assert!(!a.irq());
        assert_eq!((a.read(0x116, 2), a.read(0x130, 4)), (3, 0x100));
    }

    #[test]
    fn channel_reset_keeps_interrupt_enables() {
        let mut a = Ac97::default();
        a.write(0x110, 4, 0x1234_5678, &Descriptors);
        a.write(0x11b, 1, 0x1d, &Descriptors);
        assert_eq!(a.read(0x116, 1), 0, "running");
        a.write(0x11b, 1, 0x02, &Descriptors);
        assert_eq!((a.read(0x110, 4), a.read(0x116, 1)), (0, 1));
        assert_eq!(a.read(0x11b, 1), 0x1c);
    }
}
