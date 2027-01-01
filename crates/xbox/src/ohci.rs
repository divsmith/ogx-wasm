//! OHCI USB host controller, ported from xemu `hw/usb/hcd-ohci.c`.
//!
//! The lists are processed once per 1 ms frame of virtual time. Isochronous
//! transfers (headsets only) are left waiting.

use crate::ram::Ram;
use crate::usb::{Device, Fail, Pid};

const FRAME_NS: u64 = 1_000_000;
/// Nanoseconds per bit time at 12 MHz, rounded down as in xemu.
const BIT_NS: u64 = 83;
pub const PORTS: usize = 4;
/// Endpoints visited per list, to end circular lists.
const ED_LIMIT: u32 = 32;
const MAX_TRANSFER: usize = 8192;

const CTL_PLE: u32 = 1 << 2;
const CTL_CLE: u32 = 1 << 4;
const CTL_BLE: u32 = 1 << 5;
const CTL_IR: u32 = 1 << 8;
const STATE: u32 = 0xc0;
const RESET: u32 = 0;
const RESUME: u32 = 0x40;
const OPERATIONAL: u32 = 0x80;
const SUSPEND: u32 = 0xc0;

const CMD_RESET: u32 = 1;
const CMD_CONTROL: u32 = 2;
const CMD_BULK: u32 = 4;
const CMD_OVERRUNS: u32 = 0xc0;

const INT_DONE: u32 = 1 << 1;
const INT_FRAME: u32 = 1 << 2;
const INT_RESUME: u32 = 1 << 3;
const INT_ERROR: u32 = 1 << 4;
const INT_HUB: u32 = 1 << 6;
const INT_MASTER: u32 = 1 << 31;

const HUB_POWER_OFF: u32 = 1;
const HUB_POWER_ON: u32 = 1 << 16;
const HUB_WAKE: u32 = 1 << 15;
const HUB_WAKE_OFF: u32 = 1 << 31;

const PORT_CONNECTED: u32 = 1;
const PORT_ENABLED: u32 = 1 << 1;
const PORT_SUSPENDED: u32 = 1 << 2;
const PORT_RESET: u32 = 1 << 4;
const PORT_POWER: u32 = 1 << 8;
const PORT_POWER_OFF: u32 = 1 << 9;
const PORT_CONNECT_CHANGE: u32 = 1 << 16;
const PORT_SUSPEND_CHANGE: u32 = 1 << 18;
const PORT_RESET_CHANGE: u32 = 1 << 20;
const PORT_CHANGES: u32 = 0x1f << 16;

const POINTER: u32 = !15;
const ED_HALTED: u32 = 1;
const ED_CARRY: u32 = 2;
const ED_SKIP: u32 = 1 << 14;
const ED_ISOCHRONOUS: u32 = 1 << 15;
const TD_SHORT_OK: u32 = 1 << 18;
const TD_TOGGLE: u32 = 1 << 24;
const TD_TOGGLE_VALID: u32 = 1 << 25;

const CC_OVERRUN: u32 = 8;
const CC_UNDERRUN: u32 = 9;
const CC_STALL: u32 = 4;

#[derive(Default)]
struct Port {
    status: u32,
    device: Option<Device>,
}

#[derive(Default)]
pub struct Ohci {
    control: u32,
    old_control: u32,
    command: u32,
    int_status: u32,
    int_enable: u32,
    hcca: u32,
    control_head: u32,
    control_current: u32,
    bulk_head: u32,
    bulk_current: u32,
    done: u32,
    /// Frames until the done list is written back; 7 means no writeback is due.
    done_count: u32,
    /// HcFmInterval as written.
    interval: u32,
    toggle: bool,
    frame: u16,
    periodic_start: u32,
    low_speed_threshold: u32,
    hub_status: u32,
    ports: [Port; PORTS],
    /// When the current frame began, while operational.
    frame_start: Option<u64>,
}

struct Endpoint {
    flags: u32,
    tail: u32,
    head: u32,
}

impl Ohci {
    pub fn new() -> Self {
        let mut o = Ohci::default();
        o.soft_reset();
        o.control = 0;
        o.root_reset();
        o
    }

