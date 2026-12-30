#!/usr/bin/env python3
"""Random-program differential test of crates/x86 against Unicorn (QEMU TCG).

Both run the same generated program in 16-bit real mode or flat 32-bit protected mode;
registers, EFLAGS, EIP, exception vector and 8 KiB of data memory are compared.
Known Unicorn/QEMU deviations from hardware that the harness works around: flags after a
faulting instruction are stale (taken from a second run), LOCK NEG sets wrong flags (not
generated), and CMPXCHG8B clobbers lazily held flags (materialised first).

Architecturally undefined flags are cleared by instructions emitted into the program
right after the instruction that leaves them undefined, so they cannot propagate.

usage: diff.py [--cases N] [--seed S] [--length L] [--show K]
"""
import argparse
import random
import struct
import subprocess
import sys
from collections import Counter
from pathlib import Path

from unicorn import UC_ARCH_X86, UC_HOOK_INTR, UC_MODE_16, UC_MODE_32, Uc, UcError
from unicorn.x86_const import (UC_CPU_X86_PENTIUM3, UC_X86_REG_EAX, UC_X86_REG_EBP,
                               UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI,
                               UC_X86_REG_EDX, UC_X86_REG_EFLAGS, UC_X86_REG_EIP,
                               UC_X86_REG_ESI, UC_X86_REG_ESP)

CODE, DATA, DATA_LEN = 0x1000, 0x4000, 0x2000
REGS = [UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EDX, UC_X86_REG_EBX,
        UC_X86_REG_ESP, UC_X86_REG_EBP, UC_X86_REG_ESI, UC_X86_REG_EDI]
NAMES = "eax ecx edx ebx esp ebp esi edi".split()
CF, PF, AF, ZF, SF, DF, OF = 1, 4, 0x10, 0x40, 0x80, 0x400, 0x800
ALL = CF | PF | AF | ZF | SF | OF
CMP_FLAGS = ALL | DF


