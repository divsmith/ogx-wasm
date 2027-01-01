//! The Xbox machine: memory map, MCPX ROM overlay, PCI and the devices the
//! boot path touches. Implements [`xbox_x86::Bus`].

mod acpi;
pub mod console;
pub mod disk;
pub mod eeprom;
mod ide;
mod ohci;
mod pci;
mod pic;
mod pit;
mod ram;
pub mod readahead;
mod rtc;
mod serial;
mod smbus;
mod usb;

use std::collections::BTreeMap;
use std::io::Write;

pub use ide::{DVD, HDD, IoOp, IoRequest};
use pci::{Device, Pci, Space};
pub use usb::GamepadState;
use xbox_x86::Bus;

pub const RAM_SIZE: u32 = 64 * 1024 * 1024;
pub const MCPX_SIZE: usize = 512;
const FLASH_BASE: u32 = 0xff00_0000;
const TSC_HZ: u64 = 733_333_333;
/// Port of the internal USB hub for each player, in the order of the sockets.
const PLAYER_PORTS: [usize; 4] = [2, 3, 0, 1];
/// PIC lines this file drives from level sources: not the PIT (0), the cascade
/// (2) or the IDE channel (14), which have their own paths.
const ROUTED_IRQS: u16 = 0xbffa;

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
    ram: ram::Ram,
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
    nv2a: xbox_nv2a::Nv2a,
    acpi: acpi::Acpi,
    rtc: rtc::Rtc,
    ide: ide::Ide,
    apu: xbox_apu::Apu,
    aci: xbox_apu::Ac97,
    usb: [ohci::Ohci; 2],
    /// Levels last driven onto the PIC by `sync_irqs`.
    irq_levels: u16,
    system_control_a: u8,
    now_ns: u64,
    /// Optional sink for one line per port or MMIO access.
    trace: Option<Box<dyn Write>>,
    traced: u64,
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
        let mut usb = [ohci::Ohci::new(), ohci::Ohci::new()];
        usb[0].attach(0, usb::Device::hub(4));
        Ok(Machine {
            ram: ram::Ram::new(RAM_SIZE),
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
            acpi: Default::default(),
            rtc: rtc::Rtc::new(0),
            ide: Default::default(),
            apu: Default::default(),
            aci: Default::default(),
            usb,
            irq_levels: 0,
            system_control_a: 0,
            now_ns: 0,
            trace: None,
            traced: 0,
            unhandled: BTreeMap::new(),
        })
    }

    pub fn set_trace(&mut self, sink: Box<dyn Write>) {
        self.trace = Some(sink);
    }

    pub fn flush_trace(&mut self) -> std::io::Result<()> {
        self.trace.as_mut().map_or(Ok(()), |t| t.flush())
    }

    pub fn nv2a(&self) -> &xbox_nv2a::Nv2a {
        &self.nv2a
    }

    /// Accesses written to the trace sink so far.
    pub fn traced(&self) -> u64 {
        self.traced
    }

    pub fn ram(&self) -> &[u8] {
        &self.ram.bytes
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
        self.ide.poll();
        self.apu.advance(self.now_ns, &mut self.ram);
        self.aci.advance(self.now_ns, &self.ram);
        if self.nv2a.advance(self.now_ns, &mut self.ram) {
            self.smbus.vblank();
        }
        for usb in &mut self.usb {
            usb.advance(self.now_ns, &mut self.ram);
        }
        self.sync_irqs();
    }

    /// Plug in or remove the gamepad of a player (0 to 3).
    pub fn connect_gamepad(&mut self, player: usize, connected: bool) {
        // A gamepad sits on port 1 of the hub inside the controller.
        let device = connected.then(|| {
            let mut hub = usb::Device::hub(3);
            hub.plug(0, Some(usb::Device::gamepad()));
            hub
        });
        let (Some(&port), Some(root)) = (PLAYER_PORTS.get(player), self.usb[0].device(0)) else {
            return;
        };
        if root.plug(port, device) {
            self.usb[0].wake(0);
        }
        self.sync_irqs();
    }

    fn gamepad(&mut self, player: usize) -> Option<&mut usb::Device> {
        let port = *PLAYER_PORTS.get(player)?;
        self.usb[0].device(0)?.child(port)?.child(0)
    }

    pub fn set_gamepad(&mut self, player: usize, input: GamepadState) {
        if let Some(g) = self.gamepad(player) {
            g.set_input(input);
        }
    }

    /// Left and right motor strength of a player's gamepad.
    pub fn rumble(&mut self, player: usize) -> [u16; 2] {
        self.gamepad(player).map_or([0; 2], |g| g.rumble())
    }

    /// Set the wall clock, in seconds since 1970, for virtual time zero.
    pub fn set_wall_clock(&mut self, unix_time: i64) {
        self.rtc.set_base(unix_time);
    }

    pub fn eeprom(&self) -> &[u8; eeprom::SIZE] {
        self.smbus.eeprom()
    }

    pub fn set_eeprom(&mut self, image: &[u8; eeprom::SIZE]) {
        self.smbus.set_eeprom(image);
    }

    pub fn attach_hdd(&mut self, bytes: u64) {
        self.ide.attach_hdd(bytes);
    }

    pub fn insert_disc(&mut self, bytes: u64) {
        self.ide.insert_disc(bytes);
        self.smbus.insert_disc();
    }

    /// Storage work queued since the last call. Finish each request with
    /// [`Machine::io_complete`], between CPU slices.
    pub fn take_io_requests(&mut self) -> Vec<IoRequest> {
        self.ide.take_requests()
    }

    /// Finish a request: read data, an empty vector for other operations, or an
    /// error. Requests the guest has since cancelled are ignored.
    pub fn io_complete(&mut self, id: u32, result: Result<Vec<u8>, ()>) {
        self.ide.complete(id, result, &mut self.ram);
        self.sync_irqs();
    }

    /// Drive the PIC from the devices' current interrupt levels through the
    /// routing the guest programmed into the LPC bridge.
    fn sync_irqs(&mut self) {
        let lpc = self.pci.config_of(Device::Lpc);
        let mut levels = 0u16;
        let mut drive = |irq: u8, level: bool| {
            if level && (1..16).contains(&irq) {
                levels |= 1 << irq;
            }
        };
        drive(lpc[0x64], self.acpi.sci(self.now_ns));
        drive(lpc[0x65], self.smbus.irq());
        // Internal PCI devices: a routing nibble each, in the bridge's own order.
        let slots = u32::from_le_bytes([lpc[0x6c], lpc[0x6d], lpc[0x6e], lpc[0x6f]]);
        let slot = |n: u32| (slots >> (4 * n) & 15) as u8;
        drive(slot(0), self.usb[0].irq());
        drive(slot(1), self.usb[1].irq());
        drive(slot(3), self.apu.irq());
        drive(slot(4), self.aci.irq());
        drive(lpc[0x6a], self.nv2a.irq());
        levels &= ROUTED_IRQS;
        let changed = levels ^ self.irq_levels;
        self.irq_levels = levels;
        for irq in (0..16).filter(|i| changed >> i & 1 != 0) {
            self.pic.set_irq(irq, levels >> irq & 1 != 0);
        }
        let (level, dropped) = self.ide.take_irq();
        if dropped {
            self.pic.set_irq(14, false);
        }
        self.pic.set_irq(14, level);
    }

    /// Ports whose behaviour depends on the access size: the IDE channel and its
    /// bus-master registers. `None` means the port is handled byte by byte.
    fn sized_read(&mut self, port: u16, size: u8) -> Option<u32> {
        match (port, size) {
            (0x1f0, 2 | 4) => return Some(self.ide.read_data(size.into())),
            (0x1f0..=0x1f7, 1) => return Some(self.ide.read(port & 7).into()),
            (0x3f6, 1) => return Some(self.ide.alt_status().into()),
            _ => {}
        }
        match self.pci.decode(Space::Io, port.into())? {
            (Device::Ide, _, offset) => Some(self.ide.bm_read(offset, size)),
            _ => None,
        }
    }

    fn sized_write(&mut self, port: u16, size: u8, value: u32) -> bool {
        match (port, size) {
            (0x1f0, 2 | 4) => self.ide.write_data(size.into(), value, &mut self.ram),
            (0x1f0..=0x1f7, 1) => self.ide.write(port & 7, value as u8, &mut self.ram),
            (0x3f6, 1) => self.ide.write_control(value as u8),
            _ => match self.pci.decode(Space::Io, port.into()) {
                Some((Device::Ide, _, offset)) => {
                    self.ide.bm_write(offset, size, value, &mut self.ram);
                }
                _ => return false,
            },
        }
        true
    }

    fn record(&mut self, op: &str, addr: u32, size: u8, value: u32) {
        if let Some(t) = self.trace.as_mut() {
            self.traced += 1;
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
            return self.ram.bytes.get_mut(at..at + n).map(|s| (s, true));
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
            Some((Device::Apu, _, offset)) => self.apu.read(offset),
            Some((Device::Aci, _, offset)) => self.aci.read(offset, size),
            Some((Device::Usb0, _, offset)) => self.usb[0].read(offset, self.now_ns),
            Some((Device::Usb1, _, offset)) => self.usb[1].read(offset, self.now_ns),
            _ => {
                self.unhandled("mr", addr);
                0
            }
        }
    }

    fn device_write(&mut self, addr: u32, size: u8, value: u32) {
        match self.pci.decode(Space::Memory, addr) {
            Some((Device::Nv2a, 0, offset)) => self.nv2a.write(offset, size, value, self.now_ns),
            Some((Device::Apu, _, offset)) => self.apu.write(offset, value, &mut self.ram),
            Some((Device::Aci, _, offset)) => self.aci.write(offset, size, value, &self.ram),
            Some((Device::Usb0, _, offset)) => self.usb[0].write(offset, value, self.now_ns),
            Some((Device::Usb1, _, offset)) => self.usb[1].write(offset, value, self.now_ns),
            _ => self.unhandled("mw", addr),
        }
        self.sync_irqs();
    }

    /// One byte of an I/O port, or `None` if nothing decodes it.
    fn port_read(&mut self, port: u16) -> Option<u8> {
        Some(match port {
            0x20 | 0x21 | 0xa0 | 0xa1 | 0x4d0 | 0x4d1 => self.pic.read(port),
            0x40..=0x43 | 0x61 => self.pit.read(port, self.now_ns),
            0x70..=0x73 => self.rtc.read(port, self.now_ns),
            0x92 => self.system_control_a,
            _ => {
                if let Some(v) = self.serial.read(port) {
                    return Some(v);
                }
                match self.pci.decode(Space::Io, u32::from(port))? {
                    (Device::Smbus, _, offset) => self.smbus.read(offset as u16),
                    (Device::Lpc, _, offset) => return self.acpi.read(offset, self.now_ns),
                    _ => return None,
                }
            }
        })
    }

    fn port_write(&mut self, port: u16, val: u8) -> bool {
        match port {
            0x20 | 0x21 | 0xa0 | 0xa1 | 0x4d0 | 0x4d1 => self.pic.write(port, val),
            0x40..=0x43 | 0x61 => self.pit.write(port, val, self.now_ns),
            0x70..=0x73 => self.rtc.write(port, val, self.now_ns),
            0x80 => {} // POST code
            0x92 => self.system_control_a = val,
            0x2e | 0x2f => self.serial.config_write(port, val),
            _ => {
                if self.serial.write(port, val) {
                    return true;
                }
                match self.pci.decode(Space::Io, u32::from(port)) {
                    Some((Device::Smbus, _, offset)) => self.smbus.write(offset as u16, val),
                    Some((Device::Lpc, _, offset)) => {
                        return self.acpi.write(offset, val, self.now_ns);
                    }
                    _ => return false,
                }
            }
        }
        true
    }
}