    pub fn irq(&self) -> bool {
        self.int_enable & INT_MASTER != 0 && self.int_status & self.int_enable != 0
    }

    pub fn device(&mut self, port: usize) -> Option<&mut Device> {
        self.ports.get_mut(port)?.device.as_mut()
    }

    /// Plug a device into a root port.
    pub fn attach(&mut self, port: usize, device: Device) {
        self.ports[port].device = Some(device);
        self.connect(port);
    }

    fn connect(&mut self, port: usize) {
        self.ports[port].status |= PORT_CONNECTED | PORT_CONNECT_CHANGE;
        if self.control & STATE == SUSPEND {
            self.int_status |= INT_RESUME;
        }
        self.int_status |= INT_HUB;
    }

    /// Remote wakeup from the device on a root port.
    pub fn wake(&mut self, port: usize) {
        let p = &mut self.ports[port];
        let mut cause = 0;
        if p.status & PORT_SUSPENDED != 0 {
            p.status = p.status & !PORT_SUSPENDED | PORT_SUSPEND_CHANGE;
            cause = INT_HUB;
        }
        if self.resume() {
            cause = INT_RESUME;
        }
        self.int_status |= cause;
    }

    fn resume(&mut self) -> bool {
        let suspended = self.control & STATE == SUSPEND;
        if suspended {
            self.control = self.control & !STATE | RESUME;
        }
        suspended
    }

    fn soft_reset(&mut self) {
        self.frame_start = None;
        self.control = self.control & CTL_IR | SUSPEND;
        self.old_control = 0;
        self.command = 0;
        self.int_status = 0;
        self.int_enable = INT_MASTER;
        self.hcca = 0;
        self.control_head = 0;
        self.control_current = 0;
        self.bulk_head = 0;
        self.bulk_current = 0;
        self.done = 0;
        self.done_count = 7;
        self.interval = 0x2778_2edf;
        self.toggle = false;
        self.frame = 0;
        self.periodic_start = 0;
        self.low_speed_threshold = 0x628;
    }

    fn root_reset(&mut self) {
        self.frame_start = None;
        self.hub_status = 0;
        for i in 0..PORTS {
            self.ports[i].status = 0;
            if let Some(d) = &mut self.ports[i].device {
                d.reset();
                self.connect(i);
            }
        }
    }

    pub fn read(&self, offset: u32, now: u64) -> u32 {
        match offset {
            0x00 => 0x10,
            0x04 => self.control,
            0x08 => self.command,
            0x0c => self.int_status,
            0x10 | 0x14 => self.int_enable,
            0x18 => self.hcca,
            0x1c => 0,
            0x20 => self.control_head,
            0x24 => self.control_current,
            0x28 => self.bulk_head,
            0x2c => self.bulk_current,
            0x30 => self.done,
            0x34 => self.interval,
            0x38 => self.frame_remaining(now),
            0x3c => self.frame.into(),
            0x40 => self.periodic_start,
            0x44 => self.low_speed_threshold,
            0x48 => 0x200 | PORTS as u32, // ports always powered
            0x4c => 0,
            0x50 => self.hub_status,
            0x54..=0x60 if offset & 3 == 0 => {
                self.ports[(offset as usize - 0x54) / 4].status | PORT_POWER
            }
            _ => u32::MAX,
        }
    }

    fn frame_remaining(&self, now: u64) -> u32 {
        let toggle = u32::from(self.toggle) << 31;
        match self.frame_start {
            Some(start) if now.saturating_sub(start) < FRAME_NS => {
                let bits = (now.saturating_sub(start) / BIT_NS) as u32;
                toggle | ((self.interval & 0x3fff).wrapping_sub(bits) & 0xffff)
            }
            _ => toggle,
        }
    }

