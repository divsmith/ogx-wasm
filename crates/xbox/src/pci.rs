//! PCI configuration space and BAR decoding for the MCPX and NV2A functions.
//! IDs and BAR sizes follow xemu (`plans/research/hardware-inventory.md` §3).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    HostBridge,
    MemoryController,
    Lpc,
    Smbus,
    Usb0,
    Usb1,
    Nic,
    Apu,
    Aci,
    Ide,
    Agp,
    Nv2a,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Io,
    Memory,
}

#[derive(Clone, Copy)]
pub struct Bar {
    pub index: u8,
    pub space: Space,
    pub size: u32,
    pub prefetch: bool,
}

pub struct Function {
    pub bus: u8,
    pub devfn: u8,
    pub device: Device,
    pub config: [u8; 256],
    wmask: [u8; 256],
    pub bars: Vec<Bar>,
}

impl Function {
    #[allow(clippy::too_many_arguments)]
    fn new(
        bus: u8,
        slot: u8,
        func: u8,
        device: Device,
        vendor: u16,
        id: u16,
        rev: u8,
        class: u16,
        bars: &[Bar],
    ) -> Self {
        let mut config = [0u8; 256];
        config[0..2].copy_from_slice(&vendor.to_le_bytes());
        config[2..4].copy_from_slice(&id.to_le_bytes());
        config[8] = rev;
        config[10..12].copy_from_slice(&class.to_le_bytes());
        let mut wmask = [0u8; 256];
        wmask[4] = 0x07;
        wmask[5] = 0x05;
        wmask[0x0c] = 0xff;
        wmask[0x0d] = 0xff;
        wmask[0x3c] = 0xff;
        wmask[0x40..].fill(0xff);
        for bar in bars {
            let at = 0x10 + usize::from(bar.index) * 4;
            let type_bits: u32 = match bar.space {
                Space::Io => 1,
                Space::Memory if bar.prefetch => 8,
                Space::Memory => 0,
            };
            config[at..at + 4].copy_from_slice(&type_bits.to_le_bytes());
            wmask[at..at + 4].copy_from_slice(&(!(bar.size - 1)).to_le_bytes());
        }
        Function {
            bus,
            devfn: (slot << 3) | func,
            device,
            config,
            wmask,
            bars: bars.to_vec(),
        }
    }

    fn get32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.config[at..at + 4].try_into().unwrap())
    }

    /// Base address of BAR `index` if the command register enables it.
    pub fn bar_base(&self, index: u8) -> Option<u32> {
        let bar = self.bars.iter().find(|b| b.index == index)?;
        let enable = if bar.space == Space::Io { 1 } else { 2 };
        if self.config[4] & enable == 0 {
            return None;
        }
        let base = self.get32(0x10 + usize::from(index) * 4) & !(bar.size - 1);
        (base != 0).then_some(base)
    }
}

pub struct Pci {
    pub functions: Vec<Function>,
}

