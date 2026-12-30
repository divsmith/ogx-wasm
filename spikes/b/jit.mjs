// Spike translator: 32-bit x86 basic blocks -> WASM functions, one module per
// 4 KB guest page. Shares the interpreter's memory layout (../a/machine.mjs) and
// uses its h_* exports for slow paths and rarely-translated instructions.
import { L, S } from '../a/machine.mjs';
import { buildModule, sleb, uleb, T, F, NIMPORT } from './wasm.mjs';

const JC_ENTRIES = 4096;
export const BUDGET = 88; // i32 in the state block
export const jcIndex = (eip) => (eip ^ (eip >>> 12)) & (JC_ENTRIES - 1);
const MAX_BLOCK = 128;
const CC = { op: 36, res: 40, a: 44, b: 48 };
const K = { ADD: 1, SUB: 2, LOGIC: 3, INC: 4, DEC: 5, SHIFT: 6 };
// locals: 0..7 = guest GPRs
const ADDR = 8, IDX = 9, RES = 10, A = 11, B = 12, TMP = 13, CCRES = 14, CCA = 15, CCB = 16, VAL = 17, TMP2 = 18;
const NLOCALS = 19;
const MASK = [0xff, 0xffff, -1], SIGN = [0x80, 0x8000, 0x80000000 | 0];

// ---------------------------------------------------------------- decoder
function reader(code, base, pc) {
  const r = {
    pc,
    u8() { const i = r.pc - base; if (i < 0 || i >= code.length) throw new RangeError('fetch outside code'); r.pc = (r.pc + 1) >>> 0; return code[i]; },
    i8() { return (r.u8() << 24) >> 24; },
    u16() { const l = r.u8(); return l | (r.u8() << 8); },
    u32() { const l = r.u16(); return (l | (r.u16() << 16)) >>> 0; },
    imm(sz) { return sz === 0 ? r.u8() : sz === 1 ? r.u16() : r.u32(); },
    modrm() {
      const m = r.u8(), md = m >> 6, reg = (m >> 3) & 7, rm = m & 7;
      if (md === 3) return { mem: false, reg, rm };
      let base_ = rm, index = -1, scale = 0, disp = 0;
      if (rm === 4) {
        const s = r.u8();
        index = (s >> 3) & 7; if (index === 4) index = -1;
        scale = s >> 6; base_ = s & 7;
      }
      if (base_ === 5 && md === 0) { base_ = -1; disp = r.u32() | 0; }
      if (md === 1) disp = r.i8(); else if (md === 2) disp = r.u32() | 0;
      return { mem: true, reg, base: base_, index, scale, disp };
    },
  };
  return r;
}

// ---------------------------------------------------------------- emitter
class Emit {
  constructor() { this.c = []; this.used = 0; this.dirty = 0; this.known = null; this.eip = 0; }
  op(...b) { for (const x of b) this.c.push(x); return this; }
  i(v) { this.c.push(0x41); const e = sleb(v); for (const x of e) this.c.push(x); return this; }
  get(l) { if (l < 8) this.used |= 1 << l; return this.op(0x20, l); }
  set(l) { if (l < 8) { this.used |= 1 << l; this.dirty |= 1 << l; } return this.op(0x21, l); }
  tee(l) { return this.op(0x22, l); }
  mem(opc, align, off) { this.op(opc, align); for (const x of uleb(off)) this.c.push(x); return this; }
  ld(off) { return this.mem(0x28, 2, off); }
  stw(off) { return this.mem(0x36, 2, off); }
  state(off) { return this.i(0).ld(L.STATE + off); }
  setState(off, valueFn) { this.i(0); valueFn(); return this.stw(L.STATE + off); }
  call(fn) { return this.op(0x10, fn); }