class Gen:
    def __init__(self, rng, bits):
        self.r, self.bits = rng, bits
        self.code = bytearray()
        self.names = []

    # Operand helpers. `v` is the full operand size in bytes.
    def size(self):
        """Pick (prefix bytes, full operand size)."""
        flip = self.r.random() < 0.3
        v = (4 if self.bits == 32 else 2)
        return (b"\x66" if flip else b""), (6 - v if flip else v)

    def imm(self, n):
        edge = [0, 1, 2, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF]
        x = self.r.choice(edge) if self.r.random() < 0.4 else self.r.getrandbits(32)
        return (x & ((1 << (8 * n)) - 1)).to_bytes(n, "little")

    def dst_reg(self, byte=False):
        return self.r.randrange(8) if byte else self.r.choice([0, 1, 2, 3, 5, 6, 7])

    def emit(self, *parts):
        for p in parts:
            self.code += bytes([p]) if isinstance(p, int) else p

    def set_reg(self, reg, value):
        """mov r32, imm32"""
        if self.bits == 16:
            self.emit(0x66)
        self.emit(0xB8 + reg, struct.pack("<I", value & 0xFFFFFFFF))

    def pointer(self):
        return DATA + self.r.choice([self.r.randrange(0, 0x1F00), 0x0FFD + self.r.randrange(6)])

    def mem(self, reg):
        """Emit set-up code and return (address-size prefix, ModRM/SIB/disp) for a memory operand."""
        addr32 = (self.bits == 32) != (self.r.random() < 0.15)
        if self.bits == 32 and not addr32:
            addr32 = True  # 16-bit addressing cannot reach the data area cheaply in 32-bit mode
        prefix = b"\x67" if addr32 != (self.bits == 32) else b""
        p = self.pointer()
        disp8 = self.r.randrange(-64, 64)
        if addr32:
            kind = self.r.randrange(4)
            if kind == 0:
                return prefix, bytes([(reg << 3) | 5]) + struct.pack("<I", p)
            base = self.r.choice([0, 1, 2, 3, 5, 6, 7])
            if kind == 1:
                self.set_reg(base, p - disp8)
                return prefix, bytes([0x40 | (reg << 3) | base, disp8 & 0xFF])
            if kind == 2:
                disp = self.r.randrange(-0x800, 0x800)
                self.set_reg(base, p - disp)
                return prefix, bytes([0x80 | (reg << 3) | base]) + struct.pack("<i", disp)
            index = self.r.choice([x for x in [0, 1, 2, 3, 5, 6, 7] if x != base])
            scale = self.r.randrange(4)
            off = self.r.randrange(32)
            self.set_reg(base, p - (off << scale) - disp8)
            self.set_reg(index, off)
            return prefix, bytes([0x40 | (reg << 3) | 4, (scale << 6) | (index << 3) | base, disp8 & 0xFF])
        rm = self.r.randrange(8)
        parts = {0: (3, 6), 1: (3, 7), 2: (5, 6), 3: (5, 7), 4: (6,), 5: (7,), 6: (5,), 7: (3,)}[rm]
        if rm == 6 and self.r.random() < 0.3:
            return prefix, bytes([(reg << 3) | 6]) + struct.pack("<H", p)
        if len(parts) == 2:
            off = self.r.randrange(64)
            self.set_reg(parts[1], off)
            self.set_reg(parts[0], p - off - disp8)
        else:
            self.set_reg(parts[0], p - disp8)
        return prefix, bytes([0x40 | (reg << 3) | rm, disp8 & 0xFF])

    def rm(self, reg, byte, writes=True, lock=False, p=b""):
        """Emit an instruction's operand: returns (prefixes, modrm bytes)."""
        if self.r.random() < 0.5:
            target = self.dst_reg(byte) if writes else self.r.randrange(8)
            return p, bytes([0xC0 | (reg << 3) | target])
        a, m = self.mem(reg)
        if lock and self.r.random() < 0.2:
            a = b"\xF0" + a
        return p + a, m

    def op(self, opcode, reg, byte, writes=True, lock=False, p=b"", imm=b""):
        pre, m = self.rm(reg, byte, writes, lock, p)
        self.emit(pre, opcode, m, imm)

    def clear_flags(self, mask):
        """pushf; and word [esp], ~mask; popf  (16-bit SP cannot be a base, so use BP)."""
        if not mask:
            return
        keep = struct.pack("<H", 0xFFFF & ~mask)
        if self.bits == 32:
            self.emit(b"\x9c", b"\x66\x81\x24\x24", keep, b"\x9d")
        else:
            # pushf; push bp; mov bp,sp; and word [bp+2],imm; pop bp; popf
            self.emit(b"\x9c\x55\x89\xe5\x81\x66\x02", keep, b"\x5d\x9d")

    # Instruction classes.
    def alu(self):
        kind, byte = self.r.randrange(8), self.r.random() < 0.3
        p, v = self.size()
        if byte:
            p, v = b"", 1
        base = kind * 8 + (0 if byte else 1)
        form = self.r.randrange(4)
        reg = self.r.randrange(8)
        if form == 0:
            self.op(base, reg, byte, lock=kind != 7, p=p)
        elif form == 1:
            self.op(base + 2, self.dst_reg(byte), byte, writes=False, p=p)
        elif form == 2:
            self.emit(p, base + 4, self.imm(v))
        else:
            if byte:
                self.op(0x80, kind, True, lock=kind != 7, imm=self.imm(1))
            elif self.r.random() < 0.5:
                self.op(0x81, kind, False, lock=kind != 7, p=p, imm=self.imm(v))
            else:
                self.op(0x83, kind, False, lock=kind != 7, p=p, imm=self.imm(1))
        if kind in (1, 4, 6):
            self.clear_flags(AF)

    def test_mov(self):
        byte = self.r.random() < 0.3
        p, v = self.size()
        if byte:
            p, v = b"", 1
        w = 0 if byte else 1
        c = self.r.randrange(9)
        if c == 0:
            self.op(0x84 + w, self.r.randrange(8), byte, writes=False, p=p)
            self.clear_flags(AF)
        elif c == 1:
            self.emit(p, 0xA8 + w, self.imm(v))
            self.clear_flags(AF)
        elif c == 2:
            self.op(0x88 + w, self.r.randrange(8), byte, p=p)
        elif c == 3:
            self.op(0x8A + w, self.dst_reg(byte), byte, writes=False, p=p)
        elif c == 4:
            self.op(0xC6 + w, 0, byte, p=p, imm=self.imm(v))
        elif c == 5:
            self.op(0x86 + w, self.dst_reg(byte), byte, lock=True, p=p)
        elif c == 6:
            a, m = self.mem(self.dst_reg())
            self.emit(p, a, 0x8D, m)
        elif c == 7:
            p2, _ = self.size()
            self.op(bytes([0x0F, self.r.choice([0xB6, 0xB7, 0xBE, 0xBF])]), self.dst_reg(), True, writes=False, p=p2)
        else:
            off = self.pointer()
            a = struct.pack("<I" if self.bits == 32 else "<H", off)
            self.emit(p, 0xA0 + self.r.randrange(4) if byte else 0xA1 + 2 * self.r.randrange(2), a) if False else None
            opc = self.r.choice([0xA0, 0xA2]) + w
            self.emit(p, opc, a)

    def incdec_group3(self):
        byte = self.r.random() < 0.3
        p, v = self.size()
        if byte:
            p, v = b"", 1
        w = 0 if byte else 1
        c = self.r.randrange(8)
        if c == 0:
            self.emit(p, 0x40 + self.r.randrange(2) * 8 + self.dst_reg())
        elif c == 1:
            self.op(0xFE + w, self.r.randrange(2), byte, lock=True, p=p)
        elif c == 2:
            sub = self.r.choice([2, 3])
            # No LOCK NEG: Unicorn computes its flags from the wrong value (SF and others).
            self.op(0xF6 + w, sub, byte, lock=sub == 2, p=p)
        elif c == 3:
            self.op(0xF6 + w, 0, byte, p=p, imm=self.imm(v))
            self.clear_flags(AF)
        elif c in (4, 5):
            self.op(0xF6 + w, 4 + self.r.randrange(2), byte, writes=False, p=p)
            self.clear_flags(SF | ZF | AF | PF)
        elif c == 6:
            sub = self.r.randrange(3)
            if sub == 0:
                self.op(b"\x0f\xaf", self.dst_reg(), False, writes=False, p=p or (b"" if not byte else b""))
            else:
                p, v = self.size()
                self.op(0x69 if sub == 1 else 0x6B, self.dst_reg(), False, writes=False, p=p,
                        imm=self.imm(v if sub == 1 else 1))
            self.clear_flags(SF | ZF | AF | PF)
        else:
            signed = self.r.randrange(2)
            if self.r.random() < 0.7:
                # Keep most divisions in range.
                self.set_reg(2, 0)
                self.set_reg(0, self.r.getrandbits(7 if byte else 14))
                self.set_reg(3, self.r.randrange(1, 100))
                self.emit(p, 0xF6 + w, 0xC0 | ((6 + signed) << 3) | 3)
            else:
                self.op(0xF6 + w, 6 + signed, byte, writes=False, p=p)
            self.clear_flags(ALL)

    def shifts(self):
        byte = self.r.random() < 0.3
        p, v = self.size()
        if byte:
            p, v = b"", 1
        w = 0 if byte else 1
        kind = self.r.randrange(8)
        form = self.r.randrange(3)
        count = self.r.choice([0, 1, 1, 2, 3, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, self.r.randrange(256)])
        if form == 0:
            self.op(0xC0 + w, kind, byte, p=p, imm=bytes([count]))
        elif form == 1:
            count = 1
            self.op(0xD0 + w, kind, byte, p=p)
        else:
            count = None
            self.op(0xD2 + w, kind, byte, p=p)
        n = None if count is None else count & 31
        mask = 0
        if n is None or n:
            mask |= 0 if kind < 4 else AF
            if n != 1:
                mask |= OF
            if kind in (4, 5, 6) and (n is None or n >= 8 * v):
                mask |= CF
        self.clear_flags(mask)

    def double_shift_bits(self):
        p, v = self.size()
        c = self.r.randrange(4)
        if c == 0:
            count = self.r.randrange(0, 33 if v == 4 else 17)
            self.op(bytes([0x0F, self.r.choice([0xA4, 0xAC])]), self.r.randrange(8), False, p=p, imm=bytes([count]))
            self.clear_flags((AF | (OF if count & 31 != 1 else 0)) if count & 31 else 0)
        elif c == 1:
            self.set_reg(1, self.r.randrange(0, 32 if v == 4 else 17))
            self.op(bytes([0x0F, self.r.choice([0xA5, 0xAD])]), self.r.randrange(8), False, p=p)
            self.clear_flags(AF | OF)
        elif c == 2:
            opc = self.r.choice([0xA3, 0xAB, 0xB3, 0xBB])
            reg = self.r.randrange(8)
            if self.r.random() < 0.5:
                self.op(bytes([0x0F, 0xBA]), self.r.randrange(4, 8), False, writes=True, p=p, imm=self.imm(1))
            elif self.r.random() < 0.5:
                self.emit(p, 0x0F, opc, 0xC0 | (reg << 3) | self.dst_reg())
            else:
                reg = self.r.choice([0, 1, 2, 3, 5, 6, 7])
                a, m = self.mem(reg)
                # A bounded signed bit offset (mov after mem() so it is not overwritten).
                base = self.code
                if not self.uses(m, a, reg):
                    self.set_reg(reg, self.r.randrange(-200, 200))
                    self.emit(p, a, 0x0F, opc, m)
                del base
            self.clear_flags(OF | SF | AF | PF)
        else:
            self.op(bytes([0x0F, self.r.choice([0xBC, 0xBD])]), self.dst_reg(), False, writes=False, p=p)
            self.clear_flags(CF | OF | SF | AF | PF)

    def uses(self, m, prefix, reg):
        """Whether a memory operand's address depends on `reg`."""
        addr32 = (self.bits == 32) != (b"\x67" in prefix)
        mod, rm = m[0] >> 6, m[0] & 7
        if not addr32:
            table = [(3, 6), (3, 7), (5, 6), (5, 7), (6,), (7,), (5,), (3,)]
            return not (mod == 0 and rm == 6) and reg in table[rm]
        if mod == 0 and rm == 5:
            return False
        if rm == 4:
            return reg in (m[1] & 7, (m[1] >> 3) & 7)
        return reg == rm

    def exchange(self):
        byte = self.r.random() < 0.3
        p, _ = self.size()
        if byte:
            p = b""
        w = 0 if byte else 1
        c = self.r.randrange(5)
        if c == 0:
            self.op(bytes([0x0F, 0xC0 + w]), self.dst_reg(byte), byte, lock=True, p=p)
        elif c == 1:
            self.op(bytes([0x0F, 0xB0 + w]), self.r.randrange(8), byte, lock=True, p=p)
        elif c == 2:
            a, m = self.mem(1)
            if self.r.random() < 0.5 and not (self.uses(m, a, 0) or self.uses(m, a, 2)):
                # Make the comparison succeed.
                self.emit(a, 0x8B, bytes([m[0] & ~0x38]) + m[1:])
                if self.bits == 16:
                    self.code[-len(m) - 1 - len(a):] = b""
            # pushf; popf first: Unicorn's CMPXCHG8B corrupts CF/AF/OF that are still
            # held in QEMU's lazy form, which the architecture leaves unaffected.
            self.emit(0x9C, 0x9D, a, 0x0F, 0xC7, m)
        elif c == 3:
            self.emit(b"\x66" if self.bits == 16 else b"", 0x0F, 0xC8 + self.dst_reg())
        else:
            self.emit(p, 0x90 + self.dst_reg())

    def stack(self):
        p, v = self.size()
        c = self.r.randrange(10)
        if c == 0:
            self.emit(p, 0x50 + self.r.randrange(8), p, 0x58 + self.dst_reg())
        elif c == 1:
            if self.r.random() < 0.5:
                self.emit(p, 0x68, self.imm(v))
            else:
                self.emit(p, 0x6A, self.imm(1))
            self.op(0x8F, 0, False, p=p)
        elif c == 2:
            self.emit(p, 0x60, p, 0x61)
        elif c == 3:
            self.op(0xFF, 6, False, writes=False, p=p)
            self.emit(p, 0x58 + self.dst_reg())
        elif c == 4:
            level = self.r.choice([0, 0, 1, 2, 3, 31, 32])
            self.set_reg(5, DATA + self.r.randrange(0x400, 0x1000))
            self.emit(p, 0xC8, struct.pack("<H", self.r.randrange(64)), level, p, 0xC9)
            self.set_reg(4, DATA + 0x1800)
        elif c == 5:
            self.emit(p, 0x9C, p, 0x58 + self.dst_reg())
        elif c == 6:
            flags = self.r.getrandbits(16) & (ALL | DF)
            self.emit(p, 0x68, struct.pack("<I", flags)[:v], p, 0x9D)
        elif c == 7:
            # call +0; pop
            self.emit(p, 0xE8, bytes(v), p, 0x58 + self.dst_reg())
        elif c == 8:
            # call over a jmp; callee returns to it
            n = self.r.choice([0, 0, 4, 8])
            # call L; jmp done; L: ret n
            ret = (b"\xC2" + struct.pack("<H", n)) if n else b"\xC3"
            body = p + ret
            jmp = b"\xEB" + bytes([len(body)])
            self.emit(p, 0xE8, len(jmp).to_bytes(v, "little"), jmp, body)
            if n:
                self.set_reg(4, DATA + 0x1800)
        else:
            self.emit(p, 0x54)
            self.emit(p, 0x5C)

    def strings(self):
        p, _ = self.size()
        opc = self.r.choice([0xA4, 0xA5, 0xA6, 0xA7, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xAF])
        rep = self.r.choice([b"", b"\xF3", b"\xF2"])
        self.emit(0xFD if self.r.random() < 0.3 else 0xFC)
        self.set_reg(6, self.pointer() + 0x20)
        di = self.pointer() + 0x20
        if self.r.random() < 0.3:
            di = DATA + 0x100 + self.r.randrange(8)
            self.set_reg(6, DATA + 0x100 + self.r.randrange(8))
        self.set_reg(7, di)
        self.set_reg(1, self.r.randrange(0, 9))
        self.emit(rep, p, opc, 0xFC)

    def misc(self):
        p, v = self.size()
        c = self.r.randrange(12)
        if c == 0:
            self.emit(p, self.r.choice([0x98, 0x99]))
        elif c == 1:
            self.emit(self.r.choice([0xF5, 0xF8, 0xF9, 0x9E, 0x9F, 0xD6, 0x90]))
        elif c == 2:
            self.emit(self.r.choice([0x27, 0x2F]))
            self.clear_flags(OF)
        elif c == 3:
            self.emit(self.r.choice([0x37, 0x3F]))
            self.clear_flags(OF | SF | ZF | PF)
        elif c == 4:
            self.emit(self.r.choice([0xD4, 0xD5]), self.r.choice([10, 10, 1, 7, 255, 0 if self.r.random() < 0.1 else 16]))
            self.clear_flags(OF | AF | CF)
        elif c == 5:
            self.set_reg(3, self.pointer())
            self.emit(0xD7)
        elif c == 6:
            self.op(bytes([0x0F, 0x90 + self.r.randrange(16)]), 0, True)
        elif c == 7:
            self.op(bytes([0x0F, 0x40 + self.r.randrange(16)]), self.dst_reg(), False, writes=False, p=p)
        elif c == 8:
            # Conditional short or near branch over an instruction.
            skip = bytes([0x40 + self.dst_reg()])
            cc = self.r.randrange(16)
            if self.r.random() < 0.5:
                self.emit(0x70 + cc, len(skip), skip)
            else:
                self.emit(p, 0x0F, 0x80 + cc, len(skip).to_bytes(v, "little"), skip)
        elif c == 9:
            # A short loop.
            self.set_reg(1, self.r.randrange(1, 5))
            body = bytes([0x40 + self.r.choice([0, 2, 3, 6, 7])])
            self.emit(body, self.r.choice([0xE0, 0xE1, 0xE2]), (-(len(body) + 2)) & 0xFF)
        elif c == 10:
            self.emit(0xE3, 1, 0x40 + self.dst_reg())
        elif self.r.random() < 0.15:
            reg = self.dst_reg()
            a, m = self.mem(reg)
            self.emit(p, a, 0x62, m)

    def program(self, length):
        classes = [(self.alu, 30), (self.test_mov, 16), (self.incdec_group3, 10), (self.shifts, 14),
                   (self.double_shift_bits, 8), (self.exchange, 6), (self.stack, 8), (self.strings, 3),
                   (self.misc, 14)]
        funcs, weights = zip(*classes)
        marks = []
        for _ in range(length):
            f = self.r.choices(funcs, weights)[0]
            marks.append((len(self.code), f.__name__))
            f()
        return marks


