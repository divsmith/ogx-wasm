//! Cascaded 8259 pair with ELCR, ported from QEMU `hw/intc/i8259.c` including
//! the Xbox change that IRR follows the line when it is deasserted.

#[derive(Default, Clone)]
struct I8259 {
    irr: u8,
    imr: u8,
    isr: u8,
    last_irr: u8,
    priority_add: u8,
    irq_base: u8,
    read_isr: bool,
    poll: bool,
    special_mask: bool,
    init_state: u8,
    auto_eoi: bool,
    rotate_on_auto_eoi: bool,
    special_fully_nested: bool,
    init4: bool,
    single: bool,
    elcr: u8,
    elcr_mask: u8,
    master: bool,
}

impl I8259 {
    fn set_irq(&mut self, line: u8, level: bool) {
        let mask = 1u8 << line;
        if self.elcr & mask != 0 {
            // level triggered
            if level {
                self.irr |= mask;
                self.last_irr |= mask;
            } else {
                self.irr &= !mask;
                self.last_irr &= !mask;
            }
        } else if level {
            if self.last_irr & mask == 0 {
                self.irr |= mask;
            }
            self.last_irr |= mask;
        } else {
            self.irr &= !mask;
            self.last_irr &= !mask;
        }
    }

    /// Priority (0 = highest) of the highest-priority bit in `mask`, or 8.
    fn priority(&self, mask: u8) -> u8 {
        (0..8u8)
            .find(|p| mask & (1 << ((p + self.priority_add) & 7)) != 0)
            .unwrap_or(8)
    }

    /// The line the chip would deliver now.
    fn pending(&self) -> Option<u8> {
        let priority = self.priority(self.irr & !self.imr);
        if priority == 8 {
            return None;
        }
        let mut mask = self.isr;
        if self.special_mask {
            mask &= !self.imr;
        }
        if self.special_fully_nested && self.master {
            mask &= !(1 << 2);
        }
        (priority < self.priority(mask)).then(|| (priority + self.priority_add) & 7)
    }

    fn intack(&mut self, line: u8) {
        if self.auto_eoi {
            if self.rotate_on_auto_eoi {
                self.priority_add = (line + 1) & 7;
            }
        } else {
            self.isr |= 1 << line;
        }
        // Level-triggered requests stay set while the line is high.
        if self.elcr & (1 << line) == 0 {
            self.irr &= !(1 << line);
        }
    }

    fn init_reset(&mut self) {
        let (elcr_mask, master, elcr) = (self.elcr_mask, self.master, self.elcr);
        *self = I8259 {
            elcr_mask,
            master,
            elcr,
            ..I8259::default()
        };
    }

    fn write(&mut self, addr: u8, val: u8) {
        if addr == 0 {
            if val & 0x10 != 0 {
                self.init_reset();
                self.init_state = 1;
                self.init4 = val & 1 != 0;
                self.single = val & 2 != 0;
            } else if val & 0x08 != 0 {
                if val & 0x04 != 0 {
                    self.poll = true;
                }
                if val & 0x02 != 0 {
                    self.read_isr = val & 1 != 0;
                }
                if val & 0x40 != 0 {
                    self.special_mask = (val >> 5) & 1 != 0;
                }
            } else {
                let cmd = val >> 5;
                match cmd {
                    0 | 4 => self.rotate_on_auto_eoi = cmd >> 2 != 0,
                    1 | 5 => {
                        let priority = self.priority(self.isr);
                        if priority != 8 {
                            let line = (priority + self.priority_add) & 7;
                            self.isr &= !(1 << line);
                            if cmd == 5 {
                                self.priority_add = (line + 1) & 7;
                            }
                        }
                    }
                    3 => self.isr &= !(1 << (val & 7)),
                    6 => self.priority_add = (val + 1) & 7,
                    7 => {
                        self.isr &= !(1 << (val & 7));
                        self.priority_add = (val + 1) & 7;
                    }
                    _ => {}
                }
            }
        } else {
            match self.init_state {
                0 => self.imr = val,
                1 => {
                    self.irq_base = val & 0xf8;
                    self.init_state = if self.single {
                        if self.init4 { 3 } else { 0 }
                    } else {
                        2
                    };
                }
                2 => self.init_state = if self.init4 { 3 } else { 0 },
                _ => {
                    self.special_fully_nested = (val >> 4) & 1 != 0;
                    self.auto_eoi = (val >> 1) & 1 != 0;
                    self.init_state = 0;
                }
            }
        }
    }