  // --- guest registers
  getReg(r, sz) {
    if (sz === 2) return this.get(r);
    if (sz === 1) return this.get(r).i(0xffff).op(0x71);
    return r < 4 ? this.get(r).i(0xff).op(0x71) : this.get(r - 4).i(8).op(0x76).i(0xff).op(0x71);
  }
  /** Stores local `src` into guest register `r` of size `sz`. */
  setReg(r, sz, src) {
    if (sz === 2) return this.get(src).set(r);
    const t = sz === 0 && r >= 4 ? r - 4 : r;
    const hi = sz === 0 && r >= 4;
    this.get(t).i(hi ? ~0xff00 : sz === 0 ? ~0xff : ~0xffff).op(0x71);
    this.get(src).i(MASK[sz]).op(0x71);
    if (hi) this.i(8).op(0x74);
    return this.op(0x72).set(t);
  }

  // --- write-back
  flushRegs() { for (let r = 0; r < 8; r++) if (this.dirty & (1 << r)) this.setState(r * 4, () => this.get(r)); return this; }
  flushFlags() {
    const k = this.known;
    if (!k) return this;
    this.setState(CC.op, () => this.i(k.kind | (k.sz << 8)));
    this.setState(CC.res, () => this.get(CCRES));
    this.setState(CC.a, () => this.get(CCA));
    this.setState(CC.b, () => this.get(CCB));
    return this;
  }

  // --- memory (address in local ADDR)
  ea(m) {
    let have = false;
    if (m.base >= 0) { this.get(m.base); have = true; }
    if (m.index >= 0) { this.get(m.index); if (m.scale) this.i(m.scale).op(0x74); if (have) this.op(0x6a); have = true; }
    if (!have) this.i(m.disp); else if (m.disp) this.i(m.disp).op(0x6a);
    return this;
  }
  tlbCheck(sz, tagOff) {
    const n = 1 << sz;
    this.get(ADDR).i(12).op(0x76).i(1023).op(0x71).i(4).op(0x74).tee(IDX).ld(L.TLB + tagOff);
    this.get(ADDR);
    if (n > 1) this.i(n - 1).op(0x6a);
    return this.i(-4096).op(0x71).op(0x46);
  }
  faultExit() {
    return this.state(S.FAULT).op(0x04, 0x40).i(this.eip | 0).op(0x0f, 0x0b);
  }
  /** Leaves the loaded value on the stack. */
  load(sz) {
    this.tlbCheck(sz, 0).op(0x04, 0x7f);
    this.get(ADDR).get(IDX).ld(L.TLB + 8).op(0x6a);
    this.mem([0x2d, 0x2f, 0x28][sz], sz, 0);
    this.op(0x05);
    this.flushRegs().flushFlags();
    this.get(ADDR).i(sz).call(F.h_load);
    this.faultExit();
    return this.op(0x0b);
  }
  /** Stores local `src` at [ADDR]. */
  store(sz, src) {
    this.tlbCheck(sz, 4).op(0x04, 0x40);
    this.get(ADDR).get(IDX).ld(L.TLB + 8).op(0x6a).get(src);
    this.mem([0x3a, 0x3b, 0x36][sz], sz, 0);
    this.op(0x05);
    this.flushRegs().flushFlags();
    this.get(ADDR).get(src).i(sz).call(F.h_store);
    this.faultExit();
    return this.op(0x0b);
  }
  getRm(m, sz) {
    if (!m.mem) return this.getReg(m.rm, sz);
    this.ea(m).set(ADDR);
    return this.load(sz);
  }
  /** Writes local `src` to r/m. `again` = ADDR already holds the address. */
  setRm(m, sz, src, again = false) {
    if (!m.mem) return this.setReg(m.rm, sz, src);
    if (!again) this.ea(m).set(ADDR);
    return this.store(sz, src);
  }
  push(src) {
    this.get(4).i(4).op(0x6b).set(ADDR);
    this.store(2, src);
    return this.get(ADDR).set(4);
  }
  /** Pops into local `dst`. */
  pop(dst) {
    this.get(4).set(ADDR);
    this.load(2).set(dst);
    return this.get(4).i(4).op(0x6a).set(4);
  }

