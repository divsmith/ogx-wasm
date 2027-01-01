//! USB devices: the hubs and the gamepad, ported from xemu
//! `hw/usb/{core,desc,dev-hub}.c` and `hw/xbox/xid*.c`.
//!
//! Every transfer finishes at once. Memory units and headsets are not modelled.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pid {
    Setup,
    Out,
    In,
}

/// Why a transfer moved no data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fail {
    Nak,
    Stall,
    /// The device had more to send than the host allowed.
    Babble,
}

/// Buttons and sticks, in the layout of the gamepad's input report.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct GamepadState {
    /// D-pad up, down, left, right, Start, Back, left and right stick click,
    /// from bit 0.
    pub buttons: u16,
    /// A, B, X, Y, black, white, left and right trigger.
    pub analog: [u8; 8],
    /// Left X and Y, right X and Y.
    pub sticks: [i16; 4],
}

const INPUT_REPORT: usize = 20;
const OUTPUT_REPORT: usize = 6;

#[derive(Default)]
struct Gamepad {
    input: GamepadState,
    rumble: [u16; 2],
}

impl Gamepad {
    fn report(&self) -> Vec<u8> {
        let mut r = vec![0, INPUT_REPORT as u8];
        r.extend(self.input.buttons.to_le_bytes());
        r.extend(self.input.analog);
        for axis in self.input.sticks {
            r.extend(axis.to_le_bytes());
        }
        r
    }

    fn output(&mut self, data: &[u8]) {
        if let &[_, _, a, b, c, d, ..] = data {
            self.rumble = [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])];
        }
    }

    fn control(&mut self, s: &Setup, data: &[u8]) -> Result<Vec<u8>, Fail> {
        let capabilities = |len: usize| {
            let mut r = vec![0xff; len];
            r[0] = 0;
            r[1] = len as u8;
            r
        };
        match (s.request, s.value) {
            (0xa101, 0x0100) if usize::from(s.length) <= INPUT_REPORT => Ok(self.report()),
            (0x2109, 0x0200) if usize::from(s.length) == OUTPUT_REPORT => {
                self.output(data);
                Ok(Vec::new())
            }
            // XID descriptor: a gamepad, 20-byte input and 6-byte output reports.
            (0xc106, 0x4200) => Ok(vec![
                0x10, 0x42, 0, 1, 1, 1, 20, 6, 255, 255, 255, 255, 255, 255, 255, 255,
            ]),
            (0xc101, 0x0100) => Ok(capabilities(INPUT_REPORT)),
            (0xc101, 0x0200) => Ok(capabilities(OUTPUT_REPORT)),
            _ => Err(Fail::Stall),
        }
    }
}

const CONNECTION: u16 = 1;
const ENABLE: u16 = 2;
const SUSPEND: u16 = 4;
const RESET: u16 = 0x10;
const POWER: u16 = 0x100;
/// Status bits whose changes are reported.
const REPORTED: u16 = 0x1f;

#[derive(Default)]
struct HubPort {
    status: u16,
    change: u16,
    device: Option<Box<Device>>,
}

impl HubPort {
    fn set(&mut self, bits: u16) {
        self.change |= !self.status & bits & REPORTED;
        self.status |= bits;
    }

    fn clear(&mut self, bits: u16) {
        self.change |= self.status & bits & REPORTED;
        self.status &= !bits;
    }
}

struct Hub {
    ports: Vec<HubPort>,
}

impl Hub {
    fn reset(&mut self) {
        for p in &mut self.ports {
            p.status = POWER;
            p.change = 0;
            if p.device.is_some() {
                p.set(CONNECTION);
            }
        }
    }

    /// One bit per changed port, from bit 1.
    fn changes(&self) -> u32 {
        (1..)
            .zip(&self.ports)
            .filter(|(_, p)| p.change != 0)
            .fold(0, |v, (n, _)| v | 1 << n)
    }

