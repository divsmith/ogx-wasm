//! PTIMER: a clock in units of 1/32 core-clock tick, with an alarm that repeats
//! whenever the low half of the time passes its value.

use crate::Interrupt;

const TIME_MASK: u64 = 0x1fff_ffff_ffff_ffe0;
const ALARM: u32 = 1;

pub struct Timer {
    pub interrupt: Interrupt,
    numerator: u32,
    denominator: u32,
    alarm: u64,
    /// Added to the free-running count, in ticks.
    offset: u64,
    core_hz: u64,
    /// When the enabled alarm next fires.
    deadline: u64,
}

impl Default for Timer {
    fn default() -> Self {
        Timer {
            interrupt: Interrupt::default(),
            numerator: 1,
            denominator: 1,
            alarm: 0,
            offset: 0,
            core_hz: 233_333_324,
            deadline: u64::MAX,
        }
    }
}

impl Timer {
    fn ticks(&self, now: u64) -> u64 {
        let core = u128::from(now) * u128::from(self.core_hz) / 1_000_000_000;
        (core * u128::from(self.denominator) / u128::from(self.numerator.max(1))) as u64
    }

    fn time(&self, now: u64) -> u64 {
        self.ticks(now).wrapping_add(self.offset) << 5 & TIME_MASK
    }

    fn set_time(&mut self, time: u64, now: u64) {
        self.offset = (time >> 5).wrapping_sub(self.ticks(now));
        self.schedule(now);
    }

    /// Time units until the alarm; zero once it has been passed.
    fn distance(&self, time: u64) -> u64 {
        let d = self.alarm.wrapping_sub(time) & TIME_MASK;
        if d > TIME_MASK >> 1 { 0 } else { d }
    }

    fn set_alarm(&mut self, time: u64, low: u32) {
        let low = u64::from(low & !31);
        let mut alarm = time & !0xffff_ffff | low;
        if low <= time & 0xffff_ffe0 {
            alarm += 1 << 32;
        }
        self.alarm = alarm & TIME_MASK;
    }

    /// Latch a passed alarm and move it to its next occurrence.
    fn check(&mut self, now: u64) {
        let time = self.time(now);
        if self.distance(time) == 0 {
            self.interrupt.pending |= ALARM;
            self.set_alarm(time, self.alarm as u32);
        }
    }

    fn schedule(&mut self, now: u64) {
        self.deadline = u64::MAX;
        if self.interrupt.enabled & ALARM == 0 || self.core_hz == 0 || self.denominator == 0 {
            return;
        }
        self.check(now);
        let ticks = u128::from(self.distance(self.time(now)).div_ceil(32));
        let core = (ticks * u128::from(self.numerator)).div_ceil(self.denominator.into());
        let ns = (core * 1_000_000_000).div_ceil(self.core_hz.into());
        self.deadline = now.saturating_add(u64::try_from(ns).unwrap_or(u64::MAX).max(1));
    }

    pub fn advance(&mut self, now: u64) {
        if now >= self.deadline {
            self.schedule(now);
        }
    }

    pub fn set_core_clock(&mut self, hz: u64, now: u64) {
        self.core_hz = hz;
        self.schedule(now);
    }

    pub fn read(&mut self, at: u32, now: u64) -> u32 {
        match at {
            0x100 => {
                self.check(now);
                self.schedule(now);
                self.interrupt.pending
            }
            0x140 => self.interrupt.enabled,
            0x200 => self.numerator,
            0x210 => self.denominator,
            0x400 => self.time(now) as u32,
            0x410 => (self.time(now) >> 32) as u32,
            0x420 => self.alarm as u32,
            _ => 0,
        }
    }

    pub fn write(&mut self, at: u32, val: u32, now: u64) {
        let time = self.time(now);
        match at {
            0x100 => self.interrupt.pending &= !val,
            0x140 => self.interrupt.enabled = val,
            0x200 => self.numerator = val,
            0x210 => self.denominator = val,
            0x400 => return self.set_time(time & !0xffff_ffff | u64::from(val & !31), now),
            0x410 => {
                let high = u64::from(val & 0x1fff_ffff) << 32;
                return self.set_time(high | time & 0xffff_ffff, now);
            }
            0x420 => self.set_alarm(time, val),
            _ => return,
        }
        if at != 0x100 {
            self.schedule(now);
        }
    }
}