    fn read(&mut self, addr: u8) -> u8 {
        if self.poll {
            self.poll = false;
            return match self.pending() {
                Some(line) => {
                    self.intack(line);
                    line | 0x80
                }
                None => 0,
            };
        }
        if addr == 0 {
            if self.read_isr { self.isr } else { self.irr }
        } else {
            self.imr
        }
    }
}

pub struct Pic {
    chips: [I8259; 2],
    /// Output to the CPU, which samples it before every instruction.
    intr: bool,
}

impl Default for Pic {
    fn default() -> Self {
        let master = I8259 {
            master: true,
            elcr_mask: 0xf8,
            ..I8259::default()
        };
        let slave = I8259 {
            elcr_mask: 0xde,
            ..I8259::default()
        };
        Pic {
            chips: [master, slave],
            intr: false,
        }
    }
}

impl Pic {
    /// Bring the outputs up to date; called after every change.
    fn cascade(&mut self) {
        let level = self.chips[1].pending().is_some();
        self.chips[0].set_irq(2, level);
        self.intr = self.chips[0].pending().is_some();
    }

    pub fn set_irq(&mut self, irq: u8, level: bool) {
        self.chips[usize::from(irq >> 3)].set_irq(irq & 7, level);
        self.cascade();
    }

    /// `port` is 0x20, 0x21, 0xA0, 0xA1, 0x4D0 or 0x4D1.
    pub fn write(&mut self, port: u16, val: u8) {
        match port {
            0x4d0 | 0x4d1 => {
                let c = &mut self.chips[usize::from(port & 1)];
                c.elcr = val & c.elcr_mask;
            }
            _ => self.chips[usize::from(port >= 0xa0)].write((port & 1) as u8, val),
        }
        self.cascade();
    }

    pub fn read(&mut self, port: u16) -> u8 {
        let v = match port {
            0x4d0 | 0x4d1 => self.chips[usize::from(port & 1)].elcr,
            _ => self.chips[usize::from(port >= 0xa0)].read((port & 1) as u8),
        };
        self.cascade();
        v
    }

    #[inline]
    pub fn intr(&self) -> bool {
        self.intr
    }

    pub fn ack(&mut self) -> u8 {
        let vector = match self.chips[0].pending() {
            Some(2) => {
                let line = self.chips[1].pending();
                if let Some(l) = line {
                    self.chips[1].intack(l);
                }
                self.chips[0].intack(2);
                self.chips[1].irq_base + line.unwrap_or(7)
            }
            Some(line) => {
                self.chips[0].intack(line);
                self.chips[0].irq_base + line
            }
            None => self.chips[0].irq_base + 7,
        };
        self.cascade();
        vector
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(p: &mut Pic) {
        for (cmd, data, base, link) in [(0x20, 0x21, 0x30, 4), (0xa0, 0xa1, 0x38, 2)] {
            p.write(cmd, 0x11);
            p.write(data, base);
            p.write(data, link);
            p.write(data, 0x01);
        }
    }

    #[test]
    fn priority_cascade_and_eoi() {
        let mut p = Pic::default();
        program(&mut p);
        p.set_irq(14, true);
        p.set_irq(0, true);
        assert_eq!(p.ack(), 0x30);
        assert!(!p.intr(), "lower priority waits for EOI");
        p.write(0x20, 0x20);
        assert_eq!(p.ack(), 0x3e);
    }
}
