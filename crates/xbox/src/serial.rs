//! LPC47M157 Super-I/O (config ports 0x2E/0x2F) with a transmit-only view of a
//! 16550 COM port, after xemu `lpc47m157.c`. Absent in a retail console; our
//! test programs use it for output.

#[derive(Default)]
pub struct SuperIo {
    config_mode: bool,
    index: u8,
    device: u8,
    base: [u16; 2],
    active: [bool; 2],
    scratch: [u8; 8],
    pub output: Vec<u8>,
}

impl SuperIo {
    fn port_index(&self) -> Option<usize> {
        match self.device {
            4 => Some(0),
            5 => Some(1),
            _ => None,
        }
    }

    pub fn config_write(&mut self, port: u16, val: u8) {
        if port == 0x2e {
            match val {
                0x55 => self.config_mode = true,
                0xaa => self.config_mode = false,
                _ => self.index = val,
            }
            return;
        }
        if !self.config_mode {
            return;
        }
        match (self.index, self.port_index()) {
            (0x07, _) => self.device = val,
            (0x60, Some(i)) => self.base[i] = (self.base[i] & 0x00ff) | (u16::from(val) << 8),
            (0x61, Some(i)) => self.base[i] = (self.base[i] & 0xff00) | u16::from(val),
            (0x30, Some(i)) => self.active[i] = val & 1 != 0,
            _ => {}
        }
    }

    fn register(&self, port: u16) -> Option<u16> {
        (0..2).find_map(|i| {
            let off = port.wrapping_sub(self.base[i]);
            (self.active[i] && off < 8).then_some(off)
        })
    }

    pub fn read(&self, port: u16) -> Option<u8> {
        Some(match self.register(port)? {
            5 => 0x60, // transmitter empty
            r => self.scratch[usize::from(r)],
        })
    }

    pub fn write(&mut self, port: u16, val: u8) -> bool {
        let Some(r) = self.register(port) else {
            return false;
        };
        // Offset 0 is the divisor latch while LCR.DLAB is set.
        if r == 0 && self.scratch[3] & 0x80 == 0 {
            self.output.push(val);
        } else {
            self.scratch[usize::from(r)] = val;
        }
        true
    }
}
