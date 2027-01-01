//! MCPX (AMD-756 style) SMBus host and the devices behind it, ported from xemu
//! `amd_smbus.c`, `smbus_xbox_smc.c`, `smbus_cx25871.c`, `smbus_adm1032.c`.

struct Smc {
    cmd: u8,
    version_index: usize,
    scratch: u8,
    error: u8,
    int_status: u8,
    tray: u8,
    av_pack: u8,
    /// Challenge response bytes as written, for diagnostics.
    response: [Option<u8>; 2],
}

struct RegFile {
    cmd: u8,
    regs: [u8; 256],
}

pub struct Smbus {
    status: u8,
    control: u8,
    address: u8,
    data: [u8; 2],
    command: u8,
    block: [u8; 32],
    block_index: usize,
    irq: bool,
    smc: Smc,
    encoder: RegFile,
    eeprom: RegFile,
    temp_cmd: u8,
}

const SMC: u8 = 0x10;
const ENCODER: u8 = 0x45;
const TEMPERATURE: u8 = 0x4c;
const EEPROM: u8 = 0x54;

impl Default for Smbus {
    fn default() -> Self {
        Smbus {
            status: 0,
            control: 0,
            address: 0,
            data: [0; 2],
            command: 0,
            block: [0; 32],
            block_index: 0,
            irq: false,
            smc: Smc {
                cmd: 0,
                version_index: 0,
                scratch: 0,
                error: 0,
                // No disc: tray closed and empty.
                int_status: 0x02,
                tray: 0x40,
                av_pack: 0x01,
                response: [None; 2],
            },
            encoder: RegFile {
                cmd: 0,
                regs: [0; 256],
            },
            eeprom: RegFile {
                cmd: 0,
                regs: [0; 256],
            },
            temp_cmd: 0,
        }
    }
}

impl Smbus {
    pub fn smc_response(&self) -> [Option<u8>; 2] {
        self.smc.response
    }

    /// The video encoder counts fields in the low bits of register 6.
    pub fn vblank(&mut self) {
        let r = &mut self.encoder.regs[6];
        *r = *r & 0xf0 | r.wrapping_add(1) & 0x0f;
    }

    /// Interrupt level (the LPC bridge routes it).
    pub fn irq(&self) -> bool {
        self.irq
    }

    pub fn eeprom(&self) -> &[u8; 256] {
        &self.eeprom.regs
    }

    pub fn set_eeprom(&mut self, image: &[u8; 256]) {
        self.eeprom.regs = *image;
    }

    pub fn insert_disc(&mut self) {
        self.smc.tray = 0x60;
    }

    fn present(addr: u8) -> bool {
        matches!(addr, SMC | ENCODER | TEMPERATURE | EEPROM)
    }

    /// An SMBus write: command byte followed by zero or more data bytes.
    fn send(&mut self, addr: u8, cmd: u8, data: &[u8]) {
        match addr {
            SMC => {
                self.smc.cmd = cmd;
                if let Some(&v) = data.first() {
                    match cmd {
                        0x01 => self.smc.version_index = usize::from(v),
                        0x0e => self.smc.error = v,
                        0x1b => self.smc.scratch = v,
                        0x20 | 0x21 => self.smc.response[usize::from(cmd & 1)] = Some(v),
                        _ => {}
                    }
                }
            }
            ENCODER | EEPROM => {
                let f = if addr == ENCODER {
                    &mut self.encoder
                } else {
                    &mut self.eeprom
                };
                f.cmd = cmd;
                for (i, &b) in data.iter().enumerate() {
                    if let Some(r) = f.regs.get_mut(usize::from(cmd) + i) {
                        *r = b;
                    }
                }
            }
            TEMPERATURE => self.temp_cmd = cmd,
            _ => {}
        }
    }