    fn port(&mut self, index: u16) -> Result<&mut HubPort, Fail> {
        usize::from(index)
            .checked_sub(1)
            .and_then(|i| self.ports.get_mut(i))
            .ok_or(Fail::Stall)
    }

    fn control(&mut self, s: &Setup) -> Result<Vec<u8>, Fail> {
        match s.request {
            0x0201 if s.value == 0 && s.index != 0x81 => return Err(Fail::Stall),
            0x0201 => {}
            0xa000 => return Ok(vec![0; 4]),
            0xa300 => {
                let p = self.port(s.index)?;
                let (s, c) = (p.status.to_le_bytes(), p.change.to_le_bytes());
                return Ok(vec![s[0], s[1], c[0], c[1]]);
            }
            0x2003 | 0x2001 if s.value < 2 => {}
            0x2303 => {
                let p = self.port(s.index)?;
                match s.value {
                    2 => p.status |= SUSPEND,
                    4 => {
                        p.set(RESET);
                        p.clear(RESET);
                        if let Some(d) = &mut p.device {
                            d.reset();
                            p.set(ENABLE);
                        }
                    }
                    8 => {} // ports are always powered
                    _ => return Err(Fail::Stall),
                }
            }
            0x2301 => {
                let p = self.port(s.index)?;
                match s.value {
                    1 => p.status &= !ENABLE,
                    2 => p.clear(SUSPEND),
                    8 => {}
                    16..=20 => p.change &= !(1 << (s.value - 16)),
                    _ => return Err(Fail::Stall),
                }
            }
            0xa006 => {
                let n = self.ports.len();
                let mut d = vec![0, 0x29, n as u8, 0x0a, 0, 1, 0];
                d.resize(7 + (n + 1).div_ceil(8), 0); // all ports removable
                d.resize(d.len() + n.div_ceil(8), 0xff);
                d[0] = d.len() as u8;
                return Ok(d);
            }
            _ => return Err(Fail::Stall),
        }
        Ok(Vec::new())
    }
}

enum Kind {
    Hub(Hub),
    Gamepad(Gamepad),
}

#[derive(Default)]
struct Setup {
    /// bmRequestType in the high byte, bRequest in the low byte.
    request: u16,
    value: u16,
    index: u16,
    length: u16,
}

impl Setup {
    fn parse(b: &[u8; 8]) -> Self {
        Setup {
            request: u16::from_be_bytes([b[0], b[1]]),
            value: u16::from_le_bytes([b[2], b[3]]),
            index: u16::from_le_bytes([b[4], b[5]]),
            length: u16::from_le_bytes([b[6], b[7]]),
        }
    }

    fn to_host(&self) -> bool {
        self.request & 0x8000 != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Data,
    Ack,
}

pub struct Device {
    address: u8,
    configuration: u8,
    remote_wakeup: bool,
    stage: Stage,
    setup: Setup,
    /// Data stage of the current control transfer, and how far it has got.
    data: Vec<u8>,
    done: usize,
    kind: Kind,
}

impl Device {
    fn new(kind: Kind) -> Self {
        let mut d = Device {
            address: 0,
            configuration: 0,
            remote_wakeup: false,
            stage: Stage::Idle,
            setup: Setup::default(),
            data: Vec::new(),
            done: 0,
            kind,
        };
        d.reset();
        d
    }

    pub fn hub(ports: usize) -> Self {
        Device::new(Kind::Hub(Hub {
            ports: (0..ports).map(|_| HubPort::default()).collect(),
        }))
    }

    pub fn gamepad() -> Self {
        Device::new(Kind::Gamepad(Gamepad::default()))
    }

    pub fn reset(&mut self) {
        self.address = 0;
        self.configuration = 0;
        self.remote_wakeup = false;
        self.stage = Stage::Idle;
        if let Kind::Hub(h) = &mut self.kind {
            h.reset();
        }
    }

