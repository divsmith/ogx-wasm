#!/usr/bin/env python3
"""Make a local XISO copy whose default.xbe entry points at Forza.xbe.

The retail disc boots the CDX launcher, which needs controller input before it
starts the game. For unattended reference captures this rewrites the sector and
size of the root `default.xbe` directory entry in a copy-on-write clone. The
result is game data: it is written only under artifacts/ (gitignored). The
source image is opened read-only.
"""
import struct
import subprocess
import sys
from pathlib import Path

from validate_assets import DEFAULT_XISO, SECTOR_SIZE, XDVDFS_VD_SECTOR, parse_xdvdfs_root

ROOT = Path(__file__).resolve().parents[2]


def main() -> None:
    src = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_XISO
    dst = ROOT / "artifacts/xemu/forza-direct/forza-direct.xiso.iso"
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.unlink(missing_ok=True)
    subprocess.run(["cp", "-c", str(src), str(dst)], check=True)
    dst.chmod(0o600)
    with dst.open("r+b") as f:
        f.seek(XDVDFS_VD_SECTOR * SECTOR_SIZE + 20)
        root_sector, root_size = struct.unpack("<II", f.read(8))
        entries = {e["name"]: e for e in parse_xdvdfs_root(dst, root_sector, root_size)}
        old, new = entries["default.xbe"], entries["Forza.xbe"]
        f.seek(root_sector * SECTOR_SIZE)
        table = f.read(root_size)
        pattern = struct.pack("<II", old["sector"], old["size"])
        if table.count(pattern) != 1:
            sys.exit("default.xbe entry is not unique in the root table")
        f.seek(root_sector * SECTOR_SIZE + table.index(pattern))
        f.write(struct.pack("<II", new["sector"], new["size"]))
    dst.chmod(0o400)
    print(dst)


if __name__ == "__main__":
    main()
