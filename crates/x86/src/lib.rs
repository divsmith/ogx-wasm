//! Original Xbox CPU (Pentium III) core: the tier-0 interpreter.
//!
//! Scope: the integer instruction set in real and protected mode, segmentation, paging,
//! exceptions, x87 (`f64` arithmetic), MMX and SSE1. V86 mode, task switching and PAE are
//! not implemented and are reported as [`Exit::Unimplemented`].

pub mod bus;
pub use bus::Bus;

mod alu;
mod exec;
mod exec0f;
mod f80;
mod fpu;
mod mem;
mod msr;
mod simd;
mod system;
#[cfg(test)]
mod tests;

pub use f80::F80;
pub use fpu::Fpu;
pub use mem::Tlb;
pub use msr::Msrs;

/// General register indices into [`Cpu::regs`].
pub const EAX: usize = 0;
pub const ECX: usize = 1;
pub const EDX: usize = 2;
pub const EBX: usize = 3;
pub const ESP: usize = 4;
pub const EBP: usize = 5;
pub const ESI: usize = 6;
pub const EDI: usize = 7;

/// Segment register indices into [`Cpu::segs`].
pub const ES: usize = 0;
pub const CS: usize = 1;
pub const SS: usize = 2;
pub const DS: usize = 3;
pub const FS: usize = 4;
pub const GS: usize = 5;

pub mod flags {
    pub const CF: u32 = 1;
    pub const PF: u32 = 1 << 2;
    pub const AF: u32 = 1 << 4;
    pub const ZF: u32 = 1 << 6;
    pub const SF: u32 = 1 << 7;
    pub const TF: u32 = 1 << 8;
    pub const IF: u32 = 1 << 9;
    pub const DF: u32 = 1 << 10;
    pub const OF: u32 = 1 << 11;
    pub const IOPL: u32 = 3 << 12;
    pub const NT: u32 = 1 << 14;
    pub const RF: u32 = 1 << 16;
    pub const VM: u32 = 1 << 17;
    pub const AC: u32 = 1 << 18;
    pub const ID: u32 = 1 << 21;
    pub const STATUS: u32 = CF | PF | AF | ZF | SF | OF;
}

pub const CR0_PE: u32 = 1;
pub const CR0_MP: u32 = 1 << 1;
pub const CR0_EM: u32 = 1 << 2;
pub const CR0_TS: u32 = 1 << 3;
pub const CR0_NE: u32 = 1 << 5;
pub const CR0_WP: u32 = 1 << 16;
pub const CR0_PG: u32 = 1 << 31;
pub const CR4_TSD: u32 = 1 << 2;
pub const CR4_DE: u32 = 1 << 3;
pub const CR4_PSE: u32 = 1 << 4;
pub const CR4_PAE: u32 = 1 << 5;
/// MXCSR bits a Pentium III implements (no denormals-are-zero).
pub(crate) const MXCSR_MASK: u32 = 0xFFBF;
pub const CR4_OSFXSR: u32 = 1 << 9;

/// A segment register with its cached ("hidden") descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Segment {
    pub selector: u16,
    pub base: u32,
    /// Limit in bytes (granularity already applied).
    pub limit: u32,
    /// Descriptor bits 40..55 with the limit nibble cleared: type, S, DPL, P, AVL, L, D/B, G.
    pub attr: u16,
}

impl Segment {
    /// D/B bit: 32-bit default operand size (CS) or stack pointer (SS).
    pub fn big(&self) -> bool {
        self.attr & 0x4000 != 0
    }
    pub fn dpl(&self) -> u8 {
        (self.attr >> 5) as u8 & 3
    }
    pub fn present(&self) -> bool {
        self.attr & 0x80 != 0
    }
}

/// GDTR / IDTR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DescTable {
    pub base: u32,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    /// Instruction budget used up.
    Budget,
    /// HLT: waiting for an interrupt.
    Halted,
    /// Triple fault.
    Shutdown,
    /// Something this core does not implement. CPU state is left at the start of the
    /// instruction (or of the event delivery) that needs it.
    Unimplemented { eip: u32, cs: u16, what: String },
}

/// Why an instruction did not complete.
#[derive(Debug)]
pub(crate) enum Fault {
    Exception(u8, Option<u32>),
    Unimpl(Box<str>),
}

pub(crate) type R<T> = Result<T, Fault>;

pub(crate) const DE: u8 = 0;
pub(crate) const DB: u8 = 1;
pub(crate) const BP: u8 = 3;
pub(crate) const OFLOW: u8 = 4;
pub(crate) const BR: u8 = 5;
pub(crate) const UD: u8 = 6;
pub(crate) const NM: u8 = 7;
pub(crate) const DFAULT: u8 = 8;
pub(crate) const TS: u8 = 10;
pub(crate) const NP: u8 = 11;
pub(crate) const SSF: u8 = 12;
pub(crate) const GP: u8 = 13;
pub(crate) const PFAULT: u8 = 14;

