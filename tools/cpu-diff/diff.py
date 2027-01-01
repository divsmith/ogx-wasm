#!/usr/bin/env python3
"""Random-program differential test of crates/x86 against Unicorn (QEMU TCG).

Both run the same generated program in 16-bit real mode or flat 32-bit protected mode;
registers, EFLAGS, EIP, exception vector and 8 KiB of data memory are compared.
Known Unicorn/QEMU deviations from hardware that the harness works around: flags after a
faulting instruction are stale (taken from a second run), LOCK NEG sets wrong flags (not
generated), and CMPXCHG8B clobbers lazily held flags (materialised first).

Architecturally undefined flags are cleared by instructions emitted into the program
right after the instruction that leaves them undefined, so they cannot propagate.

--float tests x87, MMX and SSE1 instead. The final state is compared through FXSAVE.
Left out because results legitimately differ: transcendental functions, 64-bit
precision (and arithmetic on values with more than 53 significant bits), directed rounding of arithmetic, and the exception flags we do not model.

usage: diff.py [--float] [--cases N] [--seed S] [--length L] [--show K]
"""
import argparse
import gc
import multiprocessing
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


SCRATCH, FXAREA = DATA + 0x1D00, DATA + 0x1E00
MMX_OPS = ([*range(0x60, 0x6C), 0x74, 0x75, 0x76, 0xD1, 0xD2, 0xD3, 0xD5] + [*range(0xD8, 0xE6)]
           + [*range(0xE8, 0xF0), 0xF1, 0xF2, 0xF3, 0xF5, 0xF6, 0xF8, 0xF9, 0xFA, 0xFC, 0xFD, 0xFE])


