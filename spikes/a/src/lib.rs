//! Spike A: a tier-0 x86 (32-bit protected mode, flat segments, paging) interpreter
//! compiled to WASM. It decodes real x86 encodings on every execution (no decode
//! cache), keeps flags lazily, and reaches guest memory through a software TLB that
//! is filled by walking the guest page tables. Spike B's JIT modules share the same
//! linear-memory layout and call the `h_*` exports as their slow-path helpers.
//! Not a CPU core: no exceptions, segments, FPU/SSE, or privileged instructions.
#![no_std]
#![allow(clippy::missing_safety_doc)]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

// Fixed linear-memory layout (mirrored in machine.mjs and ../b/jit.mjs).
pub const STATE: u32 = 0x10_0000;
pub const TLB: u32 = 0x11_0000; // 1024 x {read_tag, write_tag, addend, pad}
pub const PAGEVER: u32 = 0x13_0000; // u32 per physical page
pub const CODEPAGE: u32 = 0x14_0000; // u8 per physical page
pub const RAM: u32 = 0x100_0000;
pub const RAM_SIZE: u32 = 0x100_0000;

const EAX: usize = 0;
const ECX: usize = 1;
const EDX: usize = 2;
const ESP: usize = 4;
const EBP: usize = 5;
const ESI: usize = 6;
const EDI: usize = 7;

#[repr(C)]
pub struct State {
    r: [u32; 8],     // 0
    eip: u32,        // 32
    cc_op: u32,      // 36: kind | size_log2 << 8
    cc_res: u32,     // 40
    cc_a: u32,       // 44
    cc_b: u32,       // 48
    halted: u32,     // 52
    irq: u32,        // 56
    cr3: u32,        // 60
    retired: u64,    // 64
    df: u32,         // 72
    fault: u32,      // 76
    tlb_miss: u32,   // 80
    rep_iters: u32,  // 84
}

const F_EXPL: u32 = 0; // cc_a holds EFLAGS bits
const F_ADD: u32 = 1;
const F_SUB: u32 = 2;
const F_LOGIC: u32 = 3;
const F_INC: u32 = 4; // cc_a = preserved CF
const F_DEC: u32 = 5; // cc_a = preserved CF
const F_SHIFT: u32 = 6; // cc_a = CF, cc_b = OF
const F_ADC1: u32 = 7; // add with carry-in 1
const F_SBB1: u32 = 8; // subtract with borrow-in 1

const CF: u32 = 1;
const PF: u32 = 4;
const ZF: u32 = 0x40;
const SF: u32 = 0x80;
const DF: u32 = 0x400;
const OF: u32 = 0x800;

#[inline(always)]
unsafe fn rd32(p: u32) -> u32 {
    (p as *const u32).read_unaligned()
}
#[inline(always)]
unsafe fn wr32(p: u32, v: u32) {
    (p as *mut u32).write_unaligned(v)
}
#[inline(always)]
unsafe fn st() -> &'static mut State {
    &mut *(STATE as *mut State)
}

// ------------------------------------------------------------------ memory
unsafe fn translate(s: &mut State, v: u32, write: bool) -> Option<u32> {
    s.tlb_miss = s.tlb_miss.wrapping_add(1);
    let pde = rd32(RAM + (s.cr3 & !0xfff) + (v >> 22) * 4);
    if pde & 1 == 0 {
        return None;
    }
    let (pa, rw) = if pde & 0x80 != 0 {
        ((pde & 0xffc0_0000) | (v & 0x003f_f000), pde & 2)
    } else {
        let pte = rd32(RAM + (pde & !0xfff) + ((v >> 12) & 0x3ff) * 4);
        if pte & 1 == 0 {
            return None;
        }
        (pte & !0xfff, pte & pde & 2)
    };
    if pa >= RAM_SIZE || (write && rw == 0) {
        return None; // MMIO / protection: out of scope for the spike
    }
    let vpage = v & !0xfff;
    let code = *((CODEPAGE + (pa >> 12)) as *const u8) != 0;
    if write && code {
        let ver = PAGEVER + (pa >> 12) * 4;
        wr32(ver, rd32(ver).wrapping_add(1));
    }
    let e = TLB + ((v >> 12) & 1023) * 16;
    wr32(e, vpage);
    wr32(e + 4, if rw != 0 && !code { vpage } else { 1 });
    wr32(e + 8, RAM.wrapping_add(pa).wrapping_sub(vpage));
    Some(RAM + pa + (v & 0xfff))
}

