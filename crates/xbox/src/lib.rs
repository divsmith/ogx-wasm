//! The Xbox machine: memory map, MCPX ROM overlay, PCI and the devices the
//! boot path touches. Implements [`xbox_x86::Bus`].

mod nv2a;
mod pci;
mod pic;
mod pit;
mod serial;
mod smbus;

use std::collections::BTreeMap;
use std::io::Write;

use pci::{Device, Pci, Space};
use xbox_x86::Bus;

pub const RAM_SIZE: u32 = 64 * 1024 * 1024;
pub const MCPX_SIZE: usize = 512;
const FLASH_BASE: u32 = 0xff00_0000;
const TSC_HZ: u64 = 733_333_333;
const PM_TIMER_HZ: u64 = 3_375_000;

#[derive(Debug, PartialEq, Eq)]
pub enum RomError {
    McpxSize(usize),
    BiosSize(usize),
}

impl std::fmt::Display for RomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RomError::McpxSize(n) => write!(f, "MCPX ROM must be 512 bytes, got {n}"),
            RomError::BiosSize(n) => {
                write!(
                    f,
                    "BIOS size must be a non-zero multiple of 64 KiB up to 16 MiB, got {n}"
                )
            }
        }
    }
}

pub struct Machine {
    ram: Vec<u8>,
    flash: Vec<u8>,
    /// Writable copy of the flash with the MCPX ROM over its last 512 bytes.
    overlay: Vec<u8>,
    overlay_enabled: bool,
    pci: Pci,
    pci_address: u32,
    pic: pic::Pic,
    pit: pit::Pit,
    smbus: smbus::Smbus,
    serial: serial::SuperIo,
    nv2a: nv2a::Nv2a,
    pm: [u8; 256],
    field_pin: u8,
    cmos: [u8; 256],
    cmos_index: u8,
    system_control_a: u8,
    now_ns: u64,
    /// Optional sink for one line per port or MMIO access.
    trace: Option<Box<dyn Write>>,
    /// Accesses no device claimed, as (op, address) -> count.
    pub unhandled: BTreeMap<(&'static str, u32), u64>,
}

impl Machine {
    pub fn new(mcpx: &[u8], bios: &[u8]) -> Result<Self, RomError> {
        if mcpx.len() != MCPX_SIZE {
            return Err(RomError::McpxSize(mcpx.len()));
        }
        if bios.is_empty() || !bios.len().is_multiple_of(0x10000) || bios.len() > 0x100_0000 {
            return Err(RomError::BiosSize(bios.len()));
        }
        let mut overlay = bios.to_vec();
        let at = overlay.len() - MCPX_SIZE;
        overlay[at..].copy_from_slice(mcpx);
        let mut cmos = [0u8; 256];
        for (i, b) in cmos.iter_mut().enumerate() {
            if (0x10..0x70).contains(&i) || i >= 0x80 {
                *b = if i & 1 == 0 { 0x55 } else { 0xaa };
            }
        }
        cmos[0x0a] = 0x26;
        cmos[0x0b] = 0x02;
        cmos[0x0d] = 0x80;
        cmos[0x7f] = 0x20;
        Ok(Machine {
            ram: vec![0; RAM_SIZE as usize],
            flash: bios.to_vec(),
            overlay,
            overlay_enabled: true,
            pci: Pci::new(RAM_SIZE),
            pci_address: 0,
            pic: Default::default(),
            pit: Default::default(),
            smbus: Default::default(),
            serial: Default::default(),
            nv2a: Default::default(),
            pm: [0; 256],
            field_pin: 0,
            cmos,
            cmos_index: 0,
            system_control_a: 0,
            now_ns: 0,
            trace: None,
            unhandled: BTreeMap::new(),
        })
    }

    pub fn set_trace(&mut self, sink: Box<dyn Write>) {
        self.trace = Some(sink);
    }