  // --- flags
  setKnown(kind, sz) { this.known = { kind, sz }; return this; }
  helperCond(cc) { this.flushFlags(); return this.i(cc).call(F.h_cond); }
  sext(sz) { if (sz === 0) this.op(0xc0); else if (sz === 1) this.op(0xc1); return this; }
  /** Leaves 0/1 for x86 condition code `cc` on the stack. */
  cond(cc) {
    const k = this.known;
    if (!k) return this.helperCond(cc);
    const base = cc >> 1, { kind, sz } = k;
    const zf = () => this.get(CCRES).op(0x45);
    const sf = () => this.get(CCRES).i(SIGN[sz]).op(0x71).i(0).op(0x47);
    const cf = () => {
      if (kind === K.SUB) this.get(CCA).get(CCB).op(0x49);
      else if (kind === K.ADD) this.get(CCRES).get(CCA).op(0x49);
      else if (kind === K.LOGIC) this.i(0);
      else this.get(CCA).i(1).op(0x71);
    };
    const signedCmp = (op) => this.get(CCA).sext(sz).get(CCB).sext(sz).op(op);
    if (base === 1) cf();
    else if (base === 2) zf();
    else if (base === 4) sf();
    else if (base === 3) { if (kind === K.SUB) this.get(CCA).get(CCB).op(0x4d); else { cf(); zf(); this.op(0x72); } }
    else if (base === 6 && kind === K.SUB) signedCmp(0x48);
    else if (base === 6 && kind === K.LOGIC) sf();
    else if (base === 7 && kind === K.SUB) signedCmp(0x4c);
    else if (base === 7 && kind === K.LOGIC) { zf(); sf(); this.op(0x72); }
    else return this.helperCond(cc);
    if (cc & 1) this.op(0x45);
    return this;
  }

  /** ALU op `a` on locals A (dest) and B (src); result in RES. */
  alu(a, sz, live) {
    const m = MASK[sz];
    const trunc = () => { if (sz !== 2) this.i(m).op(0x71); };
    if (a === 2 || a === 3) { // ADC / SBB: kind depends on the runtime carry
      this.cond(2).set(TMP);
      this.get(A).get(B).op(a === 2 ? 0x6a : 0x6b).get(TMP).op(a === 2 ? 0x6a : 0x6b); trunc(); this.set(RES);
      this.setState(CC.op, () => this.get(TMP).i(6).op(0x6c).i((a === 2 ? K.ADD : K.SUB) | (sz << 8)).op(0x6a));
      this.setState(CC.res, () => this.get(RES));
      this.setState(CC.a, () => this.get(A));
      this.setState(CC.b, () => this.get(B));
      this.known = null;
      return this;
    }
    const wop = { 0: 0x6a, 1: 0x72, 4: 0x71, 5: 0x6b, 6: 0x73, 7: 0x6b }[a];
    this.get(A).get(B).op(wop); trunc(); this.set(RES);
    if (live) {
      const kind = a === 0 ? K.ADD : a === 5 || a === 7 ? K.SUB : K.LOGIC;
      this.get(RES).set(CCRES);
      if (kind !== K.LOGIC) this.get(A).set(CCA).get(B).set(CCB);
      else this.i(0).set(CCA).i(0).set(CCB);
      this.setKnown(kind, sz);
    }
    return this;
  }

  /** INC/DEC of local A into RES, preserving CF. */
  incdec(dec, sz, live) {
    if (live) { this.cond(2).set(TMP); }
    this.get(A).i(1).op(dec ? 0x6b : 0x6a); if (sz !== 2) this.i(MASK[sz]).op(0x71); this.set(RES);
    if (live) { this.get(TMP).set(CCA).get(RES).set(CCRES).i(0).set(CCB); this.setKnown(dec ? K.DEC : K.INC, sz); }
    return this;
  }

  /** Shift local A by constant c (1..31) into RES. op: 4 SHL, 5 SHR, 7 SAR. */
  shiftImm(op, c, sz, live) {
    const bits = 8 << sz;
    if (op === 4) { this.get(A).i(c).op(0x74); if (sz !== 2) this.i(MASK[sz]).op(0x71); }
    else if (op === 5) this.get(A).i(c).op(0x76);
    else { this.get(A).sext(sz).i(c).op(0x75); if (sz !== 2) this.i(MASK[sz]).op(0x71); }
    this.set(RES);
    if (!live) return this;
    if (op === 4) {
      if (c <= bits) this.get(A).i(bits - c).op(0x76).i(1).op(0x71); else this.i(0);
      this.set(CCA);
      this.get(RES).i(SIGN[sz]).op(0x71).i(0).op(0x47).get(CCA).op(0x73).set(CCB);
    } else {
      this.get(A); if (op === 7) this.sext(sz).i(c - 1).op(0x75); else this.i(c - 1).op(0x76);
      this.i(1).op(0x71).set(CCA);
      if (op === 5) this.get(A).i(SIGN[sz]).op(0x71).i(0).op(0x47); else this.i(0);
      this.set(CCB);
    }
    this.get(RES).set(CCRES);
    return this.setKnown(K.SHIFT, sz);
  }
}