#[inline(never)]
unsafe fn load_slow(s: &mut State, v: u32, n: u32) -> u32 {
    if (v & 0xfff) + n > 0x1000 {
        let mut r = 0;
        for i in 0..n {
            r |= load_slow(s, v.wrapping_add(i), 1) << (8 * i);
        }
        return r;
    }
    match translate(s, v, false) {
        Some(h) => match n {
            1 => *(h as *const u8) as u32,
            2 => (h as *const u16).read_unaligned() as u32,
            _ => rd32(h),
        },
        None => {
            s.fault = 0x0e00_0000 | (v >> 12);
            0
        }
    }
}

#[inline(never)]
unsafe fn store_slow(s: &mut State, v: u32, val: u32, n: u32) {
    if (v & 0xfff) + n > 0x1000 {
        for i in 0..n {
            store_slow(s, v.wrapping_add(i), val >> (8 * i), 1);
        }
        return;
    }
    match translate(s, v, true) {
        Some(h) => match n {
            1 => *(h as *mut u8) = val as u8,
            2 => (h as *mut u16).write_unaligned(val as u16),
            _ => wr32(h, val),
        },
        None => s.fault = 0x0e00_0000 | (v >> 12),
    }
}

/// `sz` is log2 of the access size.
#[inline(always)]
unsafe fn load(s: &mut State, v: u32, sz: u32) -> u32 {
    let n = 1u32 << sz;
    let e = TLB + ((v >> 12) & 1023) * 16;
    if rd32(e) == (v.wrapping_add(n - 1) & !0xfff) {
        let h = v.wrapping_add(rd32(e + 8));
        match sz {
            0 => *(h as *const u8) as u32,
            1 => (h as *const u16).read_unaligned() as u32,
            _ => rd32(h),
        }
    } else {
        load_slow(s, v, n)
    }
}

#[inline(always)]
unsafe fn store(s: &mut State, v: u32, val: u32, sz: u32) {
    let n = 1u32 << sz;
    let e = TLB + ((v >> 12) & 1023) * 16;
    if rd32(e + 4) == (v.wrapping_add(n - 1) & !0xfff) {
        let h = v.wrapping_add(rd32(e + 8));
        match sz {
            0 => *(h as *mut u8) = val as u8,
            1 => (h as *mut u16).write_unaligned(val as u16),
            _ => wr32(h, val),
        }
    } else {
        store_slow(s, v, val, n)
    }
}

// ------------------------------------------------------------------ flags
#[inline(always)]
fn mask(sz: u32) -> u32 {
    match sz {
        0 => 0xff,
        1 => 0xffff,
        _ => 0xffff_ffff,
    }
}
#[inline(always)]
fn sign(sz: u32) -> u32 {
    match sz {
        0 => 0x80,
        1 => 0x8000,
        _ => 0x8000_0000,
    }
}
#[inline(always)]
fn set_cc(s: &mut State, kind: u32, sz: u32, res: u32, a: u32, b: u32) {
    s.cc_op = kind | (sz << 8);
    s.cc_res = res;
    s.cc_a = a;
    s.cc_b = b;
}
#[inline(always)]
fn cf(s: &State) -> bool {
    match s.cc_op & 0xff {
        F_ADD => s.cc_res < s.cc_a,
        F_SUB => s.cc_a < s.cc_b,
        F_LOGIC => false,
        F_ADC1 => s.cc_res <= s.cc_a,
        F_SBB1 => s.cc_a <= s.cc_b,
        _ => s.cc_a & CF != 0, // EXPL, INC, DEC, SHIFT keep CF in cc_a bit 0
    }
}
#[inline(always)]
fn zf(s: &State) -> bool {
    if s.cc_op & 0xff == F_EXPL {
        s.cc_a & ZF != 0
    } else {
        s.cc_res == 0
    }
}
#[inline(always)]
fn sf(s: &State) -> bool {
    if s.cc_op & 0xff == F_EXPL {
        s.cc_a & SF != 0
    } else {
        s.cc_res & sign(s.cc_op >> 8) != 0
    }
}
#[inline(always)]
fn pf(s: &State) -> bool {
    if s.cc_op & 0xff == F_EXPL {
        s.cc_a & PF != 0
    } else {
        (s.cc_res as u8).count_ones() & 1 == 0
    }
}
#[inline(always)]
fn of(s: &State) -> bool {
    let sg = sign(s.cc_op >> 8);
    match s.cc_op & 0xff {
        F_ADD | F_ADC1 => !(s.cc_a ^ s.cc_b) & (s.cc_a ^ s.cc_res) & sg != 0,
        F_SUB | F_SBB1 => (s.cc_a ^ s.cc_b) & (s.cc_a ^ s.cc_res) & sg != 0,
        F_LOGIC => false,
        F_INC => s.cc_res == sg,
        F_DEC => s.cc_res == sg - 1,
        F_SHIFT => s.cc_b != 0,
        _ => s.cc_a & OF != 0,
    }
}
fn eflags(s: &State) -> u32 {
    let mut f = 2;
    if cf(s) {
        f |= CF;
    }
    if pf(s) {
        f |= PF;
    }
    if zf(s) {
        f |= ZF;
    }
    if sf(s) {
        f |= SF;
    }
    if of(s) {
        f |= OF;
    }
    if s.df != 0 {
        f |= DF;
    }
    f
}
#[inline(always)]
fn cond(s: &State, cc: u32) -> bool {
    let v = match cc >> 1 {
        0 => of(s),
        1 => cf(s),
        2 => zf(s),
        3 => cf(s) || zf(s),
        4 => sf(s),
        5 => pf(s),
        6 => sf(s) != of(s),
        _ => zf(s) || sf(s) != of(s),
    };
    v ^ (cc & 1 != 0)
}

