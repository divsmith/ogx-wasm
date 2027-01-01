#!/usr/bin/env python3
"""Compare a hardware access trace with the xemu reference.

  compare.py REFERENCE OURS [--strict] [--until N]
  compare.py REFERENCE OURS --by-device        # each device's own sequence
  compare.py REFERENCE --dump [FIRST LAST]     # decoded listing
  compare.py REFERENCE --milestones            # needs REFERENCE.pc

Lines are "<op> <addr> <size> <value>" (ir/ow port, mr/mw MMIO); extra fields,
blank lines and "#" comments are ignored. Line numbers are those of the file.
Exit status 0 = OURS matches the reference up to N (or its end).
"""
from __future__ import annotations

import argparse
import collections
import os
import sys

# ---------------------------------------------------------------- input

Acc = collections.namedtuple("Acc", "line op addr size val")


def load(path):
    out = []
    with open(path) as f:
        for n, line in enumerate(f, 1):
            p = line.split("#")[0].split()
            if not p:
                continue
            try:
                op, addr, size, val = p[0], int(p[1], 16), int(p[2]), int(p[3], 16)
                assert op in ("ir", "ow", "mr", "mw") and size in (1, 2, 4)
            except (IndexError, ValueError, AssertionError):
                sys.exit(f"{path}:{n}: bad line: {line.rstrip()!r}")
            # NV2A instance memory is plain RAM in xemu, so its traces omit it.
            if not (op[0] == "m" and 0xFD700000 <= addr < 0xFD800000):
                out.append(Acc(n, op, addr, size, val))
    return out


def fmt(a):
    return f"{a.op} {a.addr:08x} {a.size} {a.val:0{a.size * 2}x}"


# ---------------------------------------------------------------- decoding

SMBUS_DEV = {0x10: "SMC", 0x54: "EEPROM", 0x4C: "temp", 0x45: "Conexant",
             0x6A: "Focus", 0x70: "Xcalibur"}
SMC_REG = {0x01: "version", 0x04: "AV pack", 0x1C: "challenge0", 0x1D: "challenge1",
           0x1E: "challenge2", 0x1F: "challenge3", 0x20: "response0", 0x21: "response1"}
NV_BLOCKS = [(0x000000, "PMC"), (0x001000, "PBUS"), (0x002000, "PFIFO"), (0x007000, "PRMA"),
             (0x008000, "PVIDEO"), (0x009000, "PTIMER"), (0x00A000, "PCOUNTER"),
             (0x00B000, "PVPE"), (0x00D000, "PTV"), (0x0A0000, "PRMFB"), (0x0C0000, "PRMVIO"),
             (0x100000, "PFB"), (0x101000, "PSTRAPS"), (0x200000, "(0x200000)"),
             (0x400000, "PGRAPH"), (0x600000, "PCRTC"), (0x601000, "PRMCIO"),
             (0x680000, "PRAMDAC"), (0x681000, "PRMDIO"), (0x700000, "PRAMIN"),
             (0x800000, "USER")]
PORTS = {0x20: "PIC1 cmd", 0x21: "PIC1 data", 0xA0: "PIC2 cmd", 0xA1: "PIC2 data",
         0x40: "PIT ch0", 0x41: "PIT ch1", 0x42: "PIT ch2", 0x43: "PIT ctl", 0x61: "port 61",
         0x2E: "SuperIO index", 0x2F: "SuperIO data", 0x4D0: "ELCR1", 0x4D1: "ELCR2",
         0x8008: "ACPI PM timer"}


