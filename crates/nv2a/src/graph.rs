//! PGRAPH with a null renderer: keeps object and 3D state, and performs the
//! methods whose effects software waits for (traps, semaphores, reports,
//! flips), but draws nothing.

use crate::{Interrupt, Memory, Ramin, Regs};

const INTR: u32 = 0x100;
const NSOURCE: u32 = 0x108;
const INTR_EN: u32 = 0x140;
const CTX_CONTROL: u32 = 0x144;
const CTX_USER: u32 = 0x148;
const CTX_SWITCH1: u32 = 0x14c;
const CTX_CACHE1: u32 = 0x160;
const TRAPPED_ADDR: u32 = 0x704;
const TRAPPED_DATA: u32 = 0x708;
const SURFACE: u32 = 0x710;
const INCREMENT: u32 = 0x71c;
const FIFO_ACCESS: u32 = 0x720;
const RDI_INDEX: u32 = 0x750;
const RDI_DATA: u32 = 0x754;
const CTX_POINTER: u32 = 0x784;
const CTX_TRIGGER: u32 = 0x788;
const COLOR_CLEAR: u32 = 0x186c;
const SEMAPHORE_OFFSET: u32 = 0x19a0;
const DEPTH_CLEAR: u32 = 0x1a88;

const INTR_CONTEXT_SWITCH: u32 = 1 << 12;
const INTR_ERROR: u32 = 1 << 20;
const CHANNEL_VALID: u32 = 1 << 16;
const USER_CHANNEL: u32 = 0x1f00_0000;
const TRAPPED_CHANNEL: u32 = 0x01f0_0000;
const SURFACE_WRITE: u32 = 0x0070_0000;
const SURFACE_READ: u32 = 0x0700_0000;
const SURFACE_MODULO: u32 = 0x7000_0000;
const RDI_ADDRESS: u32 = 0x1ffc;
const RDI_SELECT: u32 = 0x01ff_0000;

const KELVIN: u32 = 0x97;
const CONSTANTS: usize = 192;
/// Where a saved 3D context keeps the vertex program constants.
const CONTEXT_CONSTANTS: u32 = 0x231c;

pub struct Graph {
    regs: Regs,
    pub interrupt: Interrupt,
    /// Last value of every 3D method, by method number.
    kelvin: Regs,
    constants: [[u32; 4]; CONSTANTS],
    constant_at: usize,
    waiting_for_trap: bool,
    waiting_for_channel: bool,
    waiting_for_flip: bool,
    pub flips: u64,
}

impl Default for Graph {
    fn default() -> Self {
        Graph {
            regs: Regs::new(0x2000),
            interrupt: Interrupt::default(),
            kelvin: Regs::new(0x2000),
            constants: [[0; 4]; CONSTANTS],
            constant_at: 0,
            waiting_for_trap: false,
            waiting_for_channel: false,
            waiting_for_flip: false,
            flips: 0,
        }
    }
}

impl Graph {
    /// The constant an indirect access addresses, if it is one.
    fn indirect(&mut self) -> Option<&mut u32> {
        let at = self.regs.field(RDI_INDEX, RDI_ADDRESS) as usize;
        let select = self.regs.field(RDI_INDEX, RDI_SELECT);
        self.regs.set_field(RDI_INDEX, RDI_ADDRESS, at as u32 + 1);
        if !matches!(select, 0x17 | 0xcc) {
            return None;
        }
        Some(&mut self.constants.get_mut(at / 4)?[3 - at % 4])
    }

    pub fn read(&mut self, at: u32) -> u32 {
        match at {
            INTR => self.interrupt.pending,
            INTR_EN => self.interrupt.enabled,
            RDI_DATA => self.indirect().map_or(0, |v| *v),
            _ => self.regs.get(at),
        }
    }

    pub fn write(&mut self, at: u32, val: u32, ramin: &mut Ramin) {
        match at {
            INTR => {
                self.interrupt.pending &= !val;
                self.waiting_for_trap &= self.interrupt.pending & INTR_ERROR != 0;
                self.waiting_for_channel &= self.interrupt.pending & INTR_CONTEXT_SWITCH != 0;
            }
            INTR_EN => self.interrupt.enabled = val,
            INCREMENT if val & 2 != 0 => self.next_surface(SURFACE_READ),
            INCREMENT => {}
            RDI_DATA => {
                if let Some(v) = self.indirect() {
                    *v = val;
                }
            }
            CTX_TRIGGER => self.transfer_context(val, ramin),
            _ => self.regs.set(at, val),
        }
    }

    fn next_surface(&mut self, index: u32) {
        let modulo = self.regs.field(SURFACE, SURFACE_MODULO).max(1);
        let next = (self.regs.field(SURFACE, index) + 1) % modulo;
        self.regs.set_field(SURFACE, index, next);
    }