impl Pci {
    pub fn new(ram_size: u32) -> Self {
        use Device::*;
        let io = |index, size| Bar {
            index,
            space: Space::Io,
            size,
            prefetch: false,
        };
        let mem = |index, size| Bar {
            index,
            space: Space::Memory,
            size,
            prefetch: false,
        };
        let vram = Bar {
            index: 1,
            space: Space::Memory,
            size: ram_size,
            prefetch: true,
        };
        const NV: u16 = 0x10de;
        let mut functions = vec![
            Function::new(0, 0, 0, HostBridge, NV, 0x02a5, 0xa1, 0x0600, &[]),
            Function::new(0, 0, 3, MemoryController, 0x1b36, 0x0005, 0, 0x00ff, &[]),
            Function::new(0, 1, 0, Lpc, NV, 0x01b2, 0xb2, 0x0601, &[io(0, 0x100)]),
            Function::new(0, 1, 1, Smbus, NV, 0x01b4, 0xb1, 0x0c05, &[io(1, 0x20)]),
            Function::new(0, 2, 0, Usb0, NV, 0x01c2, 0xb1, 0x0c03, &[mem(0, 0x100)]),
            Function::new(0, 3, 0, Usb1, NV, 0x01c2, 0xb1, 0x0c03, &[mem(0, 0x100)]),
            Function::new(
                0,
                4,
                0,
                Nic,
                NV,
                0x01c3,
                0xb1,
                0x0200,
                &[mem(0, 0x400), io(1, 8)],
            ),
            Function::new(0, 5, 0, Apu, NV, 0x01b0, 0xb1, 0x0401, &[mem(0, 0x80000)]),
            Function::new(0, 6, 0, Aci, NV, 0x01b1, 0xb1, 0x0401, &[mem(2, 0x1000)]),
            Function::new(0, 9, 0, Ide, NV, 0x01bc, 0xb1, 0x0101, &[io(4, 16)]),
            Function::new(0, 30, 0, Agp, NV, 0x01b7, 0xa1, 0x0604, &[]),
            Function::new(
                1,
                0,
                0,
                Nv2a,
                NV,
                0x02a0,
                0xa1,
                0x0300,
                &[mem(0, 0x100_0000), vram],
            ),
        ];
        for f in &mut functions {
            match f.device {
                HostBridge | Lpc => f.config[0x0e] = 0x80, // multifunction
                Ide => {
                    f.config[0x07] = 0x02; // medium DEVSEL
                    f.config[0x06] = 0x80; // fast back-to-back
                    f.config[0x09] = 0x80; // bus master
                }
                Usb0 | Usb1 => f.config[0x09] = 0x10, // OHCI
                Agp => {
                    f.config[0x0e] = 0x01; // bridge header
                    f.config[0x06] = 0xa0; // 66 MHz, fast back-to-back
                    f.config[0x1e] = 0xa0;
                    f.wmask[0x18..0x1c].fill(0xff);
                    f.wmask[0x1c..0x1e].fill(0xf0);
                    f.wmask[0x20..0x28]
                        .copy_from_slice(&[0xf0, 0xff, 0xf0, 0xff, 0xf0, 0xff, 0xf0, 0xff]);
                    f.wmask[0x3e] = 0xff;
                }
                _ => {}
            }
            if !matches!(f.device, HostBridge | MemoryController | Lpc | Ide | Agp) {
                f.config[0x3d] = 1; // INTA
            }
        }
        Pci { functions }
    }

    fn secondary_bus(&self) -> u8 {
        self.functions
            .iter()
            .find(|f| f.device == Device::Agp)
            .map_or(0, |f| f.config[0x19])
    }

    fn find(&self, bus: u8, devfn: u8) -> Option<usize> {
        let secondary = self.secondary_bus();
        let internal = if bus == 0 {
            0
        } else if bus == secondary {
            1
        } else {
            return None;
        };
        self.functions
            .iter()
            .position(|f| f.bus == internal && f.devfn == devfn)
    }

    pub fn config_read(&self, address: u32, offset: u8, size: u8) -> u32 {
        let Some(i) = self.find((address >> 16) as u8, (address >> 8) as u8) else {
            return u32::MAX >> (32 - 8 * u32::from(size));
        };
        let at = usize::from(offset);
        (0..usize::from(size)).fold(0, |v, n| {
            v | u32::from(self.functions[i].config[(at + n) & 0xff]) << (8 * n)
        })
    }

    /// Returns the written device so the machine can apply side effects.
    pub fn config_write(&mut self, address: u32, offset: u8, size: u8, val: u32) -> Option<Device> {
        let i = self.find((address >> 16) as u8, (address >> 8) as u8)?;
        let f = &mut self.functions[i];
        for n in 0..usize::from(size) {
            let at = (usize::from(offset) + n) & 0xff;
            let byte = (val >> (8 * n)) as u8;
            f.config[at] = (f.config[at] & !f.wmask[at]) | (byte & f.wmask[at]);
        }
        Some(f.device)
    }

    /// Which function's BAR decodes `addr`, as (device, BAR index, offset).
    pub fn decode(&self, space: Space, addr: u32) -> Option<(Device, u8, u32)> {
        self.functions.iter().find_map(|f| {
            f.bars.iter().filter(|b| b.space == space).find_map(|b| {
                let base = f.bar_base(b.index)?;
                let offset = addr.wrapping_sub(base);
                (offset < b.size).then_some((f.device, b.index, offset))
            })
        })
    }

    pub fn config_of(&self, device: Device) -> &[u8; 256] {
        &self
            .functions
            .iter()
            .find(|f| f.device == device)
            .expect("device exists")
            .config
    }
}