// ------------------------------------------------------------------ operands
#[derive(Clone, Copy)]
struct Rm {
    mem: bool,
    addr: u32, // register index when !mem
    reg: usize,
}

struct Fetch {
    pc: u32,
    page: u32,
    addend: u32,
}

impl Fetch {
    #[inline(always)]
    unsafe fn u8(&mut self, s: &mut State) -> u32 {
        if self.pc & !0xfff != self.page {
            match translate(s, self.pc, false) {
                Some(h) => {
                    self.page = self.pc & !0xfff;
                    self.addend = h.wrapping_sub(self.pc);
                }
                None => {
                    s.fault = 0x0f00_0000 | (self.pc >> 12);
                    return 0xf4;
                }
            }
        }
        let b = *(self.pc.wrapping_add(self.addend) as *const u8);
        self.pc = self.pc.wrapping_add(1);
        b as u32
    }
    #[inline(always)]
    unsafe fn i8(&mut self, s: &mut State) -> u32 {
        self.u8(s) as u8 as i8 as u32
    }
    #[inline(always)]
    unsafe fn u32(&mut self, s: &mut State) -> u32 {
        if self.pc & !0xfff == self.page && self.pc & 0xfff <= 0xffc {
            let v = rd32(self.pc.wrapping_add(self.addend));
            self.pc = self.pc.wrapping_add(4);
            v
        } else {
            let mut v = 0;
            for i in 0..4 {
                v |= self.u8(s) << (8 * i);
            }
            v
        }
    }
    #[inline(always)]
    unsafe fn imm(&mut self, s: &mut State, sz: u32) -> u32 {
        match sz {
            0 => self.u8(s),
            1 => {
                let l = self.u8(s);
                l | self.u8(s) << 8
            }
            _ => self.u32(s),
        }
    }
    #[inline(always)]
    unsafe fn modrm(&mut self, s: &mut State) -> Rm {
        let m = self.u8(s);
        let md = m >> 6;
        let reg = ((m >> 3) & 7) as usize;
        let rm = (m & 7) as usize;
        if md == 3 {
            return Rm { mem: false, addr: rm as u32, reg };
        }
        let mut addr;
        if rm == 4 {
            let sib = self.u8(s);
            let idx = ((sib >> 3) & 7) as usize;
            let base = (sib & 7) as usize;
            addr = if base == 5 && md == 0 { self.u32(s) } else { s.r[base] };
            if idx != 4 {
                addr = addr.wrapping_add(s.r[idx] << (sib >> 6));
            }
        } else if rm == 5 && md == 0 {
            addr = self.u32(s);
        } else {
            addr = s.r[rm];
        }
        if md == 1 {
            addr = addr.wrapping_add(self.i8(s));
        } else if md == 2 {
            addr = addr.wrapping_add(self.u32(s));
        }
        Rm { mem: true, addr, reg }
    }
}

#[inline(always)]
fn get_reg(s: &State, r: usize, sz: u32) -> u32 {
    match sz {
        0 => {
            if r < 4 {
                s.r[r] & 0xff
            } else {
                (s.r[r - 4] >> 8) & 0xff
            }
        }
        1 => s.r[r] & 0xffff,
        _ => s.r[r],
    }
}
#[inline(always)]
fn set_reg(s: &mut State, r: usize, sz: u32, v: u32) {
    match sz {
        0 => {
            if r < 4 {
                s.r[r] = (s.r[r] & !0xff) | (v & 0xff);
            } else {
                s.r[r - 4] = (s.r[r - 4] & !0xff00) | ((v & 0xff) << 8);
            }
        }
        1 => s.r[r] = (s.r[r] & !0xffff) | (v & 0xffff),
        _ => s.r[r] = v,
    }
}
#[inline(always)]
unsafe fn get_rm(s: &mut State, m: Rm, sz: u32) -> u32 {
    if m.mem {
        load(s, m.addr, sz)
    } else {
        get_reg(s, m.addr as usize, sz)
    }
}
#[inline(always)]
unsafe fn set_rm(s: &mut State, m: Rm, sz: u32, v: u32) {
    if m.mem {
        store(s, m.addr, v, sz)
    } else {
        set_reg(s, m.addr as usize, sz, v)
    }
}
#[inline(always)]
unsafe fn push(s: &mut State, v: u32) {
    let sp = s.r[ESP].wrapping_sub(4);
    store(s, sp, v, 2);
    s.r[ESP] = sp;
}
#[inline(always)]
unsafe fn pop(s: &mut State) -> u32 {
    let v = load(s, s.r[ESP], 2);
    s.r[ESP] = s.r[ESP].wrapping_add(4);
    v
}

