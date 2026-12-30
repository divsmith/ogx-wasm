#!/usr/bin/env python3
"""Smoke test for the pinned Unicorn oracle: run a few 32-bit x86 instructions.

Exit status 0 only if the registers, EFLAGS and memory match the expected values.
"""
import struct
import sys

import unicorn
from unicorn import UC_ARCH_X86, UC_MODE_32, Uc
from unicorn.x86_const import (
    UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDX,
    UC_X86_REG_EFLAGS, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_XMM0,
)

PINNED = "2.1.4"
CODE, DATA = 0x1000, 0x2000

PROGRAM = bytes.fromhex(
    "b805000000"      # mov eax, 5
    "bb07000000"      # mov ebx, 7
    "01d8"            # add eax, ebx        -> 12
    "8906"            # mov [esi], eax
    "b9ffffffff"      # mov ecx, 0xffffffff
    "83c101"          # add ecx, 1          -> 0, CF=1 ZF=1
    "0f92c2"          # setb dl             -> 1
    "660f6ec0"        # movd xmm0, eax      (SSE2)
)


def main() -> int:
    print(f"unicorn {unicorn.__version__}")
    mu = Uc(UC_ARCH_X86, UC_MODE_32)
    mu.mem_map(CODE, 0x1000)
    mu.mem_map(DATA, 0x1000)
    mu.mem_write(CODE, PROGRAM)
    mu.reg_write(UC_X86_REG_ESI, DATA)
    mu.reg_write(UC_X86_REG_EDX, 0)
    mu.emu_start(CODE, CODE + len(PROGRAM))

    flags = mu.reg_read(UC_X86_REG_EFLAGS)
    got = {
        "eax": mu.reg_read(UC_X86_REG_EAX),
        "ebx": mu.reg_read(UC_X86_REG_EBX),
        "ecx": mu.reg_read(UC_X86_REG_ECX),
        "dl": mu.reg_read(UC_X86_REG_EDX) & 0xFF,
        "cf": flags & 1,
        "zf": (flags >> 6) & 1,
        "mem": struct.unpack("<I", mu.mem_read(DATA, 4))[0],
        "xmm0": mu.reg_read(UC_X86_REG_XMM0),
        "eip": mu.reg_read(UC_X86_REG_EIP),
    }
    want = {"eax": 12, "ebx": 7, "ecx": 0, "dl": 1, "cf": 1, "zf": 1, "mem": 12,
            "xmm0": 12, "eip": CODE + len(PROGRAM)}
    ok = unicorn.__version__ == PINNED
    if not ok:
        print(f"FAIL version: expected {PINNED}")
    for key, value in want.items():
        passed = got[key] == value
        ok &= passed
        print(f"{'PASS' if passed else 'FAIL'} {key}={got[key]:#x} expected {value:#x}")
    print(f"RESULT: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