class FloatGen(Gen):
    """32-bit mode only. Tracks the stack depth, as Unicorn ignores overflow."""

    def __init__(self, rng):
        super().__init__(rng, 32)
        self.single = rng.random() < 0.5
        self.control = 0x007F if self.single else 0x027F
        self.depth = 0
        self.emit(b"\xDB\xE3")
        self.set_control(self.control)

    def store(self, addr, data):
        for i in range(0, len(data), 4):
            self.emit(b"\xC7\x05", struct.pack("<I", addr + i), data[i:i + 4])

    def set_control(self, cw):
        self.store(SCRATCH + 0x20, struct.pack("<I", cw))
        self.emit(b"\xD9\x2D", struct.pack("<I", SCRATCH + 0x20))

    def value(self, single, nan=True):
        r = self.r
        if r.random() < 0.25:
            v = r.choice([0.0, -0.0, 1.0, -1.0, 2.5, -3.5, float("inf"), float("-inf"), 32767.5, -32768.5,
                          2147483647.0, -2147483649.0, 1e19])
        else:
            v = r.choice([-1, 1]) * (1 + r.random()) * 2.0 ** r.randrange(-25, 25)
            if r.random() < 0.3:
                v = float(r.randrange(-1000, 1000))
        if nan and r.random() < 0.04:
            if single:
                return struct.pack("<I", 0x7FC00000 | r.getrandbits(1) << 31 | r.getrandbits(22))
            return struct.pack("<Q", 0x7FF8 << 48 | r.getrandbits(1) << 63 | r.getrandbits(50))
        return struct.pack("<f" if single else "<d", v)

    def at(self, opcode, reg, addr):
        self.emit(opcode, (reg << 3) | 5, struct.pack("<I", addr))

    def x87_load(self):
        if self.depth == 8:
            return self.x87_store()
        self.depth += 1
        c = self.r.randrange(6)
        if c == 0:
            self.emit(0xD9, self.r.choice([0xE8, 0xEE]))
            if self.depth < 8 and self.r.random() < 0.3:
                # The other constants have 64 significant bits; only copy them.
                self.emit(0xD9, self.r.randrange(0xE9, 0xEE))
                self.at(0xDB, 7, DATA + 0x100 * self.r.randrange(16))
        elif c == 1 and self.depth > 1:
            self.emit(0xD9, 0xC0 + self.r.randrange(self.depth - 1))
        elif c == 2:
            self.store(SCRATCH, struct.pack("<i", self.r.randrange(-32768, 32768)))
            self.at(*self.r.choice([(0xDF, 0), (0xDB, 0), ]), SCRATCH)
        elif c == 3 and not self.single:
            self.store(SCRATCH, struct.pack("<q", self.r.randrange(-1 << 52, 1 << 52)))
            self.at(0xDF, 5, SCRATCH)
        else:
            single = self.single or self.r.random() < 0.3
            self.store(SCRATCH, self.value(single))
            self.at(0xD9 if single else 0xDD, 0, SCRATCH)

    def x87_arith(self):
        if not self.depth:
            return self.x87_load()
        i = self.r.randrange(self.depth)
        op = self.r.choice([0, 1, 4, 5, 6, 7])
        c = self.r.randrange(5)
        if c == 0:
            self.emit(0xD8, 0xC0 | op << 3 | i)
        elif c == 1:
            self.emit(0xDC, 0xC0 | op << 3 | i)
        elif c == 2 and i:
            self.emit(0xDE, 0xC0 | op << 3 | i)
            self.depth -= 1
        elif c == 3:
            self.store(SCRATCH, struct.pack("<i", self.r.randrange(-32768, 32768)))
            self.at(self.r.choice([0xDA, 0xDE]), op, SCRATCH)
        else:
            single = self.single or self.r.random() < 0.3
            self.store(SCRATCH, self.value(single))
            self.at(0xD8 if single else 0xDC, op, SCRATCH)

    def x87_compare(self):
        if self.depth < 2:
            return self.x87_load()
        i = self.r.randrange(self.depth)
        c = self.r.randrange(9)
        if c == 0:
            self.emit(0xD8, 0xD0 + i)
        elif c == 1:
            self.emit(0xDD, 0xE0 + i)
        elif c == 2:
            self.emit(0xDB, self.r.choice([0xE8, 0xF0]) + i)
        elif c == 3:
            self.emit(0xDF, self.r.choice([0xE8, 0xF0]) + i)
            self.depth -= 1
        elif c == 4:
            self.emit(0xD9, self.r.choice([0xE4, 0xE5]))
        elif c == 5:
            self.emit(self.r.choice([b"\xDE\xD9", b"\xDA\xE9"]))
            self.depth -= 2
        elif c == 6:
            self.emit(self.r.choice([0xDA, 0xDB]), 0xC0 + 8 * self.r.randrange(4) + i)
        elif c == 7:
            self.emit(self.r.choice([0xD8, 0xDD]), 0)
            self.code[-1] = 0xD8 + i if self.code[-2] == 0xD8 else 0xE8 + i
            self.depth -= 1
        else:
            self.emit(b"\xDF\xE0\x66\x25\x00\x7D")  # fnstsw ax; and ax, 0x7d00

    def x87_unary(self):
        if self.depth < 2:
            return self.x87_load()
        c = self.r.randrange(8)
        if c < 2:
            self.emit(0xD9, 0xE0 + c)
        elif c == 2:
            # FSQRT of a negative number leaves undefined condition bits.
            self.emit(b"\xD9\xE1\xD9\xFA")
        elif c == 3:
            self.emit(0xD9, 0xC8 + self.r.randrange(self.depth))
        elif c == 4:
            # Unicorn's FPREM mishandles infinities, NaNs, zeros and the sign of
            # a zero result, so give it a positive and a nonzero number.
            self.emit(b"\xDD\xD8\xDD\xD8")
            # Its FPREM1 is also wrong if the dividend is the smaller number.
            y = self.r.randrange(1, 1 << 12) / self.r.choice([1, 4, 64])
            for v in (y * self.r.choice([-1, 1]), y * 2 + self.r.randrange(1, 1 << 20) / 64):
                self.store(SCRATCH, struct.pack("<f", v))
                self.at(0xD9, 0, SCRATCH)
            self.emit(0xD9, self.r.choice([0xF5, 0xF8]))
        elif c == 5 and self.depth < 8:
            # Unicorn's FXTRACT is wrong for infinities and NaNs, so use a number.
            self.store(SCRATCH, struct.pack("<i", self.r.randrange(1, 1 << 24) * self.r.choice([-1, 1])))
            self.emit(b"\xDD\xD8")
            self.at(0xDB, 0, SCRATCH)
            self.emit(b"\xD9\xF4")
            self.depth += 1
        elif c == 6:
            self.emit(0xDD, 0xD0 + self.r.randrange(self.depth))
        else:
            # fscale by a small amount
            self.store(SCRATCH, struct.pack("<i", self.r.randrange(-20, 20)))
            if self.depth < 8:
                self.at(0xDB, 0, SCRATCH)
                self.emit(b"\xD9\xC9\xD9\xFD\xDD\xD9")

    def x87_store(self):
        if not self.depth:
            return self.x87_load()
        rc = self.r.randrange(4)
        self.set_control(self.control | rc << 10)
        out = DATA + 0x100 * self.r.randrange(16)
        opcode, reg, pops = self.r.choice([(0xD9, 2, 0), (0xD9, 3, 1), (0xDD, 2, 0), (0xDD, 3, 1), (0xDB, 2, 0),
                                           (0xDB, 3, 1), (0xDF, 2, 0), (0xDF, 3, 1), (0xDF, 7, 1), (0xDB, 7, 1),
                                           (0xDF, 6, 1), (0, 0, 0)])
        if (opcode, reg) == (0xDF, 6):
            # Unicorn does not produce the indefinite value for FBSTP out of range.
            self.store(SCRATCH, struct.pack("<i", self.r.getrandbits(31) - (1 << 30)))
            self.emit(b"\xDD\xD8")
            self.at(0xDB, 0, SCRATCH)
        if opcode:
            self.at(opcode, reg, out)
            self.depth -= pops
        else:
            self.emit(0xD9, 0xFC)
        self.set_control(self.control)

    def mmx(self):
        # MMX takes over the register stack, so leave it empty afterwards.
        self.emit(b"\xDB\xE3")
        self.set_control(self.control)
        self.depth = 0
        for n in range(8):
            if self.r.random() < 0.6:
                self.at(b"\x0F\x6F", n, self.pointer() & ~7)
        for _ in range(self.r.randrange(1, 12)):
            a, b = self.r.randrange(8), self.r.randrange(8)
            c = self.r.randrange(14)
            if c < 8:
                op = self.r.choice(MMX_OPS)
                if op in (0xD1, 0xD2, 0xD3, 0xE1, 0xE2, 0xF1, 0xF2, 0xF3) and self.r.random() < 0.8:
                    self.store(SCRATCH, struct.pack("<Q", self.r.randrange(70)))
                    self.at(bytes([0x0F, op]), a, SCRATCH)
                elif self.r.random() < 0.3:
                    self.at(bytes([0x0F, op]), a, self.pointer())
                else:
                    self.emit(0x0F, op, 0xC0 | a << 3 | b)
            elif c == 8:
                op, reg = self.r.choice([(0x71, 2), (0x71, 4), (0x71, 6), (0x72, 2), (0x72, 4), (0x72, 6),
                                         (0x73, 2), (0x73, 6)])
                self.emit(0x0F, op, 0xC0 | reg << 3 | a, self.r.randrange(70))
            elif c == 9:
                self.emit(0x0F, 0x70, 0xC0 | a << 3 | b, self.r.getrandbits(8))
            elif c == 10:
                self.emit(0x0F, 0xC4, 0xC0 | a << 3 | self.r.randrange(8), self.r.getrandbits(8))
            elif c == 11:
                self.emit(0x0F, self.r.choice([0xC5, 0xC5]), 0xC0 | self.dst_reg() << 3 | b, self.r.getrandbits(8))
            elif c == 12:
                self.emit(0x0F, 0xD7, 0xC0 | self.dst_reg() << 3 | b)
            elif self.r.random() < 0.5:
                self.emit(0x0F, self.r.choice([0x6E, 0x7E]), 0xC0 | a << 3 | self.dst_reg())
            else:
                self.set_reg(7, self.pointer())
                self.emit(0x0F, 0xF7, 0xC0 | a << 3 | b)
        for n in range(8):
            self.at(b"\x0F\x7F", n, DATA + 0x1000 + 8 * self.r.randrange(64))
        if self.r.random() < 0.8:
            self.emit(b"\x0F\x77")
        self.emit(b"\xDB\xE3")
        self.set_control(self.control)

    def sse_load(self):
        # No NaNs: given two, Unicorn picks by the x87 rule, not the first operand.
        self.store(SCRATCH, b"".join(self.value(True, nan=False) for _ in range(4)))
        self.at(self.r.choice([b"\x0F\x10", b"\x0F\x28", b"\xF3\x0F\x10", b"\x0F\x12", b"\x0F\x16"]),
                self.r.randrange(8), SCRATCH)

    def sse(self):
        a, b = self.r.randrange(8), self.r.randrange(8)
        pair = 0xC0 | a << 3 | b
        rep = self.r.choice([b"", b"\xF3"])
        c = self.r.randrange(10)
        if c < 4:
            op = self.r.choice([0x51, 0x52, 0x53, 0x58, 0x59, 0x5C, 0x5D, 0x5E, 0x5F])
            if self.r.random() < 0.4:
                self.store(SCRATCH, b"".join(self.value(True, nan=False) for _ in range(4)))
                self.at(rep + bytes([0x0F, op]), a, SCRATCH)
            else:
                self.emit(rep, 0x0F, op, pair)
        elif c == 4:
            self.emit(0x0F, self.r.choice([0x54, 0x55, 0x56, 0x57, 0x14, 0x15, 0x12, 0x16, 0x10, 0x28]), pair)
        elif c == 5:
            self.emit(rep, 0x0F, 0xC2, pair, self.r.randrange(8))
        elif c == 6:
            self.emit(0x0F, 0xC6, pair, self.r.getrandbits(8))
        elif c == 7:
            self.emit(0x0F, self.r.choice([0x2E, 0x2F]), pair)
        elif c == 8:
            self.emit(0x0F, 0x50, 0xC0 | self.dst_reg() << 3 | b)
            self.emit(b"\xF3\x0F\x2A", 0xC0 | a << 3 | self.r.randrange(8))
        else:
            self.store(SCRATCH + 0x20, struct.pack("<I", 0x1F80 | self.r.randrange(4) << 13))
            self.at(b"\x0F\xAE", 2, SCRATCH + 0x20)
            self.emit(b"\xF3\x0F", self.r.choice([0x2C, 0x2D]), 0xC0 | self.dst_reg() << 3 | b)
            self.store(SCRATCH + 0x20, struct.pack("<I", 0x1F80))
            self.at(b"\x0F\xAE", 2, SCRATCH + 0x20)
            self.at(self.r.choice([b"\x0F\x11", b"\x0F\x29", b"\xF3\x0F\x11", b"\x0F\x13", b"\x0F\x17"]),
                    a, DATA + 16 * self.r.randrange(64))

    def program(self, length):
        # Set CR4.OSFXSR here: setting it through Unicorn's API has no effect.
        self.emit(b"\xB8\x00\x02\x00\x00\x0F\x22\xE0")
        for n in range(8):
            self.at(b"\x0F\x57", n, 0)
            self.code[-5:] = bytes([0xC0 | n << 3 | n])
        classes = [(self.x87_load, 20), (self.x87_arith, 30), (self.x87_compare, 14), (self.x87_unary, 12),
                   (self.x87_store, 12), (self.mmx, 4), (self.sse_load, 10), (self.sse, 25)]
        funcs, weights = zip(*classes)
        marks = []
        for _ in range(length):
            f = self.r.choices(funcs, weights)[0]
            marks.append((len(self.code), f.__name__))
            f()
        return marks