/// ADD/OR/ADC/SBB/AND/SUB/XOR/CMP. Returns the result (CMP returns `a`).
#[inline(always)]
fn alu(s: &mut State, op: u32, a: u32, b: u32, sz: u32) -> u32 {
    let m = mask(sz);
    match op {
        0 => {
            let r = a.wrapping_add(b) & m;
            set_cc(s, F_ADD, sz, r, a, b);
            r
        }
        1 => {
            let r = a | b;
            set_cc(s, F_LOGIC, sz, r, 0, 0);
            r
        }
        2 => {
            let c = cf(s) as u32;
            let r = a.wrapping_add(b).wrapping_add(c) & m;
            set_cc(s, if c != 0 { F_ADC1 } else { F_ADD }, sz, r, a, b);
            r
        }
        3 => {
            let c = cf(s) as u32;
            let r = a.wrapping_sub(b).wrapping_sub(c) & m;
            set_cc(s, if c != 0 { F_SBB1 } else { F_SUB }, sz, r, a, b);
            r
        }
        4 => {
            let r = a & b;
            set_cc(s, F_LOGIC, sz, r, 0, 0);
            r
        }
        5 => {
            let r = a.wrapping_sub(b) & m;
            set_cc(s, F_SUB, sz, r, a, b);
            r
        }
        6 => {
            let r = a ^ b;
            set_cc(s, F_LOGIC, sz, r, 0, 0);
            r
        }
        _ => {
            set_cc(s, F_SUB, sz, a.wrapping_sub(b) & m, a, b);
            a
        }
    }
}

#[inline(always)]
fn incdec(s: &mut State, v: u32, sz: u32, dec: bool) -> u32 {
    let c = cf(s) as u32;
    let r = if dec { v.wrapping_sub(1) } else { v.wrapping_add(1) } & mask(sz);
    set_cc(s, if dec { F_DEC } else { F_INC }, sz, r, c, 0);
    r
}

fn shift(s: &mut State, op: u32, v: u32, cnt: u32, sz: u32) -> u32 {
    let bits = 8u32 << sz;
    let c = cnt & 31;
    if c == 0 {
        return v;
    }
    let m = mask(sz);
    let sg = sign(sz);
    match op {
        4 | 6 => {
            let w = (v as u64) << c;
            let r = w as u32 & m;
            let cout = ((w >> bits) & 1) as u32;
            set_cc(s, F_SHIFT, sz, r, cout, ((r & sg != 0) as u32) ^ cout);
            r
        }
        5 => {
            let r = v >> c;
            set_cc(s, F_SHIFT, sz, r, (v >> (c - 1)) & 1, (v & sg != 0) as u32);
            r
        }
        7 => {
            let x = ((v << (32 - bits)) as i32) >> (32 - bits);
            let r = (x >> c) as u32 & m;
            set_cc(s, F_SHIFT, sz, r, ((x >> (c - 1)) & 1) as u32, 0);
            r
        }
        0 | 1 => {
            let k = c % bits;
            let r = if k == 0 {
                v
            } else if op == 0 {
                ((v << k) | (v >> (bits - k))) & m
            } else {
                ((v >> k) | (v << (bits - k))) & m
            };
            let cout = if op == 0 { r & 1 } else { (r & sg != 0) as u32 };
            let ovf = if op == 0 {
                ((r & sg != 0) as u32) ^ cout
            } else {
                ((r & sg != 0) as u32) ^ ((r & (sg >> 1) != 0) as u32)
            };
            let f = (eflags(s) & !(CF | OF)) | cout | (ovf * OF);
            set_cc(s, F_EXPL, sz, 0, f, 0);
            r
        }
        _ => {
            s.fault = 0x100 | op; // RCL/RCR not implemented
            v
        }
    }
}