    pub fn write(&mut self, offset: u32, val: u32, now: u64) {
        match offset {
            0x04 => self.set_control(val, now),
            0x08 => {
                self.command |= val & !CMD_OVERRUNS;
                if self.command & CMD_RESET != 0 {
                    self.soft_reset();
                }
            }
            0x0c => self.int_status &= !val,
            0x10 => self.int_enable |= val,
            0x14 => self.int_enable &= !val,
            0x18 => self.hcca = val & !0xff,
            0x20 => self.control_head = val & POINTER,
            0x24 => self.control_current = val & POINTER,
            0x28 => self.bulk_head = val & POINTER,
            0x2c => self.bulk_current = val & POINTER,
            0x34 => self.interval = val & 0xffff_3fff,
            0x40 => self.periodic_start = val & 0xffff,
            0x44 => self.low_speed_threshold = val & 0xffff,
            0x50 => self.set_hub_status(val),
            0x54..=0x60 if offset & 3 == 0 => {
                self.set_port_status((offset as usize - 0x54) / 4, val);
            }
            _ => {}
        }
    }

    fn set_control(&mut self, val: u32, now: u64) {
        let old = self.control & STATE;
        self.control = val;
        let new = val & STATE;
        if old == new {
            return;
        }
        match new {
            OPERATIONAL => self.frame_start = Some(now),
            SUSPEND => {
                self.frame_start = None;
                self.int_status &= !INT_FRAME;
            }
            RESET => self.root_reset(),
            _ => {}
        }
    }

    fn set_hub_status(&mut self, val: u32) {
        let old = self.hub_status;
        for p in &mut self.ports {
            if val & HUB_POWER_OFF != 0 {
                p.status &= !(PORT_POWER | PORT_CONNECTED | PORT_SUSPENDED | PORT_RESET);
            }
            if val & HUB_POWER_ON != 0 {
                p.status |= PORT_POWER;
            }
        }
        if val & HUB_WAKE != 0 {
            self.hub_status |= HUB_WAKE;
        }
        if val & HUB_WAKE_OFF != 0 {
            self.hub_status &= !HUB_WAKE;
        }
        if old != self.hub_status {
            self.int_status |= INT_HUB;
        }
    }

    /// Set a port bit if something is connected; otherwise flag a connect change.
    fn set_if_connected(&mut self, port: usize, bit: u32) -> bool {
        if bit == 0 {
            return false;
        }
        let p = &mut self.ports[port];
        if p.status & PORT_CONNECTED == 0 {
            p.status |= PORT_CONNECT_CHANGE;
            if self.hub_status & HUB_WAKE != 0 && self.resume() {
                self.int_status |= INT_RESUME;
            }
            return false;
        }
        let was_clear = p.status & bit == 0;
        p.status |= bit;
        was_clear
    }

    fn set_port_status(&mut self, port: usize, val: u32) {
        let old = self.ports[port].status;
        self.ports[port].status &= !(val & PORT_CHANGES);
        if val & PORT_CONNECTED != 0 {
            self.ports[port].status &= !PORT_ENABLED;
        }
        self.set_if_connected(port, val & PORT_ENABLED);
        self.set_if_connected(port, val & PORT_SUSPENDED);
        if self.set_if_connected(port, val & PORT_RESET) {
            let p = &mut self.ports[port];
            if let Some(d) = &mut p.device {
                d.reset();
            }
            p.status = p.status & !PORT_RESET | PORT_ENABLED | PORT_RESET_CHANGE;
        }
        let p = &mut self.ports[port];
        if val & PORT_POWER_OFF != 0 {
            p.status &= !(PORT_POWER | PORT_CONNECTED | PORT_SUSPENDED | PORT_RESET);
        }
        if val & PORT_POWER != 0 {
            p.status |= PORT_POWER;
        }
        if p.status != old {
            self.int_status |= INT_HUB;
        }
    }

    /// Run the frames that have ended by `now`.
    pub fn advance(&mut self, now: u64, ram: &mut Ram) {
        while let Some(start) = self.frame_start {
            if now < start + FRAME_NS {
                break;
            }
            self.end_frame(ram);
            if let Some(t) = &mut self.frame_start {
                *t += FRAME_NS;
            }
        }
    }

    /// Unrecoverable error: stop until the driver resets the controller.
    fn die(&mut self) {
        self.int_status |= INT_ERROR;
        self.frame_start = None;
    }

