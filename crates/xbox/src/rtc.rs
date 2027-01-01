//! MC146818 clock with the Xbox's 256-byte CMOS and century byte at 0x7F,
//! after xemu `hw/rtc/mc146818rtc.c`. Time is a host-supplied base plus virtual
//! time. Alarm and periodic interrupts are not modelled.

const REG_A: usize = 0x0a;
const REG_B: usize = 0x0b;
const CENTURY: usize = 0x7f;
const SET: u8 = 0x80;
const BINARY: u8 = 0x04;
const HOUR_24: u8 = 0x02;
const UIP_NS: u64 = 244_000;
const SECOND: u64 = 1_000_000_000;

pub struct Rtc {
    cmos: [u8; 256],
    index: u8,
    /// Seconds since 1970 at virtual time zero; may go negative.
    base: i64,
}

/// (year, month 1-12, day 1-31) from days since 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, doy - (153 * mp + 2) / 5 + 1)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

impl Rtc {
    /// `unix_time` is the wall clock the guest should see at virtual time zero.
    pub fn new(unix_time: i64) -> Self {
        let mut cmos = [0u8; 256];
        // The BIOS treats this pattern as "settings are valid".
        for i in (0x10..0x70).chain(0x80..0x100) {
            cmos[i] = if i & 1 == 0 { 0x55 } else { 0xaa };
        }
        cmos[REG_A] = 0x26;
        cmos[REG_B] = HOUR_24;
        cmos[0x0d] = 0x80;
        Rtc {
            cmos,
            index: 0,
            base: unix_time,
        }
    }

    pub fn set_base(&mut self, unix_time: i64) {
        self.base = unix_time;
    }

    fn encode(&self, v: i64) -> u8 {
        let v = v as u8;
        if self.cmos[REG_B] & BINARY != 0 {
            v
        } else {
            (v / 10) << 4 | (v % 10)
        }
    }

    fn decode(&self, v: u8) -> i64 {
        if self.cmos[REG_B] & BINARY != 0 {
            i64::from(v)
        } else {
            i64::from(v >> 4) * 10 + i64::from(v & 15)
        }
    }

    /// Latch the running clock into the time registers.
    fn refresh(&mut self, now: u64) {
        if self.cmos[REG_B] & SET != 0 {
            return;
        }
        let t = self.base + (now / SECOND) as i64;
        let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
        let (year, month, day) = civil(days);
        let mut hour = self.encode(secs / 3600);
        if self.cmos[REG_B] & HOUR_24 == 0 {
            let h = secs / 3600;
            hour = self.encode(if h % 12 == 0 { 12 } else { h % 12 });
            if h >= 12 {
                hour |= 0x80;
            }
        }
        self.cmos[0] = self.encode(secs % 60);
        self.cmos[2] = self.encode(secs / 60 % 60);
        self.cmos[4] = hour;
        self.cmos[6] = self.encode((days + 4).rem_euclid(7) + 1);
        self.cmos[7] = self.encode(day);
        self.cmos[8] = self.encode(month);
        self.cmos[9] = self.encode(year % 100);
        self.cmos[CENTURY] = self.encode(year / 100);
    }

    /// Restart the clock from the time registers.
    fn commit(&mut self, now: u64) {
        let mut hour = self.decode(self.cmos[4] & 0x7f);
        if self.cmos[REG_B] & HOUR_24 == 0 {
            hour = hour % 12 + if self.cmos[4] & 0x80 != 0 { 12 } else { 0 };
        }
        let year = self.decode(self.cmos[CENTURY]) * 100 + self.decode(self.cmos[9]);
        let days = days_from_civil(
            year,
            self.decode(self.cmos[8]).clamp(1, 12),
            self.decode(self.cmos[7]),
        );
        let secs = hour * 3600 + self.decode(self.cmos[2]) * 60 + self.decode(self.cmos[0]);
        self.base = days * 86_400 + secs - (now / SECOND) as i64;
    }

    pub fn read(&mut self, port: u16, now: u64) -> u8 {
        if port & 1 == 0 {
            return 0xff;
        }
        let i = usize::from(self.index);
        match i {
            0 | 2 | 4 | 6..=9 | CENTURY => self.refresh(now),
            REG_A => {
                let updating = self.cmos[REG_B] & SET == 0 && now % SECOND >= SECOND - UIP_NS;
                return self.cmos[REG_A] & 0x7f | if updating { 0x80 } else { 0 };
            }
            _ => {}
        }
        self.cmos[i]
    }

    pub fn write(&mut self, port: u16, val: u8, now: u64) {
        match port {
            0x70 => self.index = val & 0x7f,
            0x72 => self.index = val,
            _ => match usize::from(self.index) {
                i @ (0 | 2 | 4 | 6..=9 | CENTURY) => {
                    self.refresh(now);
                    self.cmos[i] = val;
                    if self.cmos[REG_B] & SET == 0 {
                        self.commit(now);
                    }
                }
                REG_A => self.cmos[REG_A] = val & 0x7f,
                REG_B => {
                    self.refresh(now);
                    let was_set = self.cmos[REG_B] & SET != 0;
                    self.cmos[REG_B] = val;
                    if was_set && val & SET == 0 {
                        self.commit(now);
                    }
                }
                0x0c | 0x0d => {} // read-only
                i => self.cmos[i] = val,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(r: &mut Rtc, i: u8, now: u64) -> u8 {
        r.write(0x70, i, now);
        r.read(0x71, now)
    }

    #[test]
    fn reports_bcd_host_time() {
        // 2026-12-30 14:38:49 UTC, a Wednesday: the reference trace's clock.
        let mut r = Rtc::new(1_798_641_529);
        let regs = [0, 2, 4, 6, 7, 8, 9, 0x7f].map(|i| get(&mut r, i, 0));
        assert_eq!(regs, [0x49, 0x38, 0x14, 0x04, 0x30, 0x12, 0x26, 0x20]);
        assert_eq!(get(&mut r, 0, 11 * SECOND), 0x00);
        assert_eq!(get(&mut r, 2, 11 * SECOND), 0x39);
    }

    #[test]
    fn guest_can_set_the_clock() {
        let mut r = Rtc::new(0);
        r.write(0x70, 0x0b, 0);
        r.write(0x71, SET | HOUR_24, 0);
        for (i, v) in [
            (0, 0x58),
            (2, 0x59),
            (4, 0x23),
            (7, 0x28),
            (8, 0x02),
            (9, 0x04),
            (0x7f, 0x20),
        ] {
            r.write(0x70, i, 0);
            r.write(0x71, v, 0);
        }
        r.write(0x70, 0x0b, 0);
        r.write(0x71, HOUR_24, 0);
        let now = 2 * SECOND;
        assert_eq!(
            [7, 8, 9, 4, 0].map(|i| get(&mut r, i, now)),
            [0x29, 0x02, 0x04, 0x00, 0x00],
            "2004 is a leap year"
        );
    }

    #[test]
    fn bank_two_port_reaches_all_bytes() {
        let mut r = Rtc::new(0);
        r.write(0x72, 0x91, 0);
        assert_eq!(r.read(0x71, 0), 0xaa);
    }
}