// ------------------------------------------------------------------ strings
unsafe fn string_op(s: &mut State, op: u32, sz: u32, rep: u32) {
    let step = if s.df != 0 { 0u32.wrapping_sub(1 << sz) } else { 1 << sz };
    loop {
        if rep != 0 {
            if s.r[ECX] == 0 {
                break;
            }
            s.r[ECX] -= 1;
            s.rep_iters = s.rep_iters.wrapping_add(1);
        }
        match op {
            0xa4 => {
                let v = load(s, s.r[ESI], sz);
                store(s, s.r[EDI], v, sz);
                s.r[ESI] = s.r[ESI].wrapping_add(step);
                s.r[EDI] = s.r[EDI].wrapping_add(step);
            }
            0xaa => {
                store(s, s.r[EDI], get_reg(s, EAX, sz), sz);
                s.r[EDI] = s.r[EDI].wrapping_add(step);
            }
            0xac => {
                let v = load(s, s.r[ESI], sz);
                set_reg(s, EAX, sz, v);
                s.r[ESI] = s.r[ESI].wrapping_add(step);
            }
            0xa6 => {
                let a = load(s, s.r[ESI], sz);
                let b = load(s, s.r[EDI], sz);
                alu(s, 7, a, b, sz);
                s.r[ESI] = s.r[ESI].wrapping_add(step);
                s.r[EDI] = s.r[EDI].wrapping_add(step);
            }
            _ => {
                let a = get_reg(s, EAX, sz);
                let b = load(s, s.r[EDI], sz);
                alu(s, 7, a, b, sz);
                s.r[EDI] = s.r[EDI].wrapping_add(step);
            }
        }
        if rep == 0 || s.fault != 0 {
            break;
        }
        if (op == 0xa6 || op == 0xae) && zf(s) != (rep == 0xf3) {
            break;
        }
    }
}