pub(crate) fn ud() -> Fault {
    Fault::Exception(UD, None)
}
pub(crate) fn gp(code: u32) -> Fault {
    Fault::Exception(GP, Some(code))
}

pub struct Cpu {
    /// eax ecx edx ebx esp ebp esi edi
    pub regs: [u32; 8],
    pub eip: u32,
    pub eflags: u32,
    /// es cs ss ds fs gs
    pub segs: [Segment; 6],
    pub cpl: u8,
    pub gdtr: DescTable,
    pub idtr: DescTable,
    pub ldtr: Segment,
    pub tr: Segment,
    pub cr0: u32,
    pub cr2: u32,
    pub cr3: u32,
    pub cr4: u32,
    pub dr: [u32; 8],
    pub mxcsr: u32,
    pub fpu: Fpu,
    pub msrs: Msrs,
    pub halted: bool,
    pub shutdown: bool,
    /// Most recent exception raised (vector, error code, faulting EIP), for diagnostics.
    pub last_exception: Option<(u8, Option<u32>, u32)>,
    pub tlb: Tlb,
    /// Interrupts and single-step traps are held off for one instruction (STI, MOV SS).
    pub(crate) inhibit_irq: bool,
    pub(crate) inhibit_tf: bool,
    /// EIP of the instruction being executed.
    pub(crate) insn_eip: u32,
    /// Code bytes from `insn_eip` on. `code_len` of them may be used: they are in
    /// the same page, inside the CS limit and within the longest instruction.
    pub(crate) code: [u8; 16],
    pub(crate) code_len: u32,
    /// Segments and CPL as they were before the instruction, once it changes them.
    old_segs: ([Segment; 6], u8),
    segs_touched: bool,
    instructions: u64,
}

/// Register state restored when an instruction or event delivery faults.
#[derive(Clone, Copy)]
pub(crate) struct Snapshot {
    regs: [u32; 8],
    eip: u32,
    eflags: u32,
    segs: [Segment; 6],
    cpl: u8,
}

impl Cpu {
    /// A CPU in the hardware reset state.
    pub fn new() -> Cpu {
        let data = Segment {
            selector: 0,
            base: 0,
            limit: 0xFFFF,
            attr: 0x0093,
        };
        let mut segs = [data; 6];
        segs[CS] = Segment {
            selector: 0xF000,
            base: 0xFFFF_0000,
            limit: 0xFFFF,
            attr: 0x009B,
        };
        let mut regs = [0; 8];
        regs[EDX] = msr::CPUID_SIGNATURE;
        Cpu {
            regs,
            eip: 0xFFF0,
            eflags: 2,
            segs,
            cpl: 0,
            gdtr: DescTable {
                base: 0,
                limit: 0xFFFF,
            },
            idtr: DescTable {
                base: 0,
                limit: 0xFFFF,
            },
            ldtr: Segment {
                selector: 0,
                base: 0,
                limit: 0xFFFF,
                attr: 0x0082,
            },
            tr: Segment {
                selector: 0,
                base: 0,
                limit: 0xFFFF,
                attr: 0x008B,
            },
            cr0: 0x6000_0010,
            cr2: 0,
            cr3: 0,
            cr4: 0,
            dr: [0, 0, 0, 0, 0, 0, 0xFFFF_0FF0, 0x400],
            mxcsr: 0x1F80,
            fpu: Fpu::default(),
            msrs: Msrs::default(),
            halted: false,
            shutdown: false,
            last_exception: None,
            tlb: Tlb::default(),
            inhibit_irq: false,
            inhibit_tf: false,
            insn_eip: 0xFFF0,
            code: [0; 16],
            code_len: 0,
            old_segs: (segs, 0),
            segs_touched: false,
            instructions: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Cpu::new();
    }

    /// Instructions retired (each REP iteration counts as one).
    pub fn instructions(&self) -> u64 {
        self.instructions
    }

    pub(crate) fn pe(&self) -> bool {
        self.cr0 & CR0_PE != 0
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            regs: self.regs,
            eip: self.eip,
            eflags: self.eflags,
            segs: self.segs,
            cpl: self.cpl,
        }
    }

    pub(crate) fn restore(&mut self, s: &Snapshot) {
        self.regs = s.regs;
        self.eip = s.eip;
        self.eflags = s.eflags;
        self.segs = s.segs;
        self.cpl = s.cpl;
    }

    /// Call before changing `segs` or `cpl`, so that a fault can undo it.
    pub(crate) fn touch_segs(&mut self) {
        if !self.segs_touched {
            self.segs_touched = true;
            self.old_segs = (self.segs, self.cpl);
        }
    }

    /// Undo the register changes of an instruction that faulted.
    #[cold]
    fn undo(&mut self, regs: [u32; 8], eflags: u32) {
        self.regs = regs;
        self.eip = self.insn_eip;
        self.eflags = eflags;
        if self.segs_touched {
            (self.segs, self.cpl) = self.old_segs;
        }
    }

