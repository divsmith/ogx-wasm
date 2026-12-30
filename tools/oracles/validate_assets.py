#!/usr/bin/env python3
"""Validate the local Xbox ROM / HDD / XISO assets against xemu's requirements.

Checks (all read-only; nothing is modified):
  * MCPX boot ROM : exactly 512 bytes (hw/xbox/xbox.c xbox_flash_init),
                    x86 reset vector at offset 0x1F0 looks executable.
  * BIOS / flash  : 256 KiB..1 MiB, power-of-two multiple of 64 KiB that tiles
                    the 16 MiB flash window at 0xFF000000 cleanly, and passes
                    xemu's `size % 65536 == 0` gate (hw/xbox/xbox.c).
  * HDD image     : qcow2 header parsed directly (magic, version, cluster size,
                    virtual size, no backing file) plus `qemu-img info/check`
                    when qemu-img is available.
  * XISO          : size is a whole number of 2048-byte sectors, XDVDFS volume
                    descriptor magic at sector 32, root directory parses, and
                    default.xbe + Forza.xbe exist with valid "XBEH" magic.

Defaults point at this workspace's gitignored Xbox-Emulator-Files/ directory
and the Forza XISO. Override with flags or environment variables:
  XBOX_MCPX, XBOX_BIOS, XBOX_HDD, XBOX_XISO

Exit status is 0 only when every required check passes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
from pathlib import Path

DEFAULT_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_MCPX = DEFAULT_ROOT / "Xbox-Emulator-Files/mcpx/mcpx_1.0.bin"
DEFAULT_BIOS = DEFAULT_ROOT / "Xbox-Emulator-Files/bios/Complex_4627.bin"
DEFAULT_HDD = DEFAULT_ROOT / "Xbox-Emulator-Files/hdd/xbox_hdd.qcow2"
DEFAULT_XISO = DEFAULT_ROOT.parent / (
    "forza-explorer/"
    "Forza Motorsport & Xbox Live Arcade (USA) (En,Ja,Fr,De,Es,It,Zh,Ko).xiso.iso"
)

# Constants taken from xemu hw/xbox/xbox.c (commit aebf218)
MCPX_REQUIRED_SIZE = 512
BIOS_MIN_SIZE = 256 * 1024
BIOS_MAX_SIZE = 1024 * 1024
BIOS_GRANULARITY = 65536
FLASH_WINDOW_SIZE = 16 * 1024 * 1024  # 0xFF000000..0xFFFFFFFF
BIOS_LOAD_ADDR = 0xFF000000
MCPX_OVERLAY_ADDR = 0xFFFFFE00  # top 512 bytes of the last BIOS copy

SECTOR_SIZE = 2048
XDVDFS_VD_SECTOR = 32
XDVDFS_MAGIC = b"MICROSOFT*XBOX*MEDIA"


class Report:
    def __init__(self) -> None:
        self.failures = 0
        self.warnings = 0

    def section(self, title: str) -> None:
        print()
        print(f"== {title} ==")

    def info(self, msg: str) -> None:
        print(f"  {msg}")

    def check(self, ok: bool, msg: str, detail: str = "") -> bool:
        tag = "PASS" if ok else "FAIL"
        if not ok:
            self.failures += 1
        suffix = f" ({detail})" if detail else ""
        print(f"  [{tag}] {msg}{suffix}")
        return ok

    def warn(self, msg: str) -> None:
        self.warnings += 1
        print(f"  [WARN] {msg}")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(8 * 1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def read_slice(path: Path, offset: int, length: int) -> bytes:
    with path.open("rb") as f:
        f.seek(offset)
        return f.read(length)


def is_all_same_byte(data: bytes, byte: int) -> bool:
    return len(data) > 0 and data.count(byte) == len(data)


def validate_mcpx(path: Path, rep: Report, do_hash: bool) -> bool:
    rep.section(f"MCPX boot ROM: {path}")
    if not rep.check(path.is_file(), "file exists"):
        return False
    size = path.stat().st_size
    rep.info(f"size: {size} bytes")
    if do_hash:
        rep.info(f"sha256: {sha256_file(path)}")
    ok = rep.check(
        size == MCPX_REQUIRED_SIZE,
        f"size is exactly {MCPX_REQUIRED_SIZE} bytes (xbox.c exits otherwise)",
        f"got {size}",
    )
    data = path.read_bytes() if size <= 4096 else b""
    if data:
        rep.check(
            not is_all_same_byte(data, 0x00) and not is_all_same_byte(data, 0xFF),
            "ROM is not blank (0x00/0xFF filled)",
        )
        reset = data[0x1F0:0x1F2] if len(data) >= 0x1F2 else b""
        rep.info(f"reset vector bytes at 0x1F0: {reset.hex()}")
        ok &= rep.check(
            len(reset) == 2 and reset[0] in (0xEB, 0xE9),
            "reset vector (file offset 0x1F0 -> 0xFFFFFFF0) starts with JMP rel8/rel32",
        )
        # 1BL code should not be all padding after the entry point.
        ok &= rep.check(
            len(set(data)) > 16,
            "ROM has non-trivial instruction content",
            f"{len(set(data))} distinct byte values",
        )
    return ok


def validate_bios(path: Path, rep: Report, do_hash: bool) -> bool:
    rep.section(f"BIOS / flash image: {path}")
    if not rep.check(path.is_file(), "file exists"):
        return False
    size = path.stat().st_size
    rep.info(f"size: {size} bytes ({size / 1024:.0f} KiB)")
    if do_hash:
        rep.info(f"sha256: {sha256_file(path)}")

    head = read_slice(path, 0, 64)
    tail = read_slice(path, max(0, size - 512), 512) if size >= 512 else b""
    rep.info(f"first 16 bytes: {head[:16].hex()}")
    rep.info(f"last 16 bytes:  {tail[-16:].hex() if len(tail) >= 16 else tail.hex()}")

    ok = rep.check(
        size % BIOS_GRANULARITY == 0,
        f"size is a multiple of {BIOS_GRANULARITY} (xbox.c load gate: size % 65536 == 0)",
        f"remainder {size % BIOS_GRANULARITY}",
    )
    ok &= rep.check(
        BIOS_MIN_SIZE <= size <= BIOS_MAX_SIZE,
        f"size is within 256 KiB..1 MiB ({BIOS_MIN_SIZE}..{BIOS_MAX_SIZE} bytes)",
        f"got {size}",
    )
    is_pow2 = size > 0 and (size & (size - 1)) == 0
    ok &= rep.check(
        is_pow2 and (FLASH_WINDOW_SIZE % size == 0),
        "size is a power of two that tiles the 16 MiB flash window 0xFF000000..0xFFFFFFFF",
        f"copies={FLASH_WINDOW_SIZE // size if size else 0}",
    )
    rep.info(
        f"xemu mapping: BIOS mirrored at 0x{BIOS_LOAD_ADDR:08X}..0xFFFFFFFF "
        f"({FLASH_WINDOW_SIZE // size if size else 0} copies of {size} bytes); "
        f"MCPX (512 B) overlays 0x{MCPX_OVERLAY_ADDR:08X}..0xFFFFFFFF"
    )
    if tail:
        rep.check(
            not is_all_same_byte(tail, 0xFF) and not is_all_same_byte(tail, 0x00),
            "top-of-flash 512 bytes are not erased/blank",
        )
    ok &= rep.check(
        len(set(head)) > 8,
        "image is not blank",
        f"{len(set(head))} distinct byte values in first 64 bytes",
    )
    return ok


def parse_qcow2_header(path: Path) -> dict:
    with path.open("rb") as f:
        hdr = f.read(112)
    if len(hdr) < 104:
        raise ValueError(f"file too small for a qcow2 header ({len(hdr)} bytes)")
    # struct QCowHeader (QEMU block/qcow2.h): 104 bytes for v3 (96 for v2)
    fields = struct.unpack_from(">IIQIIQIIQQIIQQQQII", hdr, 0)
    names = [
        "magic", "version", "backing_file_offset", "backing_file_size",
        "cluster_bits", "size", "crypt_method", "l1_size", "l1_table_offset",
        "refcount_table_offset", "refcount_table_clusters", "nb_snapshots",
        "snapshots_offset", "incompatible_features", "compatible_features",
        "autoclear_features", "refcount_order", "header_length",
    ]
    info = dict(zip(names, fields))
    info["magic_hex"] = f"{info['magic']:08x}"
    # Optional field: present only when the header is longer than 104 bytes.
    info["compression_type"] = (
        hdr[104] if info["version"] >= 3 and info["header_length"] > 104 and len(hdr) > 104 else None
    )
    return info


def validate_hdd(path: Path, rep: Report, do_hash: bool, run_qemu_img: bool) -> bool:
    rep.section(f"HDD image: {path}")
    if not rep.check(path.is_file(), "file exists"):
        return False
    size = path.stat().st_size
    rep.info(f"file size: {size} bytes")
    if do_hash:
        rep.info(f"sha256: {sha256_file(path)}")

    try:
        hdr = parse_qcow2_header(path)
    except ValueError as e:
        return rep.check(False, "qcow2 header parses", str(e))

    rep.info(
        "qcow2 header: "
        f"magic={hdr['magic_hex']} version={hdr['version']} "
        f"cluster_bits={hdr['cluster_bits']} virtual_size={hdr['size']} "
        f"crypt_method={hdr['crypt_method']} l1_size={hdr['l1_size']} "
        f"backing_file_offset={hdr['backing_file_offset']} "
        f"backing_file_size={hdr['backing_file_size']} "
        f"incompatible_features=0x{hdr['incompatible_features']:x} "
        f"refcount_order={hdr['refcount_order']} header_length={hdr['header_length']}"
    )
    ok = rep.check(hdr["magic"] == 0x514649FB, "qcow2 magic is 'QFI\\xfb'")
    ok &= rep.check(hdr["version"] in (2, 3), "qcow2 version is 2 or 3", f"got {hdr['version']}")
    ok &= rep.check(
        hdr["backing_file_offset"] == 0 and hdr["backing_file_size"] == 0,
        "image is self-contained (no backing file)",
    )
    cluster_bits = hdr["cluster_bits"]
    ok &= rep.check(9 <= cluster_bits <= 21, "cluster_bits in 9..21", f"got {cluster_bits}")
    ok &= rep.check(
        hdr["size"] == 8 * 1024**3,
        "virtual size is 8 GiB (8589934592 bytes) as expected for xemu's HDD",
        f"got {hdr['size']}",
    )
    ok &= rep.check(hdr["crypt_method"] == 0, "unencrypted (crypt_method == 0)")
    if hdr.get("compression_type") is not None:
        rep.info(f"compression_type: {hdr['compression_type']} (0=zlib)")
        ok &= rep.check(hdr["compression_type"] == 0, "compression type zlib")

    qemu_img = shutil.which("qemu-img") if run_qemu_img else None
    if run_qemu_img and not qemu_img:
        rep.warn("qemu-img not found; skipped qemu-img info/check cross-check")
    elif qemu_img:
        rep.info(f"qemu-img: {qemu_img}")
        try:
            out = subprocess.run(
                [qemu_img, "info", "--output=json", str(path)],
                capture_output=True, text=True, timeout=60,
            )
            if out.returncode == 0:
                info = json.loads(out.stdout)
                rep.info(
                    "qemu-img info: "
                    f"format={info.get('format')} virtual-size={info.get('virtual-size')} "
                    f"cluster-size={info.get('cluster-size')} actual-size={info.get('actual-size')} "
                    f"dirty-flag={info.get('dirty-flag')} backing-filename={info.get('backing-filename')}"
                )
                ok &= rep.check(info.get("format") == "qcow2", "qemu-img recognizes format qcow2")
                ok &= rep.check(
                    info.get("virtual-size") == 8 * 1024**3,
                    "qemu-img virtual-size is 8 GiB",
                )
                ok &= rep.check(
                    not info.get("backing-filename"),
                    "qemu-img reports no backing filename",
                )
            else:
                rep.warn(f"qemu-img info failed rc={out.returncode}: {out.stderr.strip()}")
        except Exception as e:  # noqa: BLE001
            rep.warn(f"qemu-img info could not be run: {e}")

        try:
            chk = subprocess.run(
                [qemu_img, "check", str(path)],
                capture_output=True, text=True, timeout=300,
            )
            summary = " | ".join(
                line.strip() for line in (chk.stdout + "\n" + chk.stderr).splitlines()
                if line.strip() and not line.startswith("  ")
            )
            rep.info(f"qemu-img check rc={chk.returncode}: {chk.stdout.strip()}")
            if chk.stderr.strip():
                rep.info(f"qemu-img check stderr: {chk.stderr.strip()}")
            ok &= rep.check(
                chk.returncode == 0 and "No errors were found" in chk.stdout,
                "qemu-img check reports no errors",
                summary[:160],
            )
        except Exception as e:  # noqa: BLE001
            rep.warn(f"qemu-img check could not be run: {e}")
    return ok


def parse_xdvdfs_root(path: Path, sector: int, size: int) -> list[dict]:
    """In-order walk of the directory's on-disk binary tree.

    Each node is: u16 left, u16 right (child offsets in dwords from the start of
    the table; 0 or 0xFFFF = none), u32 sector, u32 size, u8 attr, u8 name_len,
    name.
    """
    data = read_slice(path, sector * SECTOR_SIZE, size)
    entries: list[dict] = []
    seen: set[int] = set()

    def walk(off: int) -> None:
        if off in seen:
            raise ValueError(f"directory tree cycle at offset {off}")
        seen.add(off)
        if off + 14 > len(data):
            raise ValueError(f"directory node at {off} outside table of {len(data)} bytes")
        left, right, sec, fsize, attr, nlen = struct.unpack_from("<HHIIBB", data, off)
        if off + 14 + nlen > len(data):
            raise ValueError(f"name of node at {off} overruns directory table")
        if left not in (0, 0xFFFF):
            walk(left * 4)
        name = data[off + 14:off + 14 + nlen].decode("ascii", "replace")
        entries.append({"name": name, "sector": sec, "size": fsize, "attr": attr})
        if right not in (0, 0xFFFF):
            walk(right * 4)

    walk(0)
    return entries


def read_xbe_title_id(path: Path, sector: int) -> tuple[bytes, int | None]:
    head = read_slice(path, sector * SECTOR_SIZE, 0x1000)
    magic = head[:4]
    title_id = None
    if magic == b"XBEH" and len(head) >= 0x120:
        base = struct.unpack_from("<I", head, 0x104)[0]
        cert = struct.unpack_from("<I", head, 0x118)[0]
        cert_off = cert - base
        if 0 <= cert_off + 0x10 <= len(head):
            title_id = struct.unpack_from("<I", head, cert_off + 0x08)[0]
    return magic, title_id


def validate_xiso(path: Path, rep: Report, do_hash: bool) -> bool:
    rep.section(f"XISO image: {path}")
    if not rep.check(path.is_file(), "file exists"):
        return False
    size = path.stat().st_size
    rep.info(f"size: {size} bytes ({size // SECTOR_SIZE} sectors of {SECTOR_SIZE} bytes)")
    if do_hash:
        rep.info(f"sha256: {sha256_file(path)}")

    ok = rep.check(size > 0 and size % SECTOR_SIZE == 0, "size is a whole number of 2048-byte sectors")
    if size < (XDVDFS_VD_SECTOR + 1) * SECTOR_SIZE:
        return rep.check(False, "file large enough to contain XDVDFS volume descriptor")

    vd = read_slice(path, XDVDFS_VD_SECTOR * SECTOR_SIZE, 64)
    magic = vd[:20]
    root_sector, root_size = struct.unpack_from("<II", vd, 20)
    rep.info(f"volume descriptor at sector {XDVDFS_VD_SECTOR} (offset 0x{XDVDFS_VD_SECTOR * SECTOR_SIZE:x})")
    rep.info(f"magic: {magic!r}")
    rep.info(f"root directory: sector {root_sector}, size {root_size} bytes")
    ok &= rep.check(magic == XDVDFS_MAGIC, "XDVDFS magic 'MICROSOFT*XBOX*MEDIA' at sector 32")
    ok &= rep.check(
        root_size > 0 and root_sector > 0 and (root_sector + (root_size + SECTOR_SIZE - 1) // SECTOR_SIZE) * SECTOR_SIZE <= size,
        "root directory lies inside the image",
    )
    if not ok:
        return False

    try:
        entries = parse_xdvdfs_root(path, root_sector, root_size)
    except Exception as e:  # noqa: BLE001
        return rep.check(False, "root directory parses", str(e))

    names = [e["name"] for e in entries]
    rep.info(f"root entries ({len(entries)}): {', '.join(names)}")
    ok &= rep.check(len(entries) > 0, "root directory is non-empty")
    ok &= rep.check(
        len(entries) == 8, "root lists the 8 entries recorded in verified-facts.md", f"got {len(entries)}"
    )

    by_name = {e["name"]: e for e in entries}
    for required in ("default.xbe", "Forza.xbe"):
        entry = by_name.get(required)
        if not rep.check(entry is not None, f"root contains {required}"):
            ok = False
            continue
        if entry is None:
            continue
        if entry["size"] <= 0 or (entry["sector"] + 1) * SECTOR_SIZE > size:
            rep.check(False, f"{required} extent lies inside image")
            ok = False
            continue
        xbe_magic, title_id = read_xbe_title_id(path, entry["sector"])
        tid = f"{title_id:08X}" if title_id is not None else "n/a"
        rep.info(
            f"{required}: sector {entry['sector']} size {entry['size']} attr 0x{entry['attr']:02x} "
            f"magic {xbe_magic!r} title_id {tid}"
        )
        ok &= rep.check(xbe_magic == b"XBEH", f"{required} starts with XBE magic 'XBEH'")
        ok &= rep.check(title_id is not None, f"{required} certificate parsed (title id {tid})")
    return ok


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--mcpx", type=Path, default=Path(os.environ.get("XBOX_MCPX", DEFAULT_MCPX)))
    ap.add_argument("--bios", type=Path, default=Path(os.environ.get("XBOX_BIOS", DEFAULT_BIOS)))
    ap.add_argument("--hdd", type=Path, default=Path(os.environ.get("XBOX_HDD", DEFAULT_HDD)))
    ap.add_argument("--xiso", type=Path, default=Path(os.environ.get("XBOX_XISO", DEFAULT_XISO)))
    ap.add_argument("--no-hashes", action="store_true", help="skip SHA-256 (fast mode)")
    ap.add_argument("--no-qemu-img", action="store_true", help="skip qemu-img cross-checks")
    args = ap.parse_args()

    rep = Report()
    print("xbox-emu asset validation")
    print(f"date: {__import__('datetime').datetime.now().astimezone().isoformat(timespec='seconds')}")
    print(f"host: {os.uname().sysname} {os.uname().machine}")
    print(f"xemu requirements source: hw/xbox/xbox.c @ aebf21894f2b7260e736827943f7e1d8d9b041bd")
    do_hash = not args.no_hashes

    results = {
        "mcpx": validate_mcpx(args.mcpx, rep, do_hash),
        "bios": validate_bios(args.bios, rep, do_hash),
        "hdd": validate_hdd(args.hdd, rep, do_hash, not args.no_qemu_img),
        "xiso": validate_xiso(args.xiso, rep, do_hash),
    }

    rep.section("Summary")
    for name, ok in results.items():
        rep.info(f"{name}: {'PASS' if ok else 'FAIL'}")
    rep.info(f"failures: {rep.failures}, warnings: {rep.warnings}")
    all_ok = all(results.values()) and rep.failures == 0
    print(f"RESULT: {'PASS' if all_ok else 'FAIL'}")
    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