impl Bus for Machine {
    #[inline]
    fn mem_read(&mut self, paddr: u32, size: u8) -> u32 {
        if let Some(v) = self.ram.get(paddr, size) {
            return v;
        }
        if let Some((bytes, _)) = self.memory(paddr, size) {
            let mut v = [0u8; 4];
            v[..bytes.len()].copy_from_slice(bytes);
            return u32::from_le_bytes(v);
        }
        let v = self.device_read(paddr, size);
        self.record("mr", paddr, size, v);
        v
    }

    #[inline]
    fn code(&mut self, paddr: u32) -> Option<[u8; 16]> {
        self.ram.bytes.get(paddr as usize..)?.first_chunk().copied()
    }

    #[inline]
    fn mem_write(&mut self, paddr: u32, size: u8, value: u32) {
        if self.ram.set(paddr, size, value) {
            return;
        }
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
        } else if let Some(v) = self.sized_read(port, size) {
            v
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
        self.sync_irqs();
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
        } else if !self.sized_write(port, size, value) {
            for i in 0..u16::from(size) {
                let p = port.wrapping_add(i);
                if !self.port_write(p, (value >> (8 * i)) as u8) {
                    self.unhandled("ow", u32::from(p));
                }
            }
        }
        self.sync_irqs();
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
