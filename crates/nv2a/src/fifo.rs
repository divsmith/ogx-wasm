//! PFIFO: fetches commands from the guest's push buffer and feeds them to the
//! graphics engine. Runs between CPU slices, never inside a register access.

use crate::graph::Graph;
use crate::{Interrupt, Memory, Ramin, Regs};

const RAMHT: u32 = 0x210;
const RUNOUT_STATUS: u32 = 0x400;
const MODE: u32 = 0x504;
const PUSH0: u32 = 0x1200;
const PUSH1: u32 = 0x1204;
const STATUS: u32 = 0x1214;
const DMA_PUSH: u32 = 0x1220;
const DMA_STATE: u32 = 0x1228;
const DMA_INSTANCE: u32 = 0x122c;
const DMA_CTL: u32 = 0x1230;
const DMA_PUT: u32 = 0x1240;
const DMA_GET: u32 = 0x1244;
const REF: u32 = 0x1248;
const SUBROUTINE: u32 = 0x124c;
const PULL0: u32 = 0x1250;
const PULL1: u32 = 0x1254;
const ENGINE: u32 = 0x1280;
const DCOUNT: u32 = 0x12a0;
const JUMP_SHADOW: u32 = 0x12a4;
const COMMAND_SHADOW: u32 = 0x12a8;
const DATA_SHADOW: u32 = 0x12ac;

const LOW_MARK: u32 = 0x10;
const PUSH_SUSPENDED: u32 = 0x1000;
const STATE_NON_INCREMENTING: u32 = 1;
const STATE_METHOD: u32 = 0x1ffc;
const STATE_SUBCHANNEL: u32 = 0xe000;
const STATE_COUNT: u32 = 0x1ffc_0000;
const STATE_ERROR: u32 = 0xe000_0000;
const ERROR_CALL: u32 = 1;
const ERROR_RETURN: u32 = 3;
const ERROR_COMMAND: u32 = 4;
const ERROR_PROTECTION: u32 = 6;
const GRAPHICS: u32 = 1;

/// Words fetched per run, so a push buffer that loops cannot hang the machine.
const BUDGET: u32 = 4096;

pub struct Fifo {
    regs: Regs,
    pub interrupt: Interrupt,
    pub executed: u64,
    pub error: Option<String>,
}

impl Default for Fifo {
    fn default() -> Self {
        let mut regs = Regs::new(0x2000);
        regs.set(STATUS, LOW_MARK);
        Fifo {
            regs,
            interrupt: Interrupt::default(),
            executed: 0,
            error: None,
        }
    }
}

struct Object {
    instance: u32,
    engine: u32,
    channel: u32,
}

impl Fifo {
    pub fn read(&self, at: u32) -> u32 {
        match at {
            0x100 => self.interrupt.pending,
            0x140 => self.interrupt.enabled,
            RUNOUT_STATUS => LOW_MARK,
            DMA_CTL => self.regs.get(at) | 1 << 31,
            _ => self.regs.get(at),
        }
    }

    pub fn write(&mut self, at: u32, val: u32) {
        match at {
            0x100 => self.interrupt.pending &= !val,
            0x140 => self.interrupt.enabled = val,
            _ => self.regs.set(at, val),
        }
    }

    /// The register behind a channel's user-mode window, if it is the active
    /// channel and in DMA mode.
    fn user_register(&self, at: u32) -> Option<u32> {
        let channel = at >> 16;
        let active = self.regs.field(PUSH1, 0x1f);
        if channel != active || self.regs.get(MODE) >> channel & 1 == 0 {
            return None;
        }
        match at & 0xffff {
            0x40 => Some(DMA_PUT),
            0x44 => Some(DMA_GET),
            0x48 => Some(REF),
            _ => None,
        }
    }

    pub fn read_user(&self, at: u32) -> u32 {
        self.user_register(at).map_or(0, |r| self.regs.get(r))
    }

    pub fn write_user(&mut self, at: u32, val: u32) {
        if let Some(r) = self.user_register(at) {
            self.regs.set(r, val);
        }
    }

    fn fail(&mut self, code: u32, message: String) {
        self.regs.set_field(DMA_STATE, STATE_ERROR, code);
        self.regs
            .set(DMA_PUSH, self.regs.get(DMA_PUSH) | PUSH_SUSPENDED);
        self.error.get_or_insert(message);
    }

    /// Look a handle up in the hash table kept in instance memory.
    fn lookup(&self, handle: u32, ramin: &Ramin) -> Option<Object> {
        let bits = self.regs.field(RAMHT, 0x3_0000) + 9;
        let mut hash = self.regs.field(PUSH1, 0x1f) << (bits - 4);
        let mut rest = handle;
        while rest != 0 {
            hash ^= rest & ((1 << bits) - 1);
            rest >>= bits;
        }
        let at = (self.regs.field(RAMHT, 0x1f0) << 12) + hash * 8;
        let context = ramin.read(at + 4, 4);
        (context >> 31 != 0).then_some(Object {
            instance: (context & 0xffff) << 4,
            engine: context >> 16 & 3,
            channel: context >> 24 & 0x1f,
        })
    }