// ---------------------------------------------------------------- instructions
// decodeOne returns {flags, emit(e, live)} or {term: {...}}. `flags`:
// 'set' overwrites all flags, 'incdec' keeps CF, 'use' reads them, null neither.
// Anything not listed becomes a call into the interpreter (h_step).
function decodeOne(r) {
  const start = r.pc;
  let osz = 2, rep = 0, op = r.u8();
  for (;;) {
    if (op === 0x66) osz = 1;
    else if (op === 0xf2 || op === 0xf3) rep = op;
    else if (![0x26, 0x2e, 0x36, 0x3e, 0xf0].includes(op)) break;
    op = r.u8();
  }
  const step = () => ({ step: true, start, next: r.pc });
  const ins = (flags, faults, emit) => ({ flags, faults, emit, start, next: r.pc });
  const term = (t, faults = false) => ({ term: t, faults, start, next: r.pc });

  const binary = (a, sz, dstRm, srcKind, m, imm) => {
    const flags = a === 2 || a === 3 ? 'adc' : 'set';
    const faults = !!(m && m.mem);
    return ins(flags, faults, (e, live) => {
      if (dstRm) {
        e.getRm(m, sz).set(A);
        if (srcKind === 'imm') e.i(imm).set(B); else e.getReg(m.reg, sz).set(B);
        e.alu(a, sz, live);
        if (a !== 7) e.setRm(m, sz, RES, true);
      } else {
        const reg = m ? m.reg : 0;
        if (srcKind === 'imm') e.i(imm).set(B); else e.getRm(m, sz).set(B);
        e.getReg(reg, sz).set(A);
        e.alu(a, sz, live);
        if (a !== 7) e.setReg(reg, sz, RES);
      }
    });
  };
  const testOp = (sz, m, src) => ins('set', !!(m && m.mem), (e, live) => {
    if (m) e.getRm(m, sz).set(A); else e.getReg(0, sz).set(A);
    src(e); e.set(B);
    e.alu(4, sz, live);
  });

  if (op < 0x40 && (op & 7) < 6) {
    const a = op >> 3, sz = op & 1 ? osz : 0;
    if ((op & 7) < 2) return binary(a, sz, true, 'reg', r.modrm());
    if ((op & 7) < 4) return binary(a, sz, false, 'rm', r.modrm());
    const imm = r.imm(sz);
    return binary(a, sz, false, 'imm', null, imm | 0);
  }
  if (op >= 0x40 && op <= 0x4f) {
    const reg = op & 7, dec = op >= 0x48;
    return ins('incdec', false, (e, live) => { e.getReg(reg, osz).set(A); e.incdec(dec, osz, live).setReg(reg, osz, RES); });
  }
  if (osz === 2 && op >= 0x50 && op <= 0x57) return ins(null, true, (e) => { e.get(op & 7).set(VAL); e.push(VAL); });
  if (osz === 2 && op >= 0x58 && op <= 0x5f) return ins(null, true, (e) => { e.pop(VAL); e.get(VAL).set(op & 7); });
  if (op === 0x68 || op === 0x6a) { const v = op === 0x68 ? r.u32() | 0 : r.i8(); return ins(null, true, (e) => { e.i(v).set(VAL); e.push(VAL); }); }
  if ((op === 0x69 || op === 0x6b) && osz === 2) {
    const m = r.modrm(), imm = op === 0x6b ? r.i8() : r.u32() | 0;
    return ins('set', m.mem, (e, live) => imul(e, m, (x) => x.i(imm), m.reg, live));
  }
  if (op >= 0x70 && op <= 0x7f) { const d = r.i8(); return term({ type: 'jcc', cc: op & 15, target: (r.pc + d) >>> 0 }); }
  if (op === 0x80 || op === 0x81 || op === 0x83) {
    const sz = op === 0x80 ? 0 : osz, m = r.modrm();
    const imm = op === 0x83 ? r.i8() & MASK[sz] : r.imm(sz);
    return binary(m.reg, sz, true, 'imm', m, imm | 0);
  }
  if (op === 0x84 || op === 0x85) { const sz = op & 1 ? osz : 0, m = r.modrm(); return testOp(sz, m, (e) => e.getReg(m.reg, sz)); }
  if (op === 0xa8 || op === 0xa9) { const sz = op & 1 ? osz : 0, imm = r.imm(sz) | 0; return testOp(sz, null, (e) => e.i(imm)); }
  if (op === 0x86 || op === 0x87) {
    const sz = op & 1 ? osz : 0, m = r.modrm();
    return ins(null, m.mem, (e) => { e.getRm(m, sz).set(A); e.getReg(m.reg, sz).set(B); e.setRm(m, sz, B, true); e.setReg(m.reg, sz, A); });
  }
  if (op === 0x88 || op === 0x89) { const sz = op & 1 ? osz : 0, m = r.modrm(); return ins(null, m.mem, (e) => { e.getReg(m.reg, sz).set(VAL); e.setRm(m, sz, VAL); }); }
  if (op === 0x8a || op === 0x8b) { const sz = op & 1 ? osz : 0, m = r.modrm(); return ins(null, m.mem, (e) => { e.getRm(m, sz).set(VAL); e.setReg(m.reg, sz, VAL); }); }
  if (op === 0x8d) { const m = r.modrm(); return ins(null, false, (e) => { e.ea(m).set(VAL); e.setReg(m.reg, osz, VAL); }); }
  if (op >= 0x90 && op <= 0x97) {
    const reg = op & 7;
    return ins(null, false, (e) => { if (reg) { e.getReg(0, osz).set(A); e.getReg(reg, osz).set(B); e.setReg(0, osz, B); e.setReg(reg, osz, A); } });
  }
  if (op === 0x99) return ins(null, false, (e) => { e.get(0).i(31).op(0x75).set(2); });
  if (op >= 0xa0 && op <= 0xa3) {
    const addr = r.u32() | 0, sz = op & 1 ? osz : 0, m = { mem: true, base: -1, index: -1, disp: addr };
    return op < 0xa2 ? ins(null, true, (e) => { e.getRm(m, sz).set(VAL); e.setReg(0, sz, VAL); })
      : ins(null, true, (e) => { e.getReg(0, sz).set(VAL); e.setRm(m, sz, VAL); });
  }
  if (op >= 0xb0 && op <= 0xb7) { const v = r.u8(); return ins(null, false, (e) => { e.i(v).set(VAL); e.setReg(op & 7, 0, VAL); }); }
  if (op >= 0xb8 && op <= 0xbf) { const v = r.imm(osz) | 0; return ins(null, false, (e) => { e.i(v).set(VAL); e.setReg(op & 7, osz, VAL); }); }
  if (op === 0xc0 || op === 0xc1 || op === 0xd0 || op === 0xd1) {
    const sz = op & 1 ? osz : 0, m = r.modrm(), c = (op < 0xd0 ? r.u8() : 1) & 31;
    if (![4, 5, 7].includes(m.reg)) return step();
    if (c === 0) return ins(null, false, () => {});
    return ins('set', m.mem, (e, live) => { e.getRm(m, sz).set(A); e.shiftImm(m.reg, c, sz, live); e.setRm(m, sz, RES, true); });
  }
  if (op === 0xc2 || op === 0xc3) return term({ type: 'ret', extra: op === 0xc2 ? r.u16() : 0 }, true);
  if (op === 0xc6 || op === 0xc7) {
    const sz = op & 1 ? osz : 0, m = r.modrm(), imm = r.imm(sz) | 0;
    return ins(null, m.mem, (e) => { e.i(imm).set(VAL); e.setRm(m, sz, VAL); });
  }
  if (op === 0xc9) return ins(null, true, (e) => { e.get(5).set(4); e.pop(VAL); e.get(VAL).set(5); });
  if (op === 0xe8) { const d = r.u32(); return term({ type: 'call', target: (r.pc + d) >>> 0 }, true); }
  if (op === 0xe9) { const d = r.u32(); return term({ type: 'jmp', target: (r.pc + d) >>> 0 }); }
  if (op === 0xeb) { const d = r.i8(); return term({ type: 'jmp', target: (r.pc + d) >>> 0 }); }
  if (op === 0xf4) return term({ type: 'hlt' });
  if (op === 0xfa || op === 0xfb) return ins(null, false, () => {});
  if (op === 0xfc || op === 0xfd) return ins(null, false, (e) => { e.setState(S.DF, () => e.i(op & 1)); });
  if (op === 0xf6 || op === 0xf7) {
    const sz = op & 1 ? osz : 0, m = r.modrm();
    if (m.reg < 2) { const imm = r.imm(sz) | 0; return testOp(sz, m, (e) => e.i(imm)); }
    if (m.reg === 2) return ins(null, m.mem, (e) => { e.getRm(m, sz).i(-1).op(0x73).set(RES); e.setRm(m, sz, RES, true); });
    if (m.reg === 3) return ins('set', m.mem, (e, live) => { e.getRm(m, sz).set(B); e.i(0).set(A); e.alu(5, sz, live); e.setRm(m, sz, RES, true); });
    return step();
  }
  if (op === 0xfe || op === 0xff) {
    const sz = op & 1 ? osz : 0, m = r.modrm();
    if (m.reg < 2) return ins('incdec', m.mem, (e, live) => { e.getRm(m, sz).set(A); e.incdec(m.reg === 1, sz, live).setRm(m, sz, RES, true); });
    if (m.reg === 2) return term({ type: 'callrm', m }, true);
    if (m.reg === 4) return term({ type: 'jmprm', m }, m.mem);
    if (m.reg === 6) return ins(null, true, (e) => { e.getRm(m, 2).set(VAL); e.push(VAL); });
    return step();
  }
  if (op === 0x0f) {
    const op2 = r.u8();
    if (op2 === 0x1f) { r.modrm(); return ins(null, false, () => {}); }
    if (op2 >= 0x40 && op2 <= 0x4f) {
      const m = r.modrm();
      return ins('use', m.mem, (e) => { e.getRm(m, osz).set(VAL); e.cond(op2 & 15).op(0x04, 0x40); e.setReg(m.reg, osz, VAL); e.op(0x0b); });
    }
    if (op2 >= 0x80 && op2 <= 0x8f) { const d = r.u32(); return term({ type: 'jcc', cc: op2 & 15, target: (r.pc + d) >>> 0 }); }
    if (op2 >= 0x90 && op2 <= 0x9f) { const m = r.modrm(); return ins('use', m.mem, (e) => { e.cond(op2 & 15).set(VAL); e.setRm(m, 0, VAL); }); }
    if (op2 === 0xaf && osz === 2) { const m = r.modrm(); return ins('set', m.mem, (e, live) => imul(e, m, (x) => x.get(m.reg), m.reg, live)); }
    if (op2 === 0xb6 || op2 === 0xb7 || op2 === 0xbe || op2 === 0xbf) {
      const m = r.modrm(), ssz = op2 & 1;
      return ins(null, m.mem, (e) => { e.getRm(m, ssz); if (op2 >= 0xbe) e.sext(ssz); e.set(VAL); e.setReg(m.reg, osz, VAL); });
    }
    // Remaining 0F opcodes: consume ModRM/immediate, then interpret.
    if ([0xa3, 0xab, 0xb3, 0xbb, 0xa5, 0xad, 0xbc, 0xbd].includes(op2)) { r.modrm(); return step(); }
    if ([0xa4, 0xac, 0xba].includes(op2)) { r.modrm(); r.u8(); return step(); }
    if (op2 >= 0xc8 && op2 <= 0xcf) return step();
    throw new Error(`unsupported opcode 0F ${op2.toString(16)}`);
  }
  if (op === 0xd2 || op === 0xd3) { r.modrm(); return step(); }
  if ([0x98, 0x9c, 0x9d, 0xf5, 0xf8, 0xf9].includes(op) || (op >= 0xa4 && op <= 0xaf) || (op >= 0x50 && op <= 0x5f)) return step();
  void rep;
  throw new Error(`unsupported opcode ${op.toString(16)}`);
}

