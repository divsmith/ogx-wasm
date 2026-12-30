#!/usr/bin/env python3
"""Independent reference: run the guest under Unicorn and record final state.

count_iters runs with a per-instruction hook (exact retired count, REP counted
once); bench_iters runs unhooked (final registers + memory hash only)."""
import hashlib, json, struct, sys
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import *

BASE, SIZE, ENTRY, HLT = 0x80000000, 0x1000000, 0x80010000, 0x8001000D
HASH_LO, HASH_HI = 0x10000, 0x400000  # guest image, data and stack
REGS = [UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EDX, UC_X86_REG_EBX,
        UC_X86_REG_ESP, UC_X86_REG_EBP, UC_X86_REG_ESI, UC_X86_REG_EDI]

def run(code, iters, count):
    uc = Uc(UC_ARCH_X86, UC_MODE_32)
    uc.mem_map(BASE, SIZE)
    uc.mem_write(ENTRY, code)
    uc.reg_write(UC_X86_REG_ECX, iters)
    state = {"n": 0, "last": None, "iters": 0}
    if count:
        rep = {}
        def hook(u, addr, size, _):
            r = rep.get(addr)
            if r is None:
                r = rep[addr] = bytes(u.mem_read(addr, 1))[0] in (0xF2, 0xF3)
            if r:
                state["iters"] += 1
                if state["last"] == addr:
                    return
            state["n"] += 1
            state["last"] = addr
        uc.hook_add(UC_HOOK_CODE, hook)
    uc.emu_start(ENTRY, HLT)
    assert code[HLT - ENTRY] == 0xF4 and uc.reg_read(UC_X86_REG_EIP) == HLT
    out = {"iters": iters, "regs": [uc.reg_read(r) for r in REGS],
           "sha256": hashlib.sha256(bytes(uc.mem_read(BASE + HASH_LO, HASH_HI - HASH_LO))).hexdigest()}
    if count:
        out["instructions"] = state["n"] + 1  # + the final HLT
    return out

if __name__ == "__main__":
    code = open(sys.argv[1], "rb").read()
    count_iters, bench_iters = int(sys.argv[2]), int(sys.argv[3])
    json.dump({"hash_range": [HASH_LO, HASH_HI], "count": run(code, count_iters, True),
               "bench": run(code, bench_iters, False)}, sys.stdout, indent=1)