class Decoder:
    """Stateful: feed accesses in order."""

    def __init__(self):
        self.cfg = 0
        self.rtc = 0
        self.smb = {4: 0, 8: 0, 6: 0}
        self.readback = False

    def __call__(self, a):
        if a.op[0] == "m":
            for base in (0x0F000000, 0xFD000000):
                if base <= a.addr < base + 0x1000000:
                    off = a.addr - base
                    name, start = next((n, s) for s, n in reversed(NV_BLOCKS) if off >= s)
                    return f"NV2A {name}+{off - start:#x}"
            for base, size, name in ((0xFE800000, 0x80000, "APU"), (0xFEC00000, 0x1000, "AC97"),
                                     (0xFED00000, 0x1000, "OHCI0"), (0xFED08000, 0x1000, "OHCI1"),
                                     (0xFEF00000, 0x400, "NIC")):
                if base <= a.addr < base + size:
                    return f"{name}+{a.addr - base:#x}"
            return "MMIO ?"
        p = a.addr
        if a.op == "ow" and p == 0xCF8 and a.size == 4:
            self.cfg = a.val
            return "PCI addr " + self._pci(a.val & 0xFC)
        if 0xCFC <= p <= 0xCFF:
            return "PCI cfg " + self._pci((self.cfg & 0xFC) + p - 0xCFC)
        if 0xC000 <= p < 0xC010:
            return self._smbus(a, p - 0xC000)
        if p == 0x70 and a.op == "ow":
            self.rtc = a.val & 0x7F
            return f"RTC index {self.rtc:#04x}"
        if p == 0x71:
            return f"RTC data [{self.rtc:#04x}]"
        if p in PORTS:
            return PORTS[p]
        if 0x8000 <= p < 0x8100:
            return f"ACPI+{p - 0x8000:#x}"
        if 0x1F0 <= p <= 0x1F7 or p == 0x3F6:
            return "IDE primary"
        if 0x3F8 <= p <= 0x3FF:
            return "UART"
        return ""

    def _pci(self, reg):
        c = self.cfg
        return f"{c >> 16 & 0xFF:02x}:{c >> 11 & 31:02x}.{c >> 8 & 7} reg {reg:#04x}"

    def _smbus(self, a, off):
        reg = {0: "status", 2: "control", 4: "address", 6: "data", 8: "command"}.get(off, f"+{off:#x}")
        if a.op == "ow" and off in self.smb:
            self.smb[off] = a.val
        dev, rd = self.smb[4] >> 1, self.smb[4] & 1
        cmd = self.smb[8]
        name = SMBUS_DEV.get(dev, f"dev {dev:#x}")
        what = f"{name} reg {cmd:#04x}"
        if dev == 0x10 and cmd in SMC_REG:
            what += f" ({SMC_REG[cmd]})"
        if off == 6 and a.op == "ow":
            self.readback = True
        if off == 2 and a.op == "ow" and a.val & 8:
            self.readback = False
            kind = "read" if rd else f"write {self.smb[6]:#x}"
            return f"SMBus START {kind} {what}"
        if off == 6 and a.op == "ir" and not self.readback:
            return f"SMBus data <- {what}"
        return f"SMBus {reg}" + (f" [{what}]" if off == 8 else "")


def decode_all(trace):
    d = Decoder()
    return [d(a) for a in trace]


# ---------------------------------------------------------------- tolerances
# Each is narrow and counted; --strict disables all of them.

TOL_PMTIMER = "value of ACPI PM timer read (ir 0x8008)"
TOL_RTC = "value of RTC time/date read (ir 0x71, index 0,2,4,6-9)"
TOL_UIP = "RTC register A update-in-progress bit (ir 0x71 index 0x0A, bit 7)"
TOL_POLL = "extra reads in a poll of SMBus status / PM timer / RTC data"
TOL_EOI = "unpaired PIC specific EOI (ow 0x20/0xA0 value 0x6n): interrupt timing"


def is_eoi(a):
    return a.op == "ow" and a.addr in (0x20, 0xA0) and a.val & 0xF8 == 0x60


def key(a):
    return a.op, a.addr, a.size


def equal(r, o, rtc, strict, used):
    if key(r) != key(o):
        return False
    if r.val == o.val:
        return True
    if strict or r.op != "ir":
        return False
    if r.addr == 0x8008:
        used[TOL_PMTIMER] += 1
    elif r.addr == 0x71 and rtc in (0, 2, 4, 6, 7, 8, 9):
        used[TOL_RTC] += 1
    elif r.addr == 0x71 and rtc == 0x0A and (r.val ^ o.val) == 0x80:
        used[TOL_UIP] += 1
    else:
        return False
    return True


def run_end(t, i):
    """Index of the last access in the run of identical-port reads starting at i."""
    while i + 1 < len(t) and key(t[i + 1]) == key(t[i]):
        i += 1
    return i