def make_case(seed, length):
    rng = random.Random(seed)
    bits = 32 if rng.random() < 0.7 else 16
    g = Gen(rng, bits)
    marks = g.program(length)
    regs = [rng.getrandbits(32) for _ in range(8)]
    for n in rng.sample(range(8), 3):
        regs[n] = rng.choice([0, 1, 0x7F, 0x80, 0xFFFF, 0x80000000, 0xFFFFFFFF])
    regs[4] = DATA + 0x1800
    flags = 2 | (rng.getrandbits(12) & (ALL | DF))
    data = rng.randbytes(DATA_LEN)
    return dict(seed=seed, bits=bits, code=bytes(g.code), regs=regs, flags=flags, data=data, marks=marks)


def run_unicorn(c, until=None):
    uc = Uc(UC_ARCH_X86, UC_MODE_32 if c["bits"] == 32 else UC_MODE_16)
    uc.ctl_set_cpu_model(UC_CPU_X86_PENTIUM3)
    uc.mem_map(0, 0x10000)
    uc.mem_write(CODE, c["code"])
    uc.mem_write(DATA, c["data"])
    for reg, val in zip(REGS, c["regs"]):
        uc.reg_write(reg, val)
    uc.reg_write(UC_X86_REG_EFLAGS, c["flags"])
    fault = []

    def intr(u, no, _):
        fault.append(no)
        u.emu_stop()

    uc.hook_add(UC_HOOK_INTR, intr)
    end = until or CODE + len(c["code"])
    status = 0
    try:
        uc.emu_start(CODE, end, count=20000)
    except UcError as e:
        status = 0x106 if "INSN_INVALID" in str(e) or "Invalid instruction" in str(e) else str(e)
    if fault:
        status = 0x100 | fault[0]
    eip = uc.reg_read(UC_X86_REG_EIP)
    if status == 0 and eip != end:
        status = 3
    return (status, eip, uc.reg_read(UC_X86_REG_EFLAGS), [uc.reg_read(r) for r in REGS],
            bytes(uc.mem_read(DATA, DATA_LEN)))