    pub fn flush_trace(&mut self) -> std::io::Result<()> {
        self.trace.as_mut().map_or(Ok(()), |t| t.flush())
    }

    pub fn ram(&self) -> &[u8] {
        &self.ram
    }

    pub fn mcpx_disabled(&self) -> bool {
        !self.overlay_enabled
    }

    pub fn smc_challenge_response(&self) -> [Option<u8>; 2] {
        self.smbus.smc_response()
    }

    pub fn serial_output(&self) -> &[u8] {
        &self.serial.output
    }

    pub fn now_ns(&self) -> u64 {
        self.now_ns
    }

    /// Advance virtual time and deliver timer interrupts.
    pub fn advance(&mut self, ns: u64) {
        self.now_ns += ns;
        if self.pit.take_irq0(self.now_ns) {
            self.pic.set_irq(0, false);
            self.pic.set_irq(0, true);
        }
    }

    fn record(&mut self, op: &str, addr: u32, size: u8, value: u32) {
        if let Some(t) = self.trace.as_mut() {
            let value = value & (u32::MAX >> (32 - 8 * u32::from(size)));
            let width = usize::from(size) * 2;
            // A failed write surfaces at flush time.
            let _ = writeln!(t, "{op} {addr:08x} {size} {value:0width$x}");
        }
    }

    fn unhandled(&mut self, op: &'static str, addr: u32) {
        *self.unhandled.entry((op, addr)).or_insert(0) += 1;
    }

    /// Backing store for RAM and ROM addresses; `None` means a device access.
    /// The second value says whether writes stick.
    fn memory(&mut self, addr: u32, size: u8) -> Option<(&mut [u8], bool)> {
        let n = usize::from(size);
        let ram_at = if addr < RAM_SIZE {
            Some(addr)
        } else if let Some((Device::Nv2a, 1, offset)) = self.pci.decode(Space::Memory, addr) {
            Some(offset) // VRAM aperture aliases RAM
        } else {
            None
        };
        if let Some(at) = ram_at {
            let at = at as usize;
            return self.ram.get_mut(at..at + n).map(|s| (s, true));
        }
        if addr >= FLASH_BASE {
            let overlay_base = 0u32.wrapping_sub(self.overlay.len() as u32);
            if self.overlay_enabled && addr >= overlay_base {
                let at = (addr - overlay_base) as usize;
                return self.overlay.get_mut(at..at + n).map(|s| (s, true));
            }
            let at = (addr - FLASH_BASE) as usize % self.flash.len();
            return self.flash.get_mut(at..at + n).map(|s| (s, false));
        }
        None
    }

    fn device_read(&mut self, addr: u32, size: u8) -> u32 {
        match self.pci.decode(Space::Memory, addr) {
            Some((Device::Nv2a, 0, offset)) => {
                let pci = *self.pci.config_of(Device::Nv2a);
                self.nv2a.read(offset, size, RAM_SIZE, &pci, self.now_ns)
            }
            _ => {
                self.unhandled("mr", addr);
                0
            }
        }
    }

    fn device_write(&mut self, addr: u32, size: u8, value: u32) {
        match self.pci.decode(Space::Memory, addr) {
            Some((Device::Nv2a, 0, offset)) => self.nv2a.write(offset, size, value),
            _ => self.unhandled("mw", addr),
        }
    }

    fn pm_timer(&self) -> u32 {
        (u128::from(self.now_ns) * u128::from(PM_TIMER_HZ) / 1_000_000_000) as u32
    }