def compare(ref, ours, strict, until):
    used = collections.Counter()
    i = j = matched = 0
    rtc = 0
    end = len(ref)
    if until is not None:
        end = next((k for k, a in enumerate(ref) if a.line > until), len(ref))
    while i < end and j < len(ours):
        r, o = ref[i], ours[j]
        if not strict and r.op == "ir" and r.addr in (0xC000, 0x8008, 0x71) and key(r) == key(o):
            i2, j2 = run_end(ref, i), run_end(ours, j)
            extra = abs((i2 - i) - (j2 - j))
            if extra and equal(ref[i2], ours[j2], rtc, strict, used):
                used[TOL_POLL] += extra
                matched += min(i2 - i, j2 - j) + 1
                i, j = i2 + 1, j2 + 1
                continue
        if equal(r, o, rtc, strict, used):
            if r.op == "ow" and r.addr == 0x70:
                rtc = r.val & 0x7F
            matched += 1
            i += 1
            j += 1
        elif not strict and is_eoi(r):
            used[TOL_EOI] += 1
            i += 1
        elif not strict and is_eoi(o):
            used[TOL_EOI] += 1
            j += 1
        else:
            return matched, i, j, used, False
    return matched, i, j, used, i >= end


def device(a):
    """The stream an access belongs to, or None for the PIC, whose accesses
    follow interrupt timing."""
    p = a.addr
    if a.op[0] == "m":
        for base, size, name in ((0xFD000000, 0x1000000, "NV2A"), (0xFE800000, 0x80000, "APU"),
                                 (0xFEC00000, 0x1000, "AC97"), (0xFED00000, 0x1000, "OHCI0"),
                                 (0xFED08000, 0x1000, "OHCI1"), (0xFEF00000, 0x400, "NIC")):
            if base <= p < base + size:
                return name
        return "other MMIO"
    if p in (0x20, 0x21, 0xA0, 0xA1, 0x4D0, 0x4D1):
        return None
    for lo, hi, name in ((0xCF8, 0xCFF, "PCI config"), (0xC000, 0xC00F, "SMBus"),
                         (0x1F0, 0x1F7, "IDE"), (0x3F6, 0x3F6, "IDE"), (0xFF60, 0xFF6F, "IDE"),
                         (0x8000, 0x80FF, "ACPI"), (0x70, 0x73, "RTC")):
        if lo <= p <= hi:
            return name
    return "other ports"


def by_device(ref, ours, args):
    """Compare each device's accesses on their own: devices driven by separate
    threads and interrupts interleave differently when host latency differs."""
    def split(t):
        d = collections.defaultdict(list)
        for a in t:
            d[device(a)].append(a)
        return d

    if args.until is not None:
        ref = [a for a in ref if a.line <= args.until]
    r, o = split(ref), split(ours)
    ok = True
    for name in sorted((set(r) | set(o)) - {None}):
        a, b = r[name], o[name]
        matched, i, j, _, _ = compare(a, b, args.strict, None)
        if i >= len(a):
            state = "match"
        elif j >= len(b):
            state = f"ours ends early; reference next is line {a[i].line}"
        else:
            state = f"diverges at reference line {a[i].line}, our line {b[j].line}"
        ok &= i >= len(a)
        print(f"{name:12s} reference {len(a):6d}  ours {len(b):6d}  matched {matched:6d}  {state}")
        if i < len(a):
            # Different order is expected between threads; different accesses are not.
            for label, t, u in (("only in reference", a, b), ("only in ours", b, a)):
                seen = {(x.op, x.addr, x.size, x.val) for x in u}
                missing = collections.Counter(
                    fmt(x) for x in t if (x.op, x.addr, x.size, x.val) not in seen)
                total = sum(missing.values())
                print(f"  {label}: {total} accesses, {len(missing)} distinct")
                for text, n in missing.most_common(args.context * 2):
                    print(f"      {n:6d} x {text}")
        if i < len(a) and args.context and args.order:
            for label, t, k in (("reference", a, i), ("ours", b, j)):
                if t:
                    show(label, t, decode_all(t), min(k, len(t) - 1), args.context)
    print("RESULT: " + ("every device's sequence matches" if ok else "differences above"))
    return 0 if ok else 1


def show(label, t, dec, at, context):
    print(f"  {label}:")
    for k in range(max(0, at - context), min(len(t), at + context + 1)):
        mark = ">>" if k == at else "  "
        print(f"  {mark} {t[k].line:7d}  {fmt(t[k]):28s} {dec[k]}")