    /// Plug a device into a hub port (from 0), or unplug what is there.
    /// Returns whether the hub wants to wake the host.
    pub fn plug(&mut self, port: usize, device: Option<Device>) -> bool {
        let Kind::Hub(h) = &mut self.kind else {
            return false;
        };
        let Some(p) = h.ports.get_mut(port) else {
            return false;
        };
        p.clear(CONNECTION | ENABLE | SUSPEND);
        p.device = device.map(Box::new);
        if p.device.is_some() {
            p.set(CONNECTION);
        }
        self.remote_wakeup
    }

    pub fn child(&mut self, port: usize) -> Option<&mut Device> {
        match &mut self.kind {
            Kind::Hub(h) => h.ports.get_mut(port)?.device.as_deref_mut(),
            Kind::Gamepad(_) => None,
        }
    }

    pub fn set_input(&mut self, input: GamepadState) {
        if let Kind::Gamepad(g) = &mut self.kind {
            g.input = input;
        }
    }

    /// Left and right motor strength last asked for.
    pub fn rumble(&self) -> [u16; 2] {
        match &self.kind {
            Kind::Gamepad(g) => g.rumble,
            Kind::Hub(_) => [0; 2],
        }
    }

    /// The device that answers to `address`: this one, or one behind an enabled port.
    pub fn find(&mut self, address: u8) -> Option<&mut Device> {
        if self.address == address {
            return Some(self);
        }
        let Kind::Hub(h) = &mut self.kind else {
            return None;
        };
        h.ports
            .iter_mut()
            .filter(|p| p.status & ENABLE != 0)
            .find_map(|p| p.device.as_mut()?.find(address))
    }

    /// Handle one packet. `out` is what the host sends; for IN the reply is at
    /// most `max` bytes.
    pub fn packet(
        &mut self,
        pid: Pid,
        endpoint: u8,
        out: &[u8],
        max: usize,
    ) -> Result<Vec<u8>, Fail> {
        if endpoint == 0 {
            return match pid {
                Pid::Setup => self.token_setup(out).map(|()| Vec::new()),
                Pid::In => self.token_in(max),
                Pid::Out => self.token_out(out).map(|()| Vec::new()),
            };
        }
        let reply = match (&mut self.kind, pid, endpoint) {
            (Kind::Hub(h), Pid::In, 1) => {
                let changes = h.changes();
                if changes == 0 {
                    return Err(Fail::Nak);
                }
                changes.to_le_bytes()[..(h.ports.len() + 1).div_ceil(8)].to_vec()
            }
            (Kind::Gamepad(g), Pid::In, 2) => g.report(),
            (Kind::Gamepad(g), Pid::Out, 2) => {
                g.output(out);
                Vec::new()
            }
            _ => return Err(Fail::Stall),
        };
        if reply.len() > max {
            return Err(Fail::Babble);
        }
        Ok(reply)
    }

    fn token_setup(&mut self, out: &[u8]) -> Result<(), Fail> {
        self.setup = Setup::parse(out.try_into().map_err(|_| Fail::Stall)?);
        self.done = 0;
        self.data.clear();
        let length = usize::from(self.setup.length);
        if self.setup.to_host() {
            self.data = self.control()?;
            self.data.truncate(length);
            self.stage = Stage::Data;
        } else {
            self.data.resize(length, 0);
            self.stage = if length == 0 { Stage::Ack } else { Stage::Data };
        }
        Ok(())
    }

    fn token_in(&mut self, max: usize) -> Result<Vec<u8>, Fail> {
        match self.stage {
            Stage::Ack => {
                if !self.setup.to_host() {
                    self.stage = Stage::Idle;
                    self.control()?;
                }
                Ok(Vec::new())
            }
            Stage::Data if self.setup.to_host() => {
                let end = self.data.len().min(self.done + max);
                let part = self.data[self.done..end].to_vec();
                self.done = end;
                if end == self.data.len() {
                    self.stage = Stage::Ack;
                }
                Ok(part)
            }
            _ => {
                self.stage = Stage::Idle;
                Err(Fail::Stall)
            }
        }
    }