// ------------------------------------------------------------------ execute
/// Runs until `budget` instructions retire, HLT, a fault, or a pending interrupt
/// is seen at a control transfer. A REP string instruction counts as one.
unsafe fn exec(budget: u32) -> u32 {
    let s = st();
    let mut n = 0u32;
    let mut f = Fetch { pc: s.eip, page: 1, addend: 0 };
    while n < budget && s.halted == 0 && s.fault == 0 {
        let start = f.pc;
        let mut osz = 2u32;
        let mut rep = 0u32;
        let mut op = f.u8(s);
        loop {
            match op {
                0x66 => osz = 1,
                0xf2 | 0xf3 => rep = op,
                0x26 | 0x2e | 0x36 | 0x3e | 0xf0 => {} // flat segments / LOCK
                _ => break,
            }
            op = f.u8(s);
        }
        n += 1;
        let mut branched = false;
        match op {
            0x00..=0x3f if op & 7 < 6 => {
                let a = op >> 3;
                let sz = if op & 1 == 0 { 0 } else { osz };
                match op & 7 {
                    0 | 1 => {
                        let m = f.modrm(s);
                        let x = get_rm(s, m, sz);
                        let y = get_reg(s, m.reg, sz);
                        let r = alu(s, a, x, y, sz);
                        if a != 7 {
                            set_rm(s, m, sz, r);
                        }
                    }
                    2 | 3 => {
                        let m = f.modrm(s);
                        let y = get_rm(s, m, sz);
                        let x = get_reg(s, m.reg, sz);
                        let r = alu(s, a, x, y, sz);
                        if a != 7 {
                            set_reg(s, m.reg, sz, r);
                        }
                    }
                    _ => {
                        let y = f.imm(s, sz);
                        let x = get_reg(s, EAX, sz);
                        let r = alu(s, a, x, y, sz);
                        if a != 7 {
                            set_reg(s, EAX, sz, r);
                        }
                    }
                }
            }
            0x40..=0x4f => {
                let r = (op & 7) as usize;
                let v = get_reg(s, r, osz);
                let v = incdec(s, v, osz, op >= 0x48);
                set_reg(s, r, osz, v);
            }
            0x50..=0x57 => {
                let v = s.r[(op & 7) as usize];
                push(s, v);
            }
            0x58..=0x5f => {
                let v = pop(s);
                s.r[(op & 7) as usize] = v;
            }
            0x68 => {
                let v = f.u32(s);
                push(s, v);
            }
            0x6a => {
                let v = f.i8(s);
                push(s, v);
            }
            0x69 | 0x6b => {
                let m = f.modrm(s);
                let a = get_rm(s, m, 2) as i32 as i64;
                let b = if op == 0x6b { f.i8(s) } else { f.u32(s) } as i32 as i64;
                let p = a * b;
                let r = p as u32;
                set_reg(s, m.reg, 2, r);
                let o = (p != r as i32 as i64) as u32;
                set_cc(s, F_SHIFT, 2, r, o, o);
            }
            0x70..=0x7f => {
                let d = f.i8(s);
                if cond(s, op & 15) {
                    f.pc = f.pc.wrapping_add(d);
                }
                branched = true;
            }
            0x80 | 0x81 | 0x83 => {
                let sz = if op == 0x80 { 0 } else { osz };
                let m = f.modrm(s);
                let y = if op == 0x83 { f.i8(s) & mask(sz) } else { f.imm(s, sz) };
                let x = get_rm(s, m, sz);
                let a = m.reg as u32;
                let r = alu(s, a, x, y, sz);
                if a != 7 {
                    set_rm(s, m, sz, r);
                }
            }
            0x84 | 0x85 => {
                let sz = if op == 0x84 { 0 } else { osz };
                let m = f.modrm(s);
                let r = get_rm(s, m, sz) & get_reg(s, m.reg, sz);
                set_cc(s, F_LOGIC, sz, r, 0, 0);
            }
            0x86 | 0x87 => {
                let sz = if op == 0x86 { 0 } else { osz };
                let m = f.modrm(s);
                let a = get_rm(s, m, sz);
                let b = get_reg(s, m.reg, sz);
                set_rm(s, m, sz, b);
                set_reg(s, m.reg, sz, a);
            }
            0x88 | 0x89 => {
                let sz = if op == 0x88 { 0 } else { osz };
                let m = f.modrm(s);
                let v = get_reg(s, m.reg, sz);
                set_rm(s, m, sz, v);
            }
            0x8a | 0x8b => {
                let sz = if op == 0x8a { 0 } else { osz };
                let m = f.modrm(s);
                let v = get_rm(s, m, sz);
                set_reg(s, m.reg, sz, v);
            }
            0x8d => {
                let m = f.modrm(s);
                set_reg(s, m.reg, osz, m.addr);
            }
            0x90..=0x97 => {
                let r = (op & 7) as usize;
                let a = get_reg(s, EAX, osz);
                let b = get_reg(s, r, osz);
                set_reg(s, EAX, osz, b);
                set_reg(s, r, osz, a);
            }
            0x98 => {
                if osz == 2 {
                    s.r[EAX] = s.r[EAX] as u16 as i16 as u32;
                } else {
                    set_reg(s, EAX, 1, s.r[EAX] as u8 as i8 as u32);
                }
            }
            0x99 => s.r[EDX] = ((s.r[EAX] as i32) >> 31) as u32,
            0x9c => {
                let v = eflags(s);
                push(s, v);
            }
            0x9d => {
                let v = pop(s);
                s.df = v & DF;
                set_cc(s, F_EXPL, 2, 0, v, 0);
            }
            0xa0..=0xa3 => {
                let a = f.u32(s);
                let sz = if op & 1 == 0 { 0 } else { osz };
                if op < 0xa2 {
                    let v = load(s, a, sz);
                    set_reg(s, EAX, sz, v);
                } else {
                    store(s, a, get_reg(s, EAX, sz), sz);
                }
            }
            0xa4..=0xa7 | 0xaa..=0xaf => {
                let sz = if op & 1 == 0 { 0 } else { osz };
                string_op(s, op & !1, sz, rep);
            }
            0xa8 | 0xa9 => {
                let sz = if op == 0xa8 { 0 } else { osz };
                let r = f.imm(s, sz) & get_reg(s, EAX, sz);
                set_cc(s, F_LOGIC, sz, r, 0, 0);
            }
            0xb0..=0xb7 => {
                let v = f.u8(s);
                set_reg(s, (op & 7) as usize, 0, v);
            }
            0xb8..=0xbf => {
                let v = f.imm(s, osz);
                set_reg(s, (op & 7) as usize, osz, v);
            }
            0xc0 | 0xc1 | 0xd0..=0xd3 => {
                let sz = if op & 1 == 0 { 0 } else { osz };
                let m = f.modrm(s);
                let cnt = match op {
                    0xc0 | 0xc1 => f.u8(s),
                    0xd0 | 0xd1 => 1,
                    _ => s.r[ECX],
                };
                let v = get_rm(s, m, sz);
                let r = shift(s, m.reg as u32, v, cnt, sz);
                set_rm(s, m, sz, r);
            }
            0xc2 | 0xc3 => {
                let extra = if op == 0xc2 { f.imm(s, 1) } else { 0 };
                f.pc = pop(s);
                s.r[ESP] = s.r[ESP].wrapping_add(extra);
                branched = true;
            }
            0xc6 | 0xc7 => {
                let sz = if op == 0xc6 { 0 } else { osz };
                let m = f.modrm(s);
                let v = f.imm(s, sz);
                set_rm(s, m, sz, v);
            }
            0xc9 => {
                s.r[ESP] = s.r[EBP];
                s.r[EBP] = pop(s);
            }
            0xe8 => {
                let d = f.u32(s);
                push(s, f.pc);
                f.pc = f.pc.wrapping_add(d);
                branched = true;
            }
            0xe9 => {
                let d = f.u32(s);
                f.pc = f.pc.wrapping_add(d);
                branched = true;
            }
            0xeb => {
                let d = f.i8(s);
                f.pc = f.pc.wrapping_add(d);
                branched = true;
            }
            0xf4 => s.halted = 1,
            0xf5 | 0xf8 | 0xf9 => {
                let mut v = eflags(s);
                v = match op {
                    0xf5 => v ^ CF,
                    0xf8 => v & !CF,
                    _ => v | CF,
                };
                set_cc(s, F_EXPL, 2, 0, v, 0);
            }
            0xfa | 0xfb => {}
            0xfc => s.df = 0,
            0xfd => s.df = 1,
            0xf6 | 0xf7 => {
                let sz = if op == 0xf6 { 0 } else { osz };
                let m = f.modrm(s);
                let v = get_rm(s, m, sz);
                match m.reg {
                    0 | 1 => {
                        let r = v & f.imm(s, sz);
                        set_cc(s, F_LOGIC, sz, r, 0, 0);
                    }
                    2 => set_rm(s, m, sz, !v & mask(sz)),
                    3 => {
                        let r = alu(s, 5, 0, v, sz);
                        set_rm(s, m, sz, r);
                    }
                    k => muldiv(s, k as u32, v, sz),
                }
            }
            0xfe | 0xff => {
                let sz = if op == 0xfe { 0 } else { osz };
                let m = f.modrm(s);
                let v = get_rm(s, m, sz);
                match m.reg {
                    0 | 1 => {
                        let r = incdec(s, v, sz, m.reg == 1);
                        set_rm(s, m, sz, r);
                    }
                    2 => {
                        push(s, f.pc);
                        f.pc = v;
                        branched = true;
                    }
                    4 => {
                        f.pc = v;
                        branched = true;
                    }
                    6 => push(s, v),
                    _ => s.fault = 0x100 | op,
                }
            }
            0x0f => {
                let op2 = f.u8(s);
                match op2 {
                    0x1f => {
                        f.modrm(s);
                    }
                    0x40..=0x4f => {
                        let m = f.modrm(s);
                        let v = get_rm(s, m, osz);
                        if cond(s, op2 & 15) {
                            set_reg(s, m.reg, osz, v);
                        }
                    }
                    0x80..=0x8f => {
                        let d = f.u32(s);
                        if cond(s, op2 & 15) {
                            f.pc = f.pc.wrapping_add(d);
                        }
                        branched = true;
                    }
                    0x90..=0x9f => {
                        let m = f.modrm(s);
                        let v = cond(s, op2 & 15) as u32;
                        set_rm(s, m, 0, v);
                    }
                    0xa3 | 0xab | 0xb3 | 0xbb | 0xba => {
                        let mut m = f.modrm(s);
                        let (kind, bit) = if op2 == 0xba {
                            (m.reg as u32 - 4, f.u8(s))
                        } else {
                            let b = s.r[m.reg];
                            if m.mem {
                                m.addr = m.addr.wrapping_add((((b as i32) >> 5) * 4) as u32);
                            }
                            ((op2 >> 3) & 3, b)
                        };
                        let v = get_rm(s, m, osz);
                        let b = bit & ((8 << osz) - 1);
                        let c = (v >> b) & 1;
                        let fl = (eflags(s) & !CF) | c;
                        set_cc(s, F_EXPL, 2, 0, fl, 0);
                        match kind {
                            1 => set_rm(s, m, osz, v | (1 << b)),
                            2 => set_rm(s, m, osz, v & !(1 << b)),
                            3 => set_rm(s, m, osz, v ^ (1 << b)),
                            _ => {}
                        }
                    }
                    0xa4 | 0xa5 | 0xac | 0xad => {
                        let m = f.modrm(s);
                        let c = if op2 & 1 == 0 { f.u8(s) } else { s.r[ECX] } & 31;
                        let v = get_rm(s, m, 2);
                        let o = s.r[m.reg];
                        if c != 0 {
                            let left = op2 < 0xac;
                            let r = if left {
                                (v << c) | (o >> (32 - c))
                            } else {
                                (v >> c) | (o << (32 - c))
                            };
                            let cout = if left { (v >> (32 - c)) & 1 } else { (v >> (c - 1)) & 1 };
                            set_cc(s, F_SHIFT, 2, r, cout, ((r ^ v) >> 31) & 1);
                            set_rm(s, m, 2, r);
                        }
                    }
                    0xaf => {
                        let m = f.modrm(s);
                        let a = get_rm(s, m, osz) as i32 as i64;
                        let p = a * (s.r[m.reg] as i32 as i64);
                        let r = p as u32;
                        set_reg(s, m.reg, osz, r);
                        let o = (p != r as i32 as i64) as u32;
                        set_cc(s, F_SHIFT, osz, r & mask(osz), o, o);
                    }
                    0xb6 | 0xb7 => {
                        let m = f.modrm(s);
                        let v = get_rm(s, m, op2 & 1);
                        set_reg(s, m.reg, osz, v);
                    }
                    0xbe | 0xbf => {
                        let m = f.modrm(s);
                        let v = get_rm(s, m, op2 & 1);
                        let v = if op2 == 0xbe { v as u8 as i8 as u32 } else { v as u16 as i16 as u32 };
                        set_reg(s, m.reg, osz, v);
                    }
                    0xbc | 0xbd => {
                        let m = f.modrm(s);
                        let v = get_rm(s, m, osz);
                        if v != 0 {
                            let r = if op2 == 0xbc { v.trailing_zeros() } else { 31 - v.leading_zeros() };
                            set_reg(s, m.reg, osz, r);
                        }
                        let fl = if v == 0 { ZF } else { 0 };
                        set_cc(s, F_EXPL, 2, 0, fl, 0);
                    }
                    0xc8..=0xcf => {
                        let r = (op2 & 7) as usize;
                        s.r[r] = s.r[r].swap_bytes();
                    }
                    _ => s.fault = 0x200 | op2,
                }
            }
            _ => s.fault = 0x100 | op,
        }
        if s.fault != 0 {
            f.pc = start; // leave EIP at the faulting instruction
            n -= 1;
            break;
        }
        if branched && s.irq != 0 {
            break;
        }
    }
    s.eip = f.pc;
    s.retired += n as u64;
    n
}