    /// Fetch the code bytes of the next instruction, if that cannot fault.
    #[inline]
    fn prefetch<B: Bus>(&mut self, bus: &mut B) {
        self.code_len = 0;
        let cs = &self.segs[CS];
        let Some(room) = cs.limit.checked_sub(self.eip) else {
            return;
        };
        let lin = cs.base.wrapping_add(self.eip);
        let Ok(pa) = self.translate(bus, lin, false, self.cpl == 3) else {
            return; // raised again by the first fetch
        };
        if let Some(code) = bus.code(pa) {
            self.code = code;
            self.code_len = (0x1000 - (lin & 0xFFF)).min(15).min(room.saturating_add(1));
        }
    }

    fn unimplemented(&self, what: impl Into<String>) -> Exit {
        Exit::Unimplemented {
            eip: self.eip,
            cs: self.segs[CS].selector,
            what: what.into(),
        }
    }

    /// Execute up to `max` instructions.
    pub fn run<B: Bus>(&mut self, bus: &mut B, max: u64) -> Exit {
        let mut left = max;
        loop {
            if self.shutdown {
                return Exit::Shutdown;
            }
            // Checked first so that an STI or MOV SS shadow survives across calls.
            if left == 0 && !self.halted {
                return Exit::Budget;
            }
            // Sample interrupts between instructions.
            if self.inhibit_irq {
                self.inhibit_irq = false;
            } else if self.eflags & flags::IF != 0 && bus.irq_pending() {
                self.halted = false;
                let vector = bus.irq_ack();
                if let Some(exit) = self.external_interrupt(bus, vector) {
                    return exit;
                }
            }
            if self.halted {
                return Exit::Halted;
            }
            if left == 0 {
                return Exit::Budget;
            }
            left -= 1;

            let tf = self.eflags & flags::TF != 0;
            self.inhibit_tf = false;
            self.insn_eip = self.eip;
            self.segs_touched = false;
            let (regs, eflags) = (self.regs, self.eflags);
            #[cfg(debug_assertions)]
            let (segs, cpl) = (self.segs, self.cpl);
            self.prefetch(bus);
            let result = self.exec_one(bus);
            if result.is_err() {
                self.undo(regs, eflags);
                #[cfg(debug_assertions)]
                assert!(segs == self.segs && cpl == self.cpl, "missing touch_segs");
            }
            match result {
                Ok(()) => {
                    self.instructions += 1;
                    if tf && !self.inhibit_tf {
                        self.dr[6] |= 1 << 14;
                        if let Some(exit) = self.exception(bus, DB, None) {
                            return exit;
                        }
                    }
                }
                Err(Fault::Exception(vector, code)) => {
                    self.inhibit_irq = false;
                    if let Some(exit) = self.exception(bus, vector, code) {
                        return exit;
                    }
                }
                Err(Fault::Unimpl(what)) => {
                    return self.unimplemented(what);
                }
            }
        }
    }

    /// Registers, segments and control registers, for crash dumps.
    pub fn dump(&self) -> String {
        use std::fmt::Write;
        let r = &self.regs;
        let mut s = String::new();
        let _ = writeln!(
            s,
            "CS:EIP={:04x}:{:08x} (linear {:08x}) EFLAGS={:08x} CPL={} insns={}{}{}",
            self.segs[CS].selector,
            self.eip,
            self.segs[CS].base.wrapping_add(self.eip),
            self.eflags,
            self.cpl,
            self.instructions,
            if self.halted { " HALTED" } else { "" },
            if self.shutdown { " SHUTDOWN" } else { "" },
        );
        let _ = writeln!(
            s,
            "EAX={:08x} ECX={:08x} EDX={:08x} EBX={:08x}",
            r[0], r[1], r[2], r[3]
        );
        let _ = writeln!(
            s,
            "ESP={:08x} EBP={:08x} ESI={:08x} EDI={:08x}",
            r[4], r[5], r[6], r[7]
        );
        let named = ["ES", "CS", "SS", "DS", "FS", "GS"]
            .iter()
            .zip(self.segs.iter())
            .chain([(&"LDTR", &self.ldtr), (&"TR", &self.tr)]);
        for (name, seg) in named {
            let _ = writeln!(
                s,
                "{name:<4}={:04x} base={:08x} limit={:08x} attr={:04x}",
                seg.selector, seg.base, seg.limit, seg.attr
            );
        }
        let _ = writeln!(
            s,
            "GDTR={:08x}/{:04x} IDTR={:08x}/{:04x}",
            self.gdtr.base, self.gdtr.limit, self.idtr.base, self.idtr.limit
        );
        let _ = writeln!(
            s,
            "CR0={:08x} CR2={:08x} CR3={:08x} CR4={:08x}",
            self.cr0, self.cr2, self.cr3, self.cr4
        );
        if let Some((v, code, eip)) = self.last_exception {
            let _ = writeln!(s, "last exception {v} error {code:x?} at EIP={eip:08x}");
        }
        s
    }
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}