    fn token_out(&mut self, out: &[u8]) -> Result<(), Fail> {
        match self.stage {
            Stage::Ack => {
                if self.setup.to_host() {
                    self.stage = Stage::Idle;
                }
                Ok(())
            }
            Stage::Data if !self.setup.to_host() => {
                let n = out.len().min(self.data.len() - self.done);
                self.data[self.done..self.done + n].copy_from_slice(&out[..n]);
                self.done += n;
                if self.done == self.data.len() {
                    self.stage = Stage::Ack;
                }
                Ok(())
            }
            _ => {
                self.stage = Stage::Idle;
                Err(Fail::Stall)
            }
        }
    }

    /// Carry out the current control request; returns the data for the host.
    fn control(&mut self) -> Result<Vec<u8>, Fail> {
        let s = &self.setup;
        match (s.request, s.value) {
            (0x0005, address) => self.address = address as u8 & 0x7f,
            (0x8006, _) => {
                if let Some(d) = self.descriptor(s.value) {
                    return Ok(d);
                }
                return Err(Fail::Stall);
            }
            (0x8008, _) => return Ok(vec![self.configuration]),
            (0x0009, 0 | 1) => self.configuration = s.value as u8,
            (0x8000, _) => {
                let self_powered = matches!(self.kind, Kind::Hub(_));
                let status = u8::from(self_powered) | u8::from(self.remote_wakeup) << 1;
                return Ok(vec![status, 0]);
            }
            (0x0001, 1) => self.remote_wakeup = false,
            (0x0003, 1) => self.remote_wakeup = true,
            (0x810a, _) if s.index == 0 => return Ok(vec![0]),
            (0x010b, 0) if s.index == 0 => {}
            _ => {
                return match &mut self.kind {
                    Kind::Hub(h) => h.control(&self.setup),
                    Kind::Gamepad(g) => g.control(&self.setup, &self.data),
                };
            }
        }
        Ok(Vec::new())
    }

    fn descriptor(&self, value: u16) -> Option<Vec<u8>> {
        let hub = matches!(self.kind, Kind::Hub(_));
        match (value >> 8, value & 0xff) {
            (1, _) => Some(if hub {
                // Class 9 (hub), 8-byte packets, 0409:55aa version 1.01
                vec![
                    18, 1, 0x10, 1, 9, 0, 0, 8, 0x09, 0x04, 0xaa, 0x55, 1, 1, 1, 2, 3, 1,
                ]
            } else {
                // 64-byte packets, 045e:0202 version 1.00
                vec![
                    18, 1, 0x10, 1, 0, 0, 0, 0x40, 0x5e, 0x04, 0x02, 0x02, 0, 1, 1, 2, 3, 1,
                ]
            }),
            (2, 0) => Some(if hub {
                vec![
                    9, 2, 25, 0, 1, 1, 0, 0xe0, 0, // configuration
                    9, 4, 0, 0, 1, 9, 0, 0, 0, // interface
                    7, 5, 0x81, 3, 2, 0, 0xff, // endpoint
                ]
            } else {
                vec![
                    9, 2, 32, 0, 1, 1, 0, 0x80, 50, // configuration
                    9, 4, 0, 0, 2, 0x58, 0x42, 0, 0, // interface
                    7, 5, 0x82, 3, 0x20, 0, 4, // endpoint
                    7, 5, 0x02, 3, 0x20, 0, 4, // endpoint
                ]
            }),
            (3, 0) => Some(vec![4, 3, 0x09, 0x04]),
            (3, n @ 1..=3) => {
                let text = match (n, hub) {
                    (1, _) => "QEMU",
                    (2, true) => "QEMU USB Hub",
                    (2, false) => "Microsoft Xbox Controller",
                    (_, true) => "314159",
                    (_, false) => "1",
                };
                let mut d = vec![2 + 2 * text.len() as u8, 3];
                d.extend(text.bytes().flat_map(|c| [c, 0]));
                Some(d)
            }
            (3, _) => Some(Vec::new()),
            _ => None,
        }
    }
}