def milestones(ref, path):
    if not os.path.exists(path + ".pc"):
        sys.exit(f"{path}.pc not found (written by normalize.py)")
    with open(path + ".pc") as f:
        pcs = [int(x, 16) for x in f]
    dec = decode_all(ref)

    def region(pc):
        if pc >= 0xFFFFFE00:
            return "MCPX ROM"
        if 0x00400000 <= pc < 0x00500000 or 0x80400000 <= pc < 0x80500000 or 0x90000 <= pc < 0xA0000:
            return "2BL"
        if 0x80010000 <= pc < 0x80400000:
            return "kernel"
        return "other"

    def pr(title, k):
        if k is None:
            print(f"{title}: not found")
        else:
            a = ref[k]
            print(f"{title}: line {a.line}: {fmt(a)}  pc={pcs[a.line - 1]:08x}  {dec[k]}")

    regs = [region(pcs[a.line - 1]) for a in ref]

    def first(pred):
        return next((k for k in range(len(ref)) if pred(k)), None)

    def last(pred):
        return next((k for k in reversed(range(len(ref))) if pred(k)), None)

    kernel = first(lambda k: regs[k] == "kernel")
    pr("last access from MCPX ROM (end of X-codes)", last(lambda k: regs[k] == "MCPX ROM"))
    pr("first access from 2BL", first(lambda k: regs[k] == "2BL"))
    pr("MCPX ROM disable (00:01.0 reg 0x80)", first(
        lambda k: regs[k] == "2BL" and ref[k].op == "ow" and dec[k] == "PCI cfg 00:01.0 reg 0x80"))
    for reg in (0x1C, 0x1D, 0x1E, 0x1F):
        pr(f"SMC challenge read {reg:#x}", first(
            lambda k: ref[k].op == "ir" and dec[k].startswith(f"SMBus data <- SMC reg {reg:#04x}")))
    for reg in (0x20, 0x21):
        pr(f"SMC response write {reg:#x}", first(
            lambda k: dec[k].startswith("SMBus START write") and f"SMC reg {reg:#04x}" in dec[k]))
    pr("last access from 2BL", last(lambda k: regs[k] == "2BL" and k < kernel))
    pr("first access from kernel", kernel)
    for name in ("MCPX ROM", "2BL", "kernel", "other"):
        print(f"accesses from {name}: {regs.count(name)}")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("reference")
    ap.add_argument("ours", nargs="?")
    ap.add_argument("--strict", action="store_true", help="no tolerances")
    ap.add_argument("--by-device", action="store_true",
                    help="compare each device's own sequence, ignoring how devices interleave")
    ap.add_argument("--order", action="store_true",
                    help="with --by-device, also show where each order first differs")
    ap.add_argument("--until", type=int, help="stop after this reference line")
    ap.add_argument("--context", type=int, default=8)
    ap.add_argument("--dump", nargs="*", type=int, metavar="LINE")
    ap.add_argument("--milestones", action="store_true")
    args = ap.parse_args()

    ref = load(args.reference)
    if args.milestones:
        milestones(ref, args.reference)
        return 0
    if args.dump is not None:
        lo, hi = (args.dump + [1, len(ref)][len(args.dump):])[:2]
        for a, d in zip(ref, decode_all(ref)):
            if lo <= a.line <= hi:
                print(f"{a.line:7d}  {fmt(a):28s} {d}")
        return 0
    if not args.ours:
        ap.error("OURS is required")

    ours = load(args.ours)
    if args.by_device:
        return by_device(ref, ours, args)
    matched, i, j, used, ok = compare(ref, ours, args.strict, args.until)
    print(f"reference: {args.reference} ({len(ref)} accesses)")
    print(f"ours:      {args.ours} ({len(ours)} accesses)")
    print(f"matched:   {matched} accesses; reference consumed through line "
          f"{ref[i - 1].line if i else 0}, ours through line {ours[j - 1].line if j else 0}")
    print("tolerances:" + (" disabled (--strict)" if args.strict else ""))
    if not args.strict:
        for t in (TOL_PMTIMER, TOL_RTC, TOL_UIP, TOL_POLL, TOL_EOI):
            print(f"  {used[t]:6d} x {t}")
    if ok:
        print("RESULT: match" + (f" through reference line {args.until}" if args.until else
                                 " (whole reference)"))
        if j < len(ours) and args.until is None:
            print(f"  note: ours has {len(ours) - j} accesses past the end of the reference")
        return 0
    if j >= len(ours):
        print(f"RESULT: ours ends early; reference next is line {ref[i].line}")
    else:
        print(f"RESULT: first divergence at reference line {ref[i].line}, our line {ours[j].line}")
    for label, t, k in (("reference", ref, i), ("ours", ours, j)):
        if t:
            show(label, t, decode_all(t), min(k, len(t) - 1), args.context)
    return 1


if __name__ == "__main__":
    sys.exit(main())