    /// One byte of an I/O port, or `None` if nothing decodes it.
    fn port_read(&mut self, port: u16) -> Option<u8> {
        Some(match port {
            0x20 | 0x21 | 0xa0 | 0xa1 | 0x4d0 | 0x4d1 => self.pic.read(port),
            0x40..=0x43 | 0x61 => self.pit.read(port, self.now_ns),
            0x70 | 0x72 => 0xff,
            0x71 | 0x73 => self.cmos[usize::from(self.cmos_index)],
            0x92 => self.system_control_a,
            _ => {
                if let Some(v) = self.serial.read(port) {
                    return Some(v);
                }
                match self.pci.decode(Space::Io, u32::from(port))? {
                    (Device::Smbus, _, offset) => self.smbus.read(offset as u16),
                    (Device::Lpc, _, offset @ 0x08..=0x0b) => {
                        self.pm_timer().to_le_bytes()[(offset - 8) as usize]
                    }
                    (Device::Lpc, _, 0xc0) => {
                        self.field_pin ^= 1;
                        self.field_pin << 5
                    }
                    (Device::Lpc, _, offset) => self.pm[offset as usize],
                    _ => return None,
                }
            }
        })
    }

    fn port_write(&mut self, port: u16, val: u8) -> bool {
        match port {
            0x20 | 0x21 | 0xa0 | 0xa1 | 0x4d0 | 0x4d1 => self.pic.write(port, val),
            0x40..=0x43 | 0x61 => self.pit.write(port, val, self.now_ns),
            0x70 | 0x72 => self.cmos_index = val & 0x7f | if port == 0x72 { 0x80 } else { 0 },
            0x71 | 0x73 => self.cmos[usize::from(self.cmos_index)] = val,
            0x80 => {} // POST code
            0x92 => self.system_control_a = val,
            0x2e | 0x2f => self.serial.config_write(port, val),
            _ => {
                if self.serial.write(port, val) {
                    return true;
                }
                match self.pci.decode(Space::Io, u32::from(port)) {
                    Some((Device::Smbus, _, offset)) => self.smbus.write(offset as u16, val),
                    Some((Device::Lpc, _, offset)) => self.pm[offset as usize] = val,
                    _ => return false,
                }
            }
        }
        true
    }
}

impl Bus for Machine {
    fn mem_read(&mut self, paddr: u32, size: u8) -> u32 {
        if let Some((bytes, _)) = self.memory(paddr, size) {
            let mut v = [0u8; 4];
            v[..bytes.len()].copy_from_slice(bytes);
            return u32::from_le_bytes(v);
        }
        let v = self.device_read(paddr, size);
        self.record("mr", paddr, size, v);
        v
    }

    fn mem_write(&mut self, paddr: u32, size: u8, value: u32) {
        if let Some((bytes, writable)) = self.memory(paddr, size) {
            if writable {
                let n = bytes.len();
                bytes.copy_from_slice(&value.to_le_bytes()[..n]);
            }
            return;
        }
        self.record("mw", paddr, size, value);
        self.device_write(paddr, size, value);
    }

    fn io_read(&mut self, port: u16, size: u8) -> u32 {
        let v = if port == 0xcf8 && size == 4 {
            self.pci_address
        } else if (0xcfc..=0xcff).contains(&port) {
            if self.pci_address & 0x8000_0000 != 0 {
                let offset = (self.pci_address as u8 & 0xfc) | (port as u8 & 3);
                self.pci.config_read(self.pci_address, offset, size)
            } else {
                u32::MAX
            }
        } else {
            let mut v = 0u32;
            for i in 0..u16::from(size) {
                let p = port.wrapping_add(i);
                let byte = self.port_read(p).unwrap_or_else(|| {
                    self.unhandled("ir", u32::from(p));
                    0xff
                });
                v |= u32::from(byte) << (8 * i);
            }
            v
        };
        let v = v & (u32::MAX >> (32 - 8 * u32::from(size)));
        self.record("ir", u32::from(port), size, v);
        v
    }

