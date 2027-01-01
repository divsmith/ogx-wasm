//! MCPX power management block (LPC BAR 0), ported from xemu `hw/acpi/core.c`
//! and `hw/xbox/acpi_xbox.c`.

const PM_TIMER_HZ: u64 = 3_375_000;
const TIMER: u16 = 0x0001;
/// Timer, global lock, power button and RTC.
const PM1_ENABLES: u16 = 0x0521;
const SLEEP_ENABLE: u16 = 0x2000;

#[derive(Default)]
pub struct Acpi {
    pm1_status: u16,
    pm1_enable: u16,
    pm1_control: u16,
    gpe_status: [u8; 2],
    gpe_enable: [u8; 2],
    /// PM timer count at which the timer status bit sets next. Starts at zero,
    /// so the bit reads as set until the guest first clears it.
    overflow_at: u64,
    field_pin: u8,
}

fn ticks(now: u64) -> u64 {
    (u128::from(now) * u128::from(PM_TIMER_HZ) / 1_000_000_000) as u64
}

impl Acpi {
    fn status(&mut self, now: u64) -> u16 {
        if ticks(now) >= self.overflow_at {
            self.pm1_status |= TIMER;
        }
        self.pm1_status
    }

    /// Level of the system control interrupt.
    pub fn sci(&mut self, now: u64) -> bool {
        self.status(now) & self.pm1_enable & PM1_ENABLES != 0
            || self.gpe_status[0] & self.gpe_enable[0] != 0
    }

    /// One byte; `None` where no register decodes.
    pub fn read(&mut self, offset: u32, now: u64) -> Option<u8> {
        Some(match offset {
            0x00 | 0x01 => self.status(now).to_le_bytes()[offset as usize],
            0x02 | 0x03 => self.pm1_enable.to_le_bytes()[offset as usize - 2],
            0x04 | 0x05 => self.pm1_control.to_le_bytes()[offset as usize - 4],
            0x08..=0x0b => (ticks(now) as u32).to_le_bytes()[offset as usize - 8],
            0x20 | 0x21 => self.gpe_status[offset as usize - 0x20],
            0x22 | 0x23 => self.gpe_enable[offset as usize - 0x22],
            0xc0 => {
                self.field_pin ^= 1;
                self.field_pin << 5
            }
            0xc1..=0xd9 => 0,
            _ => return None,
        })
    }

    pub fn write(&mut self, offset: u32, val: u8, now: u64) -> bool {
        let wide = u16::from(val) << (8 * (offset & 1));
        let keep = 0xff00u16 >> (8 * (offset & 1));
        match offset {
            0x00 | 0x01 => {
                if self.status(now) & wide & TIMER != 0 {
                    self.overflow_at = (ticks(now) + 0x8000_0000) & !0x7fff_ffff;
                }
                self.pm1_status &= !wide;
            }
            0x02 | 0x03 => self.pm1_enable = self.pm1_enable & keep | wide,
            0x04 | 0x05 => {
                self.pm1_control = (self.pm1_control & keep | wide) & !SLEEP_ENABLE;
            }
            0x08..=0x0b => {}
            0x20 | 0x21 => self.gpe_status[offset as usize - 0x20] &= !val,
            0x22 | 0x23 => self.gpe_enable[offset as usize - 0x22] = val,
            0xc0..=0xd9 => {}
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_status_sets_sci_until_cleared() {
        let mut a = Acpi::default();
        assert!(!a.sci(0));
        a.write(2, 1, 0);
        assert!(a.sci(0), "status starts set");
        a.write(0, 1, 1000);
        assert!(!a.sci(1000));
        // 2^31 ticks of 3.375 MHz is about 636 s.
        assert!(!a.sci(636_000_000_000));
        assert!(a.sci(637_000_000_000));
    }
}