    fn end_frame(&mut self, ram: &mut Ram) {
        if self.control & CTL_PLE != 0 {
            let head = ram.read32(self.hcca + 4 * u32::from(self.frame & 31));
            self.run_list(head, ram);
        }
        self.old_control = self.control;
        if self.control & CTL_CLE != 0
            && self.command & CMD_CONTROL != 0
            && !self.run_list(self.control_head, ram)
        {
            self.control_current = 0;
            self.command &= !CMD_CONTROL;
        }
        if self.control & CTL_BLE != 0
            && self.command & CMD_BULK != 0
            && !self.run_list(self.bulk_head, ram)
        {
            self.bulk_current = 0;
            self.command &= !CMD_BULK;
        }
        if self.int_status & INT_ERROR != 0 {
            return;
        }
        self.toggle = self.interval >> 31 != 0;
        self.frame = self.frame.wrapping_add(1);
        // The pad after the frame number is cleared with it.
        ram.write32(self.hcca + 0x80, self.frame.into());
        if self.done_count == 0 && self.int_status & INT_DONE == 0 {
            let others = u32::from(self.int_enable & self.int_status != 0);
            ram.write32(self.hcca + 0x84, self.done | others);
            self.done = 0;
            self.done_count = 7;
            self.int_status |= INT_DONE;
        }
        if self.done_count != 7 && self.done_count != 0 {
            self.done_count -= 1;
        }
        self.int_status |= INT_FRAME;
    }

    /// Serve a list of endpoints. Returns whether any had work.
    fn run_list(&mut self, head: u32, ram: &mut Ram) -> bool {
        let mut active = false;
        let mut at = head & POINTER;
        for _ in 0..ED_LIMIT {
            if at == 0 {
                break;
            }
            let mut ed = Endpoint {
                flags: ram.read32(at),
                tail: ram.read32(at + 4) & POINTER,
                head: ram.read32(at + 8),
            };
            let next = ram.read32(at + 12) & POINTER;
            if ed.head & ED_HALTED == 0 && ed.flags & ED_SKIP == 0 {
                let before = ed.head;
                // Bounded, so that a circular queue cannot hang the host.
                for _ in 0..4096 {
                    if ed.head & POINTER == ed.tail {
                        break;
                    }
                    active = true;
                    if ed.flags & ED_ISOCHRONOUS != 0 || !self.transfer(&mut ed, ram) {
                        break;
                    }
                }
                if ed.head != before {
                    ram.write32(at + 8, ed.head);
                }
            }
            at = next;
        }
        active
    }