function imul(e, m, srcB, dst, live) {
  e.getRm(m, 2).set(A);
  srcB(e); e.set(B);
  e.get(A).get(B).op(0x6c).set(RES);
  if (live) {
    // overflow: 64-bit signed product != sign-extended 32-bit result
    e.get(A).op(0xac).get(B).op(0xac, 0x7e).get(RES).op(0xac, 0x52).set(CCA);
    e.get(CCA).set(CCB).get(RES).set(CCRES).setKnown(K.SHIFT, 2);
  }
  e.setReg(dst, 2, RES);
}

// ---------------------------------------------------------------- blocks
/** Decodes one basic block: instructions up to and including a terminator. */
export function decodeBlock(code, base, eip, stops) {
  const r = reader(code, base, eip);
  const list = [];
  while (list.length < MAX_BLOCK) {
    if (stops && list.length && stops.has(r.pc)) break;
    const at = r.pc;
    let ins;
    try { ins = decodeOne(r); } catch (err) {
      if (err instanceof RangeError) { return { eip, list, fall: at }; } // ran off the page
      throw err;
    }
    list.push(ins);
    if (ins.term) break;
  }
  return { eip, list, fall: r.pc };
}

export function successors(block) {
  const t = block.list.at(-1)?.term;
  if (!t) return [block.fall];
  if (t.type === 'jcc') return [t.target, block.fall];
  if (t.type === 'jmp') return [t.target];
  if (t.type === 'call') return [t.target, block.fall];
  if (t.type === 'callrm') return [block.fall];
  return [];
}