    fn io_write(&mut self, port: u16, size: u8, value: u32) {
        self.record("ow", u32::from(port), size, value);
        if port == 0xcf8 && size == 4 {
            self.pci_address = value;
        } else if (0xcfc..=0xcff).contains(&port) {
            if self.pci_address & 0x8000_0000 == 0 {
                return;
            }
            let offset = (self.pci_address as u8 & 0xfc) | (port as u8 & 3);
            let device = self.pci.config_write(self.pci_address, offset, size, value);
            // MCPX ROM disable: LPC bridge register 0x80, bit 1 (xemu matches exactly).
            if device == Some(Device::Lpc) && offset == 0x80 && value & 2 != 0 {
                self.overlay_enabled = false;
            }
        } else {
            for i in 0..u16::from(size) {
                let p = port.wrapping_add(i);
                if !self.port_write(p, (value >> (8 * i)) as u8) {
                    self.unhandled("ow", u32::from(p));
                }
            }
        }
    }

    fn tsc(&mut self) -> u64 {
        (u128::from(self.now_ns) * u128::from(TSC_HZ) / 1_000_000_000) as u64
    }

    fn irq_pending(&mut self) -> bool {
        self.pic.intr()
    }

    fn irq_ack(&mut self) -> u8 {
        self.pic.ack()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        let mut bios = vec![0x11; 0x40000];
        bios[0x3_fffc] = 0x22;
        Machine::new(&[0x33; 512], &bios).unwrap()
    }

    fn config_write(m: &mut Machine, bus: u32, slot: u32, reg: u32, size: u8, val: u32) {
        m.io_write(
            0xcf8,
            4,
            0x8000_0000 | bus << 16 | slot << 11 | (reg & 0xfc),
        );
        m.io_write(0xcfc + (reg & 3) as u16, size, val);
    }

    #[test]
    fn rejects_bad_roms() {
        assert_eq!(
            Machine::new(&[0; 511], &[0; 0x40000]).err(),
            Some(RomError::McpxSize(511))
        );
        assert_eq!(
            Machine::new(&[0; 512], &[0; 100]).err(),
            Some(RomError::BiosSize(100))
        );
    }

    #[test]
    fn mcpx_overlay_covers_reset_vector_until_disabled() {
        let mut m = machine();
        assert_eq!(m.mem_read(0xffff_fff0, 1), 0x33);
        assert_eq!(m.mem_read(0xfffc_0000, 1), 0x11);
        m.mem_write(0xfffc_0000, 1, 0x44);
        assert_eq!(m.mem_read(0xfffc_0000, 1), 0x44, "overlay is writable");
        config_write(&mut m, 0, 1, 0x80, 4, 2);
        assert!(m.mcpx_disabled());
        assert_eq!(m.mem_read(0xfffc_0000, 1), 0x11);
        assert_eq!(m.mem_read(0xffff_fffc, 1), 0x22);
    }

    #[test]
    fn bars_decode_only_when_enabled() {
        let mut m = machine();
        config_write(&mut m, 0, 1, 0, 4, 0); // IDs are read-only
        config_write(&mut m, 0, 30, 0x19, 1, 1); // AGP secondary bus
        config_write(&mut m, 1, 0, 0x10, 4, 0xfd00_0000);
        assert_eq!(m.mem_read(0xfd00_0000, 4), 0);
        config_write(&mut m, 1, 0, 0x04, 2, 0x0006);
        assert_eq!(m.mem_read(0xfd00_0000, 4), 0x02a0_00a3);
    }

    #[test]
    fn serial_captures_output() {
        let mut m = machine();
        for (i, v) in [
            (0x2e, 0x55),
            (0x2e, 0x07),
            (0x2f, 4),
            (0x2e, 0x60),
            (0x2f, 0x03),
            (0x2e, 0x61),
            (0x2f, 0xf8),
            (0x2e, 0x30),
            (0x2f, 1),
            (0x2e, 0xaa),
        ] {
            m.io_write(i, 1, v);
        }
        assert_eq!(m.io_read(0x3fd, 1), 0x60);
        m.io_write(0x3f8, 1, u32::from(b'X'));
        assert_eq!(m.serial_output(), b"X");
    }
}