    /// Load (bit 0) or save (bit 1) the current channel's context.
    fn transfer_context(&mut self, trigger: u32, ramin: &mut Ramin) {
        let context = self.regs.field(CTX_POINTER, 0xffff) << 4;
        let place = |n: usize| context + CONTEXT_CONSTANTS + 4 * n as u32;
        if trigger & 1 != 0 {
            let user = ramin.read(context, 4);
            self.regs.set(CTX_USER, user);
            if user & 1 != 0 {
                for n in 0..CONSTANTS * 4 {
                    self.constants[n / 4][3 - n % 4] = ramin.read(place(n), 4);
                }
            }
        }
        if trigger & 2 != 0 {
            let user = self.regs.get(CTX_USER);
            ramin.write(context, 4, user);
            if user & 1 != 0 {
                for n in 0..CONSTANTS * 4 {
                    ramin.write(place(n), 4, self.constants[n / 4][3 - n % 4]);
                }
            }
        }
    }

    /// The FIFO may not even fetch.
    pub fn blocks_fetch(&self) -> bool {
        self.waiting_for_trap || self.regs.get(FIFO_ACCESS) & 1 == 0
    }

    /// The engine cannot take a method.
    pub fn stalled(&mut self) -> bool {
        // A flip completes once the display has moved off the next frame.
        let surface = |index| self.regs.field(SURFACE, index);
        if surface(SURFACE_READ) != surface(SURFACE_WRITE) {
            self.waiting_for_flip = false;
        }
        self.waiting_for_flip || self.waiting_for_channel || self.blocks_fetch()
    }

    /// Ask software to switch contexts if `channel` is not loaded.
    pub fn select_channel(&mut self, channel: u32) -> bool {
        let loaded = self.regs.get(CTX_CONTROL) & CHANNEL_VALID != 0
            && self.regs.field(CTX_USER, USER_CHANNEL) == channel;
        if !loaded {
            self.regs.set_field(TRAPPED_ADDR, TRAPPED_CHANNEL, channel);
            self.waiting_for_channel = true;
            self.interrupt.pending |= INTR_CONTEXT_SWITCH;
        }
        loaded
    }

    pub fn method(
        &mut self,
        subchannel: u32,
        method: u32,
        param: u32,
        ramin: &mut Ramin,
        mem: &mut impl Memory,
    ) {
        // Each subchannel caches its object's first four words and address.
        for n in 0..5 {
            let cache = CTX_CACHE1 + 0x20 * n + 4 * subchannel;
            if method == 0 {
                let v = if n < 4 {
                    ramin.read(param + 4 * n, 4)
                } else {
                    param
                };
                self.regs.set(cache, v);
            }
            self.regs.set(CTX_SWITCH1 + 4 * n, self.regs.get(cache));
        }
        if self.regs.get(CTX_SWITCH1) & 0xff == KELVIN {
            self.kelvin_method(subchannel, method, param, ramin, mem);
        }
    }

    fn kelvin_method(
        &mut self,
        subchannel: u32,
        method: u32,
        param: u32,
        ramin: &Ramin,
        mem: &mut impl Memory,
    ) {
        self.kelvin.set(method, param);
        match method {
            // With a parameter, NOP calls the driver's interrupt handler.
            0x100 if param != 0 => {
                let channel = self.regs.field(CTX_USER, USER_CHANNEL);
                let trapped = channel << 20 | subchannel << 16 | method;
                self.regs.set(TRAPPED_ADDR, trapped);
                self.regs.set(TRAPPED_DATA, param);
                self.regs.set(NSOURCE, 1);
                self.interrupt.pending |= INTR_ERROR;
                self.waiting_for_trap = true;
            }
            0x120 => self.regs.set_field(SURFACE, SURFACE_READ, param),
            0x124 => self.regs.set_field(SURFACE, SURFACE_WRITE, param),
            0x128 => self.regs.set_field(SURFACE, SURFACE_MODULO, param),
            0x12c => self.next_surface(SURFACE_WRITE),
            0x130 => {
                self.waiting_for_flip = true;
                self.flips += 1;
            }
            0xb80..0xc00 => {
                let slot = (method >> 2 & 3) as usize;
                if let Some(c) = self.constants.get_mut(self.constant_at) {
                    c[slot] = param;
                }
                self.constant_at += usize::from(slot == 3);
            }
            0x1ea4 => self.constant_at = param as usize,
            // GET_REPORT: timestamp, visible pixels (none), status.
            0x17d0 => {
                let (base, limit) = ramin.dma_object(self.kelvin.get(0x1a8));
                let offset = param & 0xff_ffff;
                if offset < limit {
                    for (n, v) in [0x4455_6677, 0x0011_2233, 0, 0].into_iter().enumerate() {
                        mem.write32(base + offset + 4 * n as u32, v);
                    }
                }
            }
            0x1d6c => self.regs.set(SEMAPHORE_OFFSET, param),
            0x1d70 => {
                let (base, limit) = ramin.dma_object(self.kelvin.get(0x1a4));
                let offset = self.regs.get(SEMAPHORE_OFFSET);
                if offset < limit {
                    mem.write32(base + offset, param);
                }
            }
            // Direct3D also passes its trap handler's arguments in these.
            0x1d8c => self.regs.set(DEPTH_CLEAR, param),
            0x1d90 => self.regs.set(COLOR_CLEAR, param),
            _ => {}
        }
    }
}