/** mode: 'dispatch' | 'tail' | 'linked' */
function translateBlock(block, mode, index, pageVersion) {
  const e = new Emit();
  const list = block.list;
  // Flag liveness, backwards. Faulting instructions keep earlier flags live so
  // state stays precise at every possible exception exit.
  const live = new Array(list.length);
  let need = true;
  for (let i = list.length - 1; i >= 0; i--) {
    const x = list[i];
    live[i] = need;
    if (x.flags === 'set') need = false;
    else if (x.flags === 'incdec') need = live[i];
    else if (x.flags === 'use' || x.flags === 'adc' || x.step) need = true;
    else if (x.term && x.term.type === 'jcc') need = true;
    if (x.faults) need = true;
  }

  const exitTo = (target) => { // static successor
    if (mode === 'linked' && index.has(target)) { e.op(0x12); for (const b of uleb(NIMPORT + index.get(target))) e.c.push(b); return; }
    if (mode === 'dispatch') { e.i(target | 0).op(0x0f); return; }
    const off = L.JC + jcIndex(target) * 8;
    e.i(0).ld(off).i(target | 0).op(0x46, 0x04, 0x40).i(0).ld(off + 4).op(0x13, T.BLOCK, 0x00, 0x0b);
    e.i(target | 0).op(0x0f);
  };
  const exitDynamic = () => { // target in local TMP2
    if (mode === 'dispatch') { e.get(TMP2).op(0x0f); return; }
    e.get(TMP2).get(TMP2).i(12).op(0x76, 0x73).i(JC_ENTRIES - 1).op(0x71).i(3).op(0x74).tee(IDX).ld(L.JC).get(TMP2).op(0x46);
    e.op(0x04, 0x40).get(IDX).ld(L.JC + 4).op(0x13, T.BLOCK, 0x00, 0x0b);
    e.get(TMP2).op(0x0f);
  };
  const finish = () => e.flushRegs().flushFlags();

  let counted = 0, ended = false;
  for (let i = 0; i < list.length; i++) {
    const x = list[i];
    e.eip = x.start;
    if (x.step) {
      finish();
      e.setState(S.EIP, () => e.i(x.start | 0)).call(F.h_step);
      e.dirty = 0; e.known = null; e.used = 0xff;
      for (let g = 0; g < 8; g++) e.state(g * 4).op(0x21, g);
      e.faultExit();
      continue;
    }
    counted++;
    if (!x.term) { x.emit(e, live[i]); continue; }
    const t = x.term;
    ended = true;
    if (t.type === 'jcc') {
      e.cond(t.cc).set(TMP2);
      finish();
      e.get(TMP2).op(0x04, 0x40); exitTo(t.target); e.op(0x0b); exitTo(block.fall);
    } else if (t.type === 'jmp') {
      finish(); exitTo(t.target);
    } else if (t.type === 'call') {
      e.i(x.next | 0).set(VAL); e.push(VAL); finish(); exitTo(t.target);
    } else if (t.type === 'callrm') {
      e.getRm(t.m, 2).set(TMP2); e.i(x.next | 0).set(VAL); e.push(VAL); finish(); exitDynamic();
    } else if (t.type === 'jmprm') {
      e.getRm(t.m, 2).set(TMP2); finish(); exitDynamic();
    } else if (t.type === 'ret') {
      e.pop(TMP2); if (t.extra) e.get(4).i(t.extra).op(0x6a).set(4); finish(); exitDynamic();
    } else { // hlt
      finish(); e.setState(S.HALTED, () => e.i(1)); e.i(x.next | 0).op(0x0f);
    }
  }
  if (!ended) { finish(); exitTo(block.fall); }

  // Prologue: interrupt pending, code-page version, code TLB entry, slice budget.
  const p = new Emit();
  const vpage = block.eip & ~0xfff;
  const phys = (block.eip >>> 0) - 0x80000000 >>> 12;
  p.state(S.IRQ).i(0).ld(L.PAGEVER + phys * 4).i(pageVersion).op(0x47, 0x72, 0x04, 0x40).i(block.eip | 0).op(0x0f, 0x0b);
  p.i(0).ld(L.TLB + ((vpage >>> 12) & 1023) * 16).i(vpage | 0).op(0x47, 0x04, 0x40).i(block.eip | 0).i(0).call(F.h_load).op(0x1a, 0x0b);
  p.state(BUDGET).i(0).op(0x4c, 0x04, 0x40).i(block.eip | 0).op(0x0f, 0x0b);
  p.setState(BUDGET, () => p.state(BUDGET).i(counted).op(0x6b));
  // retired (u64) += counted
  p.i(0).i(0).mem(0x29, 3, L.STATE + S.RETIRED).op(0x42, ...sleb(counted), 0x7c).mem(0x37, 3, L.STATE + S.RETIRED);
  for (let g = 0; g < 8; g++) if (e.used & (1 << g)) p.state(g * 4).op(0x21, g);

  const code = p.c;
  for (const b of e.c) code.push(b);
  code.push(0x00); // unreachable: every path above returns
  return { name: 'b' + (block.eip >>> 0).toString(16), type: T.BLOCK, locals: NLOCALS, code };
}

/** Translates decoded blocks into one module's bytes. */
export function translateModule(blocks, mode) {
  const index = new Map(blocks.map((b, i) => [b.eip, i]));
  return buildModule(blocks.map((b) => translateBlock(b, mode, index, 0)));
}

/** The dispatcher: jump-cache lookup + call_indirect until exit. */
export function dispatcherBytes() {
  const e = new Emit();
  e.op(0x03, 0x40); // loop
  e.get(0).get(0).i(12).op(0x76, 0x73).i(JC_ENTRIES - 1).op(0x71).i(3).op(0x74).tee(1).ld(L.JC).get(0).op(0x47, 0x04, 0x40).get(0).op(0x0f, 0x0b);
  e.get(1).ld(L.JC + 4).op(0x11, T.BLOCK, 0x00).op(0x21, 0);
  e.state(S.HALTED).state(S.IRQ).op(0x72).state(S.FAULT).op(0x72).state(BUDGET).i(0).op(0x4c, 0x72, 0x04, 0x40).get(0).op(0x0f, 0x0b);
  e.op(0x0c, 0, 0x0b, 0x00);
  return buildModule([{ name: 'dispatch', type: T.DISPATCH, locals: 1, code: e.c }]);
}