def reference(c):
    """Unicorn's result. Its lazily evaluated EFLAGS are unreliable when an exception
    unwinds the translation block, so for faults take the flags from a second run that
    stops in front of the faulting instruction."""
    ref = run_unicorn(c)
    if isinstance(ref[0], int) and ref[0] & 0x100 and ref[1] != CODE:
        before = run_unicorn(c, until=ref[1])
        if before[0] == 0:
            ref = (ref[0], ref[1], before[2], ref[3], ref[4])
    return ref


def encode(c):
    return (struct.pack("<BI8III", c["bits"], c["flags"], *c["regs"], CODE + len(c["code"]), len(c["code"]))
            + c["code"] + c["data"])


def run_ours(binary, cases):
    out = subprocess.run([binary], input=b"".join(map(encode, cases)), capture_output=True, check=True)
    size = 44 + DATA_LEN
    assert len(out.stdout) == size * len(cases)
    results = []
    for i in range(len(cases)):
        rec = out.stdout[i * size:(i + 1) * size]
        v = struct.unpack("<11I", rec[:44])
        results.append((v[0], v[1], v[2], list(v[3:]), rec[44:]))
    return results


def differences(a, b):
    d = []
    if a[0] != b[0]:
        d.append(f"status ours={a[0]:#x} unicorn={b[0] if isinstance(b[0], str) else hex(b[0])}")
    # Unicorn reports the next EIP, not the faulting one, for trap-like events.
    if a[1] != b[1] and not (a[0] & 0x100):
        d.append(f"eip ours={a[1]:#x} unicorn={b[1]:#x}")
    if (a[2] ^ b[2]) & CMP_FLAGS:
        d.append(f"eflags ours={a[2] & CMP_FLAGS:#x} unicorn={b[2] & CMP_FLAGS:#x}")
    for n, x, y in zip(NAMES, a[3], b[3]):
        if x != y:
            d.append(f"{n} ours={x:#010x} unicorn={y:#010x}")
    if a[4] != b[4]:
        i = next(i for i in range(DATA_LEN) if a[4][i] != b[4][i])
        d.append(f"mem[{DATA + i:#x}] ours={a[4][i:i + 4].hex()} unicorn={b[4][i:i + 4].hex()}")
    return d


