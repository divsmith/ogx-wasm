#!/usr/bin/env python3
"""Parse and check an NV2A command-stream dump; print counts only.

Exit status is non-zero if the file is malformed, a memory payload does not match
its recorded FNV-1a hash, a reference to elided data has no earlier payload, or
the file contains no commands.
"""
import collections
import struct
import sys

OPS = {1: "clear_report_value", 2: "clear_surface", 3: "draw_begin", 4: "draw_end",
       5: "flip_stall", 6: "flush_draw", 7: "get_report", 8: "image_blit",
       9: "surface_update", 10: "flush_pending_reports"}
STATES = {1: "vsh_program", 2: "vsh_constants", 3: "ltctxa", 4: "ltctxb", 5: "ltc1",
          6: "pipeline", 7: "vertex_attrs", 8: "inline_array", 9: "inline_elements",
          10: "inline_buffer", 11: "draw_arrays", 12: "blit"}
MEMS = {1: "vertex", 2: "texture", 3: "palette", 4: "surface_color",
        5: "surface_zeta", 6: "blit_src", 7: "blit_dst"}
MEM_HDR = struct.Struct("<IQIQB")


def fnv1a(data: bytes) -> int:
    h = 0xCBF29CE484222325
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def main(path: str, verify_limit: int = 64 << 20) -> int:
    ops, states, mems = (collections.Counter() for _ in range(3))
    mem_bytes = collections.Counter()
    seen: set = set()
    verified = 0
    regs = frames = seq = 0
    end = None
    with open(path, "rb") as f:
        if f.read(8) != b"NV2ADUMP" or struct.unpack("<I", f.read(4))[0] != 1:
            sys.exit("bad magic or version")
        while True:
            head = f.read(8)
            if not head:
                break
            if len(head) < 8:
                sys.exit("truncated record header")
            kind, length = struct.unpack("<II", head)
            body = f.read(length)
            if len(body) != length:
                sys.exit("truncated record")
            if kind == 1:
                print(body.decode().strip().replace("\n", " "))
            elif kind == 2:
                op, n, frame, _param = struct.unpack("<4I", body)
                if n != seq:
                    sys.exit(f"sequence gap at {seq}")
                seq += 1
                ops[OPS[op]] += 1
                frames = max(frames, frame + 1)
            elif kind == 3:
                regs += length // 8
            elif kind == 4:
                states[STATES[struct.unpack_from("<I", body)[0]]] += 1
            elif kind == 5:
                mkind, addr, mlen, digest, has = MEM_HDR.unpack_from(body)
                key = (addr, mlen, digest)
                mems[MEMS[mkind]] += 1
                if has:
                    if length != MEM_HDR.size + mlen:
                        sys.exit("bad memory record length")
                    if verified + mlen <= verify_limit:
                        if fnv1a(body[MEM_HDR.size:]) != digest:
                            sys.exit("memory hash mismatch")
                        verified += mlen
                    seen.add(key)
                    mem_bytes[MEMS[mkind]] += mlen
                elif key not in seen:
                    sys.exit("reference to data that was never stored")
            elif kind == 6:
                end = body.decode()
            else:
                sys.exit(f"unknown record type {kind}")
    print(f"frames={frames} ops={seq} register_updates={regs} end={end!r}")
    print("ops:", dict(ops))
    print("state records:", dict(states))
    print("memory records:", dict(mems))
    print("stored payload bytes:", dict(mem_bytes))
    print(f"hash-verified payload bytes: {verified}")
    return 0 if seq else 1


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1]))