# Unicorn's FXSAVE leaves out the SSE registers, so MOVUPS stores them.
FXSAVE = b"\x0F\xAE\x05" + struct.pack("<I", FXAREA) + b"".join(
    bytes([0x0F, 0x11, n << 3 | 5]) + struct.pack("<I", FXAREA + 160 + 16 * n) for n in range(8))


def mask_float(data):
    """Clear what FXSAVE stores but the comparison leaves out."""
    d = bytearray(data)
    fx = FXAREA - DATA
    status = struct.unpack_from("<H", d, fx + 2)[0] & 0x7D00  # top of stack, C3 C2 C0
    struct.pack_into("<H", d, fx + 2, status)
    d[fx + 5:fx + 24] = bytes(19)  # opcode, instruction and data pointers
    d[fx + 24:fx + 32] = bytes(8)  # MXCSR and its mask
    top = struct.unpack_from("<H", d, fx + 2)[0] >> 11 & 7
    for n in range(8):
        if not d[fx + 4] >> (top + n & 7) & 1:
            d[fx + 32 + 16 * n:fx + 42 + 16 * n] = bytes(10)  # empty: contents do not matter
        d[fx + 42 + 16 * n:fx + 48 + 16 * n] = bytes(6)
    d[fx + 288:] = bytes(224)
    return bytes(d)