#[inline(never)]
fn muldiv(s: &mut State, k: u32, v: u32, sz: u32) {
    if sz != 2 {
        s.fault = 0x300 | k; // 8/16-bit MUL/DIV not implemented
        return;
    }
    match k {
        4 | 5 => {
            let p = if k == 4 {
                s.r[EAX] as u64 * v as u64
            } else {
                (s.r[EAX] as i32 as i64 * v as i32 as i64) as u64
            };
            s.r[EAX] = p as u32;
            s.r[EDX] = (p >> 32) as u32;
            let o = if k == 4 { s.r[EDX] != 0 } else { p as i64 != p as i32 as i64 } as u32;
            set_cc(s, F_SHIFT, 2, p as u32, o, o);
        }
        _ => {
            let n = ((s.r[EDX] as u64) << 32) | s.r[EAX] as u64;
            if v == 0 {
                s.fault = 0x0300_0000;
                return;
            }
            let (q, r) = if k == 6 {
                let q = n / v as u64;
                if q > u32::MAX as u64 {
                    s.fault = 0x0300_0000;
                    return;
                }
                (q as u32, (n % v as u64) as u32)
            } else {
                let (a, b) = (n as i64, v as i32 as i64);
                match a.checked_div(b) {
                    Some(q) if q == q as i32 as i64 => (q as u32, (a % b) as u32),
                    _ => {
                        s.fault = 0x0300_0000;
                        return;
                    }
                }
            };
            s.r[EAX] = q;
            s.r[EDX] = r;
        }
    }
}

// ------------------------------------------------------------------ exports
#[no_mangle]
pub unsafe extern "C" fn tlb_flush() {
    for i in 0..1024 {
        wr32(TLB + i * 16, 1);
        wr32(TLB + i * 16 + 4, 1);
    }
}

/// One ~1 ms slice in the host scheduling contract: returns retired count.
#[no_mangle]
pub unsafe extern "C" fn run_slice(budget: u32) -> u32 {
    exec(budget)
}

// Slow-path helpers imported by Spike B's translated modules.
#[no_mangle]
pub unsafe extern "C" fn h_load(v: u32, sz: u32) -> u32 {
    load_slow(st(), v, 1 << sz)
}
#[no_mangle]
pub unsafe extern "C" fn h_store(v: u32, val: u32, sz: u32) {
    store_slow(st(), v, val, 1 << sz)
}
#[no_mangle]
pub unsafe extern "C" fn h_cond(cc: u32) -> u32 {
    cond(st(), cc) as u32
}
#[no_mangle]
pub unsafe extern "C" fn h_eflags() -> u32 {
    eflags(st())
}
/// Interpret exactly one instruction at state.eip (string ops, rare opcodes).
#[no_mangle]
pub unsafe extern "C" fn h_step() {
    exec(1);
}
