//! 8254 PIT with the Xbox input clock (xemu uses 1,125,001 Hz), after QEMU
//! `hw/timer/i8254.c`. Times are virtual nanoseconds.

pub const PIT_HZ: u64 = 1_125_001;

#[derive(Default, Clone, Copy)]
struct Channel {
    count: u32,
    latched: Option<u16>,
    latched_status: Option<u8>,
    rw: u8,
    read_state: u8,
    write_state: u8,
    write_latch: u8,
    mode: u8,
    bcd: bool,
    gate: bool,
    loaded_at: u64,
}

impl Channel {
    fn ticks(&self, now: u64) -> u64 {
        (u128::from(now.saturating_sub(self.loaded_at)) * u128::from(PIT_HZ) / 1_000_000_000) as u64
    }

    fn current(&self, now: u64) -> u16 {
        let d = self.ticks(now);
        let count = u64::from(self.count.max(1));
        let v = match self.mode {
            0 | 1 | 4 | 5 => count.wrapping_sub(d) & 0xffff,
            3 => count - (2 * d) % count,
            _ => count - d % count,
        };
        v as u16
    }

    fn out(&self, now: u64) -> bool {
        let d = self.ticks(now);
        let count = u64::from(self.count.max(1));
        match self.mode {
            0 | 1 => d >= count,
            2 => !d.is_multiple_of(count) || d == 0,
            3 => d % count < count.div_ceil(2),
            _ => d != count,
        }
    }

    fn load(&mut self, val: u32, now: u64) {
        self.count = if val == 0 { 0x10000 } else { val };
        self.loaded_at = now;
    }
}

#[derive(Clone, Copy)]
pub struct Pit {
    ch: [Channel; 3],
    speaker_data: u8,
    refresh_toggle: u8,
    /// Number of channel 0 periods already signalled.
    fired: u64,
}

impl Default for Pit {
    fn default() -> Self {
        let mut ch = [Channel {
            mode: 3,
            gate: true,
            count: 0x10000,
            ..Channel::default()
        }; 3];
        ch[2].gate = false;
        Pit {
            ch,
            speaker_data: 0,
            refresh_toggle: 0,
            fired: 0,
        }
    }
}

impl Pit {
    pub fn read(&mut self, port: u16, now: u64) -> u8 {
        if port == 0x61 {
            self.refresh_toggle ^= 1;
            return u8::from(self.ch[2].gate)
                | (self.speaker_data << 1)
                | (self.refresh_toggle << 4)
                | (u8::from(self.ch[2].out(now)) << 5);
        }
        if port & 3 == 3 {
            return 0;
        }
        let c = &mut self.ch[usize::from(port & 3)];
        if let Some(s) = c.latched_status.take() {
            return s;
        }
        let value = c.latched.unwrap_or_else(|| c.current(now));
        let [lo, hi] = value.to_le_bytes();
        let (byte, done) = match c.rw {
            1 => (lo, true),
            2 => (hi, true),
            _ if c.read_state == 0 => (lo, false),
            _ => (hi, true),
        };
        c.read_state = u8::from(!done);
        if done {
            c.latched = None;
        }
        byte
    }

    pub fn write(&mut self, port: u16, val: u8, now: u64) {
        if port == 0x61 {
            let gate = val & 1 != 0;
            if gate && !self.ch[2].gate {
                self.ch[2].loaded_at = now;
            }
            self.ch[2].gate = gate;
            self.speaker_data = (val >> 1) & 1;
            return;
        }
        if port & 3 == 3 {
            let sel = val >> 6;
            if sel == 3 {
                for (i, c) in self.ch.iter_mut().enumerate() {
                    if val & (2 << i) == 0 {
                        continue;
                    }
                    if val & 0x20 == 0 && c.latched.is_none() {
                        c.latched = Some(c.current(now));
                    }
                    if val & 0x10 == 0 && c.latched_status.is_none() {
                        c.latched_status = Some(
                            (u8::from(c.out(now)) << 7)
                                | (c.rw << 4)
                                | (c.mode << 1)
                                | u8::from(c.bcd),
                        );
                    }
                }
                return;
            }
            let c = &mut self.ch[usize::from(sel)];
            let access = (val >> 4) & 3;
            if access == 0 {
                if c.latched.is_none() {
                    c.latched = Some(c.current(now));
                }
            } else {
                c.rw = access;
                c.read_state = 0;
                c.write_state = 0;
                let mode = (val >> 1) & 7;
                c.mode = if mode > 5 { mode - 4 } else { mode };
                c.bcd = val & 1 != 0;
            }
            return;
        }
        let index = usize::from(port & 3);
        let c = &mut self.ch[index];
        let value = match c.rw {
            1 => u32::from(val),
            2 => u32::from(val) << 8,
            _ if c.write_state == 0 => {
                c.write_latch = val;
                c.write_state = 1;
                return;
            }
            _ => u32::from(c.write_latch) | (u32::from(val) << 8),
        };
        c.write_state = 0;
        c.load(value, now);
        if index == 0 {
            self.fired = 0;
        }
    }

    /// True once per elapsed channel 0 period (periodic modes), for IRQ 0.
    pub fn take_irq0(&mut self, now: u64) -> bool {
        let c = &self.ch[0];
        if c.rw == 0 {
            return false; // never programmed
        }
        let periods = c.ticks(now) / u64::from(c.count.max(1));
        let periods = if matches!(c.mode, 2 | 3) {
            periods
        } else {
            periods.min(1)
        };
        if periods > self.fired {
            self.fired = periods;
            true
        } else {
            false
        }
    }
}