def make_float_case(seed, length):
    rng = random.Random(seed)
    g = FloatGen(rng)
    marks = g.program(length)
    regs = [rng.getrandbits(32) for _ in range(8)]
    regs[4] = DATA + 0x1800
    return dict(seed=seed, bits=32, code=bytes(g.code) + FXSAVE, regs=regs, flags=2, data=rng.randbytes(DATA_LEN),
                marks=marks, float=True)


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
    # Unicorn instances sit in reference cycles and map large buffers, which
    # makes starting a process very slow until they are freed.
    gc.collect()
    out = subprocess.run([binary], input=b"".join(map(encode, cases)), capture_output=True, check=True)
    size = 44 + DATA_LEN
    assert len(out.stdout) == size * len(cases)
    results = []
    for i in range(len(cases)):
        rec = out.stdout[i * size:(i + 1) * size]
        v = struct.unpack("<11I", rec[:44])
        results.append((v[0], v[1], v[2], list(v[3:]), rec[44:]))
    return results


def differences(a, b, floats=False):
    d = []
    if floats:
        a, b = (*a[:4], mask_float(a[4])), (*b[:4], mask_float(b[4]))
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
    floats = case.get("float", False)
    tail = FXSAVE if floats else b""
    cuts = [off for off, _ in case["marks"][1:]] + [len(case["code"]) - len(tail)]
    for i, cut in enumerate(cuts):
        short = dict(case, code=case["code"][:cut] + tail)
        d = differences(run_ours(binary, [short])[0], reference(short), floats)
        if d:
            off, name = case["marks"][i]
            return name, case["code"][off:cut], d
    return "?", b"", []