    /// Serve the transfer at the head of an endpoint's queue. Returns whether to
    /// go on with the next one.
    fn transfer(&mut self, ed: &mut Endpoint, ram: &mut Ram) -> bool {
        let at = ed.head & POINTER;
        if at == 0 {
            self.die();
            return false;
        }
        let mut flags = ram.read32(at);
        let mut buffer = ram.read32(at + 4);
        let next = ram.read32(at + 8);
        let end = ram.read32(at + 12);

        let endpoint = (ed.flags >> 7 & 15) as u8;
        let direction = match ed.flags >> 11 & 3 {
            d @ (1 | 2) => d,
            _ => flags >> 19 & 3,
        };
        let pid = match direction {
            0 if endpoint != 0 => {
                self.die();
                return false;
            }
            0 => Pid::Setup,
            1 => Pid::Out,
            2 => Pid::In,
            _ => return false,
        };

        let mut len = 0;
        if buffer != 0 && end != 0 {
            len = if (buffer ^ end) & !0xfff != 0 {
                (end & 0xfff) + 0x1001 - (buffer & 0xfff)
            } else if buffer - 1 > end {
                self.die();
                return false;
            } else {
                end + 1 - buffer
            } as usize;
            len = len.min(MAX_TRANSFER);
        }
        // Bytes up to the end of the first page, then from the page `end` is in.
        let first = (0x1000 - (buffer & 0xfff)) as usize;
        let mut out = Vec::new();
        let mut packet = len;
        if pid != Pid::In && len != 0 {
            packet = len.min((ed.flags >> 16 & 0x7ff) as usize);
            out.resize(packet, 0);
            let (a, b) = out.split_at_mut(first.min(packet));
            ram.dma_read(buffer, a);
            ram.dma_read(end & !0xfff, b);
        }

        let address = (ed.flags & 0x7f) as u8;
        let device = self
            .ports
            .iter_mut()
            .filter(|p| p.status & PORT_ENABLED != 0)
            .find_map(|p| p.device.as_mut()?.find(address));
        let Some(device) = device else {
            return false;
        };
        let result = device.packet(pid, endpoint, &out, len);

        let code = match result {
            Ok(data) => {
                let moved = if pid == Pid::In {
                    let (a, b) = data.split_at(first.min(data.len()));
                    ram.dma_write(buffer, a);
                    ram.dma_write(end & !0xfff, b);
                    data.len()
                } else {
                    packet
                };
                buffer = if (buffer & 0xfff) as usize + moved > 0xfff {
                    (end & !0xfff) + (buffer.wrapping_add(moved as u32) & 0xfff)
                } else {
                    buffer + moved as u32
                };
                if moved == packet || (pid == Pid::In && flags & TD_SHORT_OK != 0) {
                    if moved == len {
                        buffer = 0;
                    }
                    flags = (flags | TD_TOGGLE_VALID) ^ TD_TOGGLE;
                    flags &= !(3 << 26); // error count
                    if pid != Pid::In && moved != len {
                        // More packets to go: not ready to retire.
                        ram.write32(at, flags & 0x0fff_ffff);
                        ram.write32(at + 4, buffer);
                        return true;
                    }
                    ed.head &= !ED_CARRY;
                    if flags & TD_TOGGLE != 0 {
                        ed.head |= ED_CARRY;
                    }
                    0
                } else {
                    CC_UNDERRUN
                }
            }
            Err(Fail::Nak) => return false,
            Err(Fail::Stall) => CC_STALL,
            Err(Fail::Babble) => CC_OVERRUN,
        };
        flags = flags & 0x0fff_ffff | code << 28;
        if code != 0 {
            ed.head |= ED_HALTED;
            self.done_count = 0;
        }
        // Retire it to the front of the done list.
        ed.head = ed.head & !POINTER | next & POINTER;
        self.done_count = self.done_count.min(flags >> 21 & 7);
        ram.write32(at, flags);
        ram.write32(at + 4, buffer);
        ram.write32(at + 8, self.done);
        self.done = at;
        code == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HCCA: u32 = 0x1000;
    const ED: u32 = 0x2000;
    const TDS: u32 = 0x3000;
    const SETUP: u32 = 0x4000;
    const BUFFER: u32 = 0x5ffc; // crosses a page

    struct Bench {
        ohci: Ohci,
        ram: Ram,
        now: u64,
    }

    impl Bench {
        /// An operational controller with a 4-port hub holding a gamepad's hub on port 3.
        fn new() -> Self {
            let mut inner = Device::hub(3);
            inner.plug(0, Some(Device::gamepad()));
            let mut root = Device::hub(4);
            root.plug(2, Some(inner));
            let mut ohci = Ohci::new();
            ohci.attach(0, root);
            ohci.write(0x08, CMD_RESET, 0);
            ohci.write(0x18, HCCA, 0);
            ohci.write(0x04, OPERATIONAL | CTL_PLE | CTL_CLE | CTL_BLE, 0);
            ohci.write(0x54, PORT_RESET, 0);
            Bench {
                ohci,
                ram: Ram::new(0x10000),
                now: 0,
            }
        }

        fn frames(&mut self, n: u64) {
            self.now += n * FRAME_NS;
            self.ohci.advance(self.now, &mut self.ram);
        }

        fn td(&mut self, n: u32, direction: u32, buffer: u32, len: u32) {
            let at = TDS + 16 * n;
            let flags = 0xe000_0000 | direction << 19 | TD_SHORT_OK;
            let (buffer, end) = if len == 0 {
                (0, 0)
            } else {
                (buffer, buffer + len - 1)
            };
            for (i, v) in [flags, buffer, at + 16, end].into_iter().enumerate() {
                self.ram.write32(at + 4 * i as u32, v);
            }
        }

        /// A control transfer. Returns the bytes read, or the failed condition code.
        fn control(&mut self, address: u32, setup: [u8; 8]) -> Result<Vec<u8>, u32> {
            let len = u32::from(setup[6]);
            let input = setup[0] & 0x80 != 0;
            self.ram.dma_write(SETUP, &setup);
            self.td(0, 0, SETUP, 8);
            let mut tds = 1;
            if len != 0 {
                self.td(1, if input { 2 } else { 1 }, BUFFER, len);
                tds = 2;
            }
            self.td(tds, if input { 1 } else { 2 }, 0, 0);
            self.ram.write32(ED, address | 8 << 16);
            self.ram.write32(ED + 4, TDS + 16 * (tds + 1));
            self.ram.write32(ED + 8, TDS);
            self.ohci.write(0x20, ED, self.now);
            self.ohci.write(0x08, CMD_CONTROL, self.now);
            self.frames(1);
            if self.ram.read32(ED + 8) & ED_HALTED != 0 {
                let code = (0..=tds).map(|n| self.ram.read32(TDS + 16 * n) >> 28);
                return Err(code.filter(|&c| c != 0 && c != 14).max().unwrap());
            }
            let left = self.ram.read32(TDS + 20);
            let n = if left == 0 { len } else { left - BUFFER };
            let mut data = vec![0; n as usize];
            if input {
                self.ram.dma_read(BUFFER, &mut data);
            }
            Ok(data)
        }

        /// Reset a hub port and give what is on it an address.
        fn enumerate(&mut self, hub: u32, port: u8, address: u8) {
            self.control(hub, [0x23, 3, 4, 0, port, 0, 0, 0]).unwrap();
            self.control(0, [0, 5, address, 0, 0, 0, 0, 0]).unwrap();
        }

        /// An interrupt endpoint transfer; `None` while the device has nothing to say.
        fn interrupt(&mut self, address: u32, endpoint: u32, len: u32) -> Option<Vec<u8>> {
            self.td(0, 2, BUFFER, len);
            self.ram.write32(ED, address | endpoint << 7 | 32 << 16);
            self.ram.write32(ED + 4, TDS + 16);
            self.ram.write32(ED + 8, TDS);
            for n in 0..32 {
                self.ram.write32(HCCA + 4 * n, ED);
            }
            self.frames(1);
            let finished = self.ram.read32(ED + 8) & POINTER == TDS + 16;
            for n in 0..32 {
                self.ram.write32(HCCA + 4 * n, 0);
            }
            finished.then(|| {
                let left = self.ram.read32(TDS + 4);
                let n = if left == 0 { len } else { left - BUFFER };
                let mut data = vec![0; n as usize];
                self.ram.dma_read(BUFFER, &mut data);
                data
            })
        }
    }

    #[test]
    fn registers_after_reset() {
        let mut o = Ohci::new();
        assert_eq!(o.read(0x00, 0), 0x10);
        assert_eq!(o.read(0x04, 0), 0);
        assert_eq!(o.read(0x34, 0), 0x2778_2edf);
        assert_eq!(o.read(0x48, 0), 0x204);
        assert_eq!(o.read(0x54, 0), 0x100);
        o.attach(0, Device::hub(4));
        assert_eq!(o.read(0x54, 0), 0x1_0101);
        o.write(0x54, 0x1_0000, 0);
        o.write(0x0c, INT_HUB, 0);
        o.write(0x54, PORT_RESET, 0);
        assert_eq!(o.read(0x54, 0), 0x10_0103);
        assert!(!o.irq());
        o.write(0x10, INT_HUB, 0);
        assert!(o.irq());
    }

    #[test]
    fn frames_advance_and_interrupt() {
        let mut b = Bench::new();
        b.ohci.write(0x0c, !0, 0);
        b.ohci.write(0x10, INT_FRAME, 0);
        b.ohci.advance(FRAME_NS - 1, &mut b.ram);
        assert!(!b.ohci.irq());
        b.frames(3);
        assert!(b.ohci.irq());
        assert_eq!(b.ohci.read(0x3c, b.now), 3);
        assert_eq!(b.ram.read32(HCCA + 0x80), 3);
        assert_eq!(b.ohci.read(0x38, b.now), 0x2edf);
    }

    #[test]
    fn enumerates_a_gamepad_behind_two_hubs() {
        let mut b = Bench::new();
        let device = b.control(0, [0x80, 6, 0, 1, 0, 0, 18, 0]).unwrap();
        assert_eq!(device[8..12], [0x09, 0x04, 0xaa, 0x55]);
        b.control(0, [0, 5, 1, 0, 0, 0, 0, 0]).unwrap();
        // The daughterboard hub reports a connection on port 3.
        assert_eq!(b.interrupt(1, 1, 8), Some(vec![1 << 3]));
        let status = b.control(1, [0xa3, 0, 0, 0, 3, 0, 4, 0]).unwrap();
        assert_eq!(status, [1, 1, 1, 0]);
        b.control(1, [0x23, 1, 16, 0, 3, 0, 0, 0]).unwrap();
        assert_eq!(b.interrupt(1, 1, 8), None, "NAK when nothing changed");
        b.enumerate(1, 3, 2);
        b.enumerate(2, 1, 3);

        // A short read stops early and is not an error.
        let config = b.control(3, [0x80, 6, 0, 2, 0, 0, 80, 0]).unwrap();
        assert_eq!(config.len(), 32);
        assert_eq!(config[14..16], [0x58, 0x42]);
        let xid = b.control(3, [0xc1, 6, 0, 0x42, 0, 0, 16, 0]).unwrap();
        assert_eq!(xid[..8], [16, 0x42, 0, 1, 1, 1, 20, 6]);

        let pad = b.ohci.device(0).unwrap().child(2).unwrap().child(0);
        pad.unwrap().set_input(GamepadState {
            buttons: 0x10,
            analog: [255, 0, 0, 0, 0, 0, 0, 7],
            sticks: [-2, 0, 0, 0x1234],
        });
        let report = b.interrupt(3, 2, 32).unwrap();
        assert_eq!(report.len(), 20);
        assert_eq!(report[..5], [0, 20, 0x10, 0, 255]);
        assert_eq!(report[11..14], [7, 0xfe, 0xff]);
        assert_eq!(report[18..], [0x34, 0x12]);
    }

    #[test]
    fn output_report_sets_rumble() {
        let mut b = Bench::new();
        b.control(0, [0, 5, 1, 0, 0, 0, 0, 0]).unwrap();
        b.enumerate(1, 3, 2);
        b.enumerate(2, 1, 3);
        b.ram.dma_write(BUFFER, &[0, 6, 0x34, 0x12, 0x78, 0x56]);
        b.control(3, [0x21, 9, 0, 2, 0, 0, 6, 0]).unwrap();
        let pad = b.ohci.device(0).unwrap().child(2).unwrap().child(0);
        assert_eq!(pad.unwrap().rumble(), [0x1234, 0x5678]);
    }

    #[test]
    fn stall_halts_the_endpoint_and_reports_it() {
        let mut b = Bench::new();
        assert_eq!(
            b.control(0, [0x80, 6, 0, 0x22, 0, 0, 8, 0]),
            Err(CC_STALL),
            "unknown descriptor"
        );
        assert_ne!(b.ohci.read(0x0c, b.now) & INT_DONE, 0);
        // The done list: the failed SETUP alone.
        assert_eq!(b.ram.read32(HCCA + 0x84) & POINTER, TDS);
    }

    #[test]
    fn missing_device_leaves_the_transfer_queued() {
        let mut b = Bench::new();
        b.control(9, [0x80, 6, 0, 1, 0, 0, 8, 0]).ok();
        assert_eq!(b.ram.read32(ED + 8), TDS);
    }

    use crate::usb::GamepadState;
}