    /// Pass one method on. `Ok(false)`: blocked, retry later.
    fn pull(
        &mut self,
        (subchannel, method, mut param): (u32, u32, u32),
        graph: &mut Graph,
        ramin: &mut Ramin,
        mem: &mut impl Memory,
    ) -> Result<bool, String> {
        if graph.stalled() || self.regs.get(PULL0) & 1 == 0 {
            return Ok(false);
        }
        let engine_field = 3 << (4 * subchannel);
        if method == 0 || (0x180..0x200).contains(&method) {
            let object = self
                .lookup(param, ramin)
                .ok_or_else(|| format!("unknown object handle {param:#x}"))?;
            param = object.instance;
            if method == 0 {
                self.regs.set_field(ENGINE, engine_field, object.engine);
                if object.engine == GRAPHICS && !graph.select_channel(object.channel) {
                    return Ok(false);
                }
            }
        } else if method < 0x100 {
            return Err(format!("unsupported FIFO method {method:#x}"));
        }
        let engine = self.regs.field(ENGINE, engine_field);
        self.regs.set_field(PULL1, 3, engine);
        if engine != GRAPHICS {
            return Err(format!(
                "method {method:#x} for unsupported engine {engine}"
            ));
        }
        graph.method(subchannel, method, param, ramin, mem);
        Ok(true)
    }

    pub fn run(&mut self, graph: &mut Graph, ramin: &mut Ramin, mem: &mut impl Memory) {
        let enabled = self.regs.get(PUSH0) & 1 != 0
            && self.regs.get(DMA_PUSH) & (1 | PUSH_SUSPENDED) == 1
            && self.regs.get(DMA_GET) != self.regs.get(DMA_PUT);
        if !enabled {
            return;
        }
        let (base, limit) = ramin.dma_object(self.regs.field(DMA_INSTANCE, 0xffff) << 4);
        for _ in 0..BUDGET {
            let get = self.regs.get(DMA_GET);
            if graph.blocks_fetch() || get == self.regs.get(DMA_PUT) {
                break;
            }
            if get >= limit {
                let message = format!("push buffer address {get:#x} above limit {limit:#x}");
                self.fail(ERROR_PROTECTION, message);
                break;
            }
            let word = mem.read32(base.wrapping_add(get));
            let next = get.wrapping_add(4);
            let next = if self.regs.field(DMA_STATE, STATE_COUNT) != 0 {
                match self.data(word, graph, ramin, mem) {
                    Ok(true) => next,
                    Ok(false) => break,
                    Err(message) => {
                        self.fail(ERROR_COMMAND, format!("{message} at {get:#x}"));
                        break;
                    }
                }
            } else {
                match self.command(word, next) {
                    Ok(next) => next,
                    Err(code) => {
                        self.fail(code, format!("push buffer command {word:#x} at {get:#x}"));
                        break;
                    }
                }
            };
            self.regs.set(DMA_GET, next);
        }
    }

    fn data(
        &mut self,
        word: u32,
        graph: &mut Graph,
        ramin: &mut Ramin,
        mem: &mut impl Memory,
    ) -> Result<bool, String> {
        self.regs.set(DATA_SHADOW, word);
        let state = self.regs.get(DMA_STATE);
        let method = state & STATE_METHOD;
        let subchannel = self.regs.field(DMA_STATE, STATE_SUBCHANNEL);
        let done = self.pull((subchannel, method, word), graph, ramin, mem)?;
        // The cache between pusher and puller holds the word while it is blocked.
        let mark = if done { LOW_MARK } else { 0 };
        self.regs.set_field(STATUS, LOW_MARK, mark >> 4);
        if done {
            self.executed += 1;
            if state & STATE_NON_INCREMENTING == 0 {
                self.regs
                    .set_field(DMA_STATE, STATE_METHOD, (method + 4) >> 2);
            }
            let count = self.regs.field(DMA_STATE, STATE_COUNT);
            self.regs.set_field(DMA_STATE, STATE_COUNT, count - 1);
            self.regs.set(DCOUNT, self.regs.get(DCOUNT) + 1);
        }
        Ok(done)
    }

    /// Decode a command word; returns where to fetch next.
    fn command(&mut self, word: u32, next: u32) -> Result<u32, u32> {
        self.regs.set(COMMAND_SHADOW, word);
        let in_subroutine = self.regs.get(SUBROUTINE) & 1 != 0;
        if word & 0xe000_0003 == 0x2000_0000 {
            self.regs.set(JUMP_SHADOW, next);
            return Ok(word & 0x1fff_ffff);
        }
        if word & 3 == 1 {
            self.regs.set(JUMP_SHADOW, next);
            return Ok(word & !3);
        }
        if word & 3 == 2 {
            if in_subroutine {
                return Err(ERROR_CALL);
            }
            self.regs.set(SUBROUTINE, next | 1);
            return Ok(word & !3);
        }
        if word == 0x0002_0000 {
            if !in_subroutine {
                return Err(ERROR_RETURN);
            }
            let to = self.regs.get(SUBROUTINE) & !3;
            self.regs.set_field(SUBROUTINE, 1, 0);
            return Ok(to);
        }
        let non_incrementing = match word & 0xe003_0003 {
            0 => 0,
            0x4000_0000 => STATE_NON_INCREMENTING,
            _ => return Err(ERROR_COMMAND),
        };
        let header = word & (STATE_METHOD | STATE_SUBCHANNEL | STATE_COUNT);
        self.regs.set(DMA_STATE, header | non_incrementing);
        self.regs.set(DCOUNT, 0);
        Ok(next)
    }
}