CHUNK = 50


def run_chunk(job):
    """Run some cases; returns Unicorn's outcomes and the seeds that differ."""
    binary, floats, length, seeds = job
    cases = [(make_float_case if floats else make_case)(s, length) for s in seeds]
    statuses, failed = [], []
    for case, ours in zip(cases, run_ours(binary, cases)):
        ref = reference(case)
        statuses.append(ref[0])
        if differences(ours, ref, floats):
            failed.append(case["seed"])
    return statuses, failed


def minimise_seed(job):
    binary, floats, length, seed = job
    return minimise(binary, (make_float_case if floats else make_case)(seed, length))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--float", action="store_true", help="test x87, MMX and SSE1")
    ap.add_argument("--cases", type=int, default=5000)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--length", type=int, default=40)
    ap.add_argument("--show", type=int, default=10)
    ap.add_argument("--jobs", type=int, default=4, help="processes")
    args = ap.parse_args()
    root = Path(__file__).resolve().parents[2]
    subprocess.run(["cargo", "build", "--release", "-q", "-p", "xbox-x86", "--example", "cpudiff"],
                   cwd=root, check=True)
    binary = str(root / "target/release/examples/cpudiff")

    failures = []
    outcomes = Counter()
    jobs = [(binary, args.float, args.length, [args.seed * 1_000_000 + i for i in
             range(start, min(start + CHUNK, args.cases))]) for start in range(0, args.cases, CHUNK)]
    with multiprocessing.Pool(args.jobs) as pool:
        for statuses, failed in pool.imap(run_chunk, jobs):
            outcomes.update(statuses)
            failures += failed
        # Minimising is slow, so only for the cases that are shown.
        shown = [(binary, args.float, args.length, seed) for seed in failures[:args.show]]
        groups = Counter()
        for seed, (name, code, d) in zip(failures, pool.imap(minimise_seed, shown)):
            groups[name] += 1
            print(f"seed {seed} {name} [{code.hex(' ')}]: {'; '.join(d)}")
    print(f"cases {args.cases}, instructions/case {args.length} (generator units), seed {args.seed}")
    print("unicorn outcomes:", {(hex(k) if isinstance(k, int) else k): v for k, v in sorted(outcomes.items(), key=str)})
    print(f"mismatching cases: {len(failures)}", f"shown: {dict(groups)}" if groups else "")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