    fn receive(&mut self, addr: u8) -> u8 {
        match addr {
            SMC => {
                let cmd = self.smc.cmd;
                self.smc.cmd = cmd.wrapping_add(1);
                match cmd {
                    0x01 => {
                        let v = b"P01"[self.smc.version_index % 3];
                        self.smc.version_index = self.smc.version_index.wrapping_add(1);
                        v
                    }
                    0x03 => self.smc.tray,
                    0x04 => self.smc.av_pack,
                    0x0f => self.smc.error,
                    0x11 => std::mem::take(&mut self.smc.int_status),
                    0x1b => self.smc.scratch,
                    0x1c => 0x52,
                    0x1d => 0x72,
                    0x1e => 0xea,
                    0x1f => 0x46,
                    _ => 0,
                }
            }
            ENCODER | EEPROM => {
                let f = if addr == ENCODER {
                    &mut self.encoder
                } else {
                    &mut self.eeprom
                };
                let v = f.regs[usize::from(f.cmd)];
                f.cmd = f.cmd.wrapping_add(1);
                v
            }
            TEMPERATURE => {
                let cmd = self.temp_cmd;
                self.temp_cmd = cmd.wrapping_add(1);
                if cmd <= 1 { 50 } else { 0 }
            }
            _ => 0xff,
        }
    }

    fn transaction(&mut self) {
        let read = self.address & 1 != 0;
        let addr = self.address >> 1;
        let protocol = self.control & 7;
        if !Self::present(addr) || protocol == 4 || protocol > 5 {
            self.status |= 0x04; // protocol error
            return;
        }
        let cmd = self.command;
        match (protocol, read) {
            (0, _) => {}
            (1, true) => self.data[0] = self.receive(addr),
            (1, false) => self.send(addr, cmd, &[]),
            (2, true) => {
                self.send(addr, cmd, &[]);
                self.data[0] = self.receive(addr);
            }
            (2, false) => self.send(addr, cmd, &[self.data[0]]),
            (3, true) => {
                self.send(addr, cmd, &[]);
                self.data = [self.receive(addr), self.receive(addr)];
            }
            (3, false) => self.send(addr, cmd, &[self.data[0], self.data[1]]),
            (5, true) => {
                self.send(addr, cmd, &[]);
                let n = usize::from(self.receive(addr)).min(32);
                for i in 0..n {
                    self.block[i] = self.receive(addr);
                }
                self.data[0] = n as u8;
            }
            (5, false) => {
                let n = usize::from(self.data[0]).min(32);
                let mut payload = vec![self.data[0]];
                payload.extend_from_slice(&self.block[..n]);
                self.send(addr, cmd, &payload);
            }
            _ => unreachable!(),
        }
        self.status |= 0x10; // cycle complete
    }

    pub fn write(&mut self, offset: u16, val: u8) {
        match offset {
            0x0 => {
                // Clearing a flag that is not set re-raises the interrupt.
                self.irq = self.control & 0x10 != 0 && val & 0x37 & !self.status != 0;
                self.status = if val & 0x37 != 0 { 0 } else { 0x10 };
                self.block_index = 0;
            }
            0x2 => {
                self.control = val;
                if val & 0x20 != 0 {
                    self.status |= 0x01;
                }
                if val & 0x08 != 0 {
                    self.transaction();
                    if val & 0x10 != 0 && self.status != 0 {
                        self.irq = true;
                    }
                }
            }
            0x4 => self.address = val,
            0x6 => self.data[0] = val,
            0x7 => self.data[1] = val,
            0x8 => self.command = val,
            0x9 => {
                self.block[self.block_index] = val;
                self.block_index = (self.block_index + 1) % 32;
            }
            _ => {}
        }
    }

    pub fn read(&mut self, offset: u16) -> u8 {
        match offset {
            0x0 => self.status,
            0x2 => self.control & 0x1f,
            0x4 => self.address,
            0x6 => self.data[0],
            0x7 => self.data[1],
            0x8 => self.command,
            0x9 => {
                let v = self.block[self.block_index];
                self.block_index = (self.block_index + 1) % 32;
                v
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smc_challenge_is_nonzero() {
        let mut s = Smbus::default();
        for (reg, want) in [(0x1c, 0x52), (0x1d, 0x72), (0x1e, 0xea), (0x1f, 0x46)] {
            s.write(0, 0x10);
            s.write(4, 0x21);
            s.write(8, reg);
            s.write(2, 0x0a);
            assert_eq!(s.read(0) & 0x10, 0x10);
            assert_eq!(s.read(6), want);
        }
    }
}