def minimise(binary, case):
    """Return the shortest prefix of whole generated instructions that still differs."""
    cuts = [off for off, _ in case["marks"][1:]] + [len(case["code"])]
    for i, cut in enumerate(cuts):
        short = dict(case, code=case["code"][:cut])
        d = differences(run_ours(binary, [short])[0], reference(short))
        if d:
            off, name = case["marks"][i]
            return name, case["code"][off:cut], d
    return "?", b"", []


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cases", type=int, default=5000)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--length", type=int, default=40)
    ap.add_argument("--show", type=int, default=10)
    args = ap.parse_args()
    root = Path(__file__).resolve().parents[2]
    subprocess.run(["cargo", "build", "--release", "-q", "-p", "xbox-x86", "--example", "cpudiff"],
                   cwd=root, check=True)
    binary = str(root / "target/release/examples/cpudiff")

    failures = 0
    shown = 0
    outcomes = Counter()
    groups = Counter()
    for start in range(0, args.cases, 500):
        cases = [make_case(args.seed * 1_000_000 + i, args.length)
                 for i in range(start, min(start + 500, args.cases))]
        for case, ours in zip(cases, run_ours(binary, cases)):
            ref = reference(case)
            outcomes[ref[0]] += 1
            if differences(ours, ref):
                failures += 1
                name, code, d = minimise(binary, case)
                groups[name] += 1
                if shown < args.show:
                    shown += 1
                    print(f"seed {case['seed']} {case['bits']}-bit {name} [{code.hex(' ')}]: {'; '.join(d)}")
    print(f"cases {args.cases}, instructions/case {args.length} (generator units), seed {args.seed}")
    print("unicorn outcomes:", {(hex(k) if isinstance(k, int) else k): v for k, v in sorted(outcomes.items(), key=str)})
    print(f"mismatching cases: {failures}", dict(groups) if groups else "")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
