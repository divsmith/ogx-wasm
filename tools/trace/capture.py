#!/usr/bin/env python3
"""Capture xemu's port I/O + MMIO log from CPU reset (needs tools/trace/build.sh).

  python3 tools/trace/capture.py --run-dir artifacts/trace/run1

Writes <run-dir>/raw.log ("<op> <addr> <size> <value> <linear pc>"). No disc unless
--dvd is given; no Super-I/O (xemu's default machine). Asset isolation is that of
tools/oracles/run_xemu.py: copies only, and only the started process is stopped.
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tools/oracles"))
from run_xemu import FILES, Qmp, clone, toml_str  # noqa: E402


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--xemu", default=str(
        ROOT / "artifacts/trace/xemu-src/dist/xemu.app/Contents/MacOS/xemu"))
    ap.add_argument("--run-dir", type=Path, required=True)
    ap.add_argument("--seconds", type=float, default=4.0)
    ap.add_argument("--limit", type=int, default=3_000_000, help="max raw lines")
    ap.add_argument("--eeprom", type=Path, help="start from this EEPROM image")
    ap.add_argument("--dvd", type=Path, help="XISO to insert (never written)")
    ap.add_argument("--gamepad", action="store_true", help="keyboard gamepad in port 1")
    ap.add_argument("--ops-trace", action="store_true",
                    help="also write QEMU memory_region_ops_* events to <run-dir>/ops.log")
    args = ap.parse_args()

    run = args.run_dir.resolve()
    run.mkdir(parents=True, exist_ok=True)
    clone(FILES / "mcpx/mcpx_1.0.bin", run / "mcpx.bin")
    clone(FILES / "bios/Complex_4627.bin", run / "bios.bin")
    clone(FILES / "hdd/xbox_hdd.qcow2", run / "hdd.qcow2")
    eeprom = run / "eeprom.bin"
    eeprom.unlink(missing_ok=True)
    if args.eeprom:
        clone(args.eeprom.resolve(), eeprom)

    files = {"bootrom_path": run / "mcpx.bin", "flashrom_path": run / "bios.bin",
             "hdd_path": run / "hdd.qcow2", "eeprom_path": eeprom}
    if args.dvd:
        files["dvd_path"] = args.dvd.resolve()
    pad = ("[input.bindings]\nport1_driver = 'usb-xbox-gamepad'\nport1 = 'keyboard'\n"
           if args.gamepad else "")
    config = run / "xemu.toml"
    config.write_text(
        "[general]\nshow_welcome = false\n"
        "[general.updates]\ncheck = false\n"
        "[perf]\ncache_shaders = false\n" + pad +
        "[sys.files]\n" + "".join(f"{k} = {toml_str(str(v))}\n" for k, v in files.items()))

    sockdir = tempfile.mkdtemp(prefix="xt")
    sockpath = os.path.join(sockdir, "qmp")
    cmd = [args.xemu, "-config_path", str(config),
           "-qmp", f"unix:{sockpath},server=on,wait=off"]
    if args.ops_trace:
        cmd += ["-trace", "memory_region_ops_*", "-D", str(run / "ops.log")]
    env = dict(os.environ, XTRACE_FILE=str(run / "raw.log"), XTRACE_LIMIT=str(args.limit))
    print("command:", " ".join(cmd))
    with (run / "xemu-output.txt").open("wb") as out:
        proc = subprocess.Popen(cmd, stdout=out, stderr=subprocess.STDOUT, env=env)
        try:
            qmp = Qmp(sockpath, proc)
            print(f"pid {proc.pid}")
            time.sleep(args.seconds)
            if proc.poll() is None:
                qmp.cmd("quit")
        finally:
            try:
                proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                proc.terminate()
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
            shutil.rmtree(sockdir, ignore_errors=True)
    raw = run / "raw.log"
    print(f"xemu rc={proc.returncode}; {raw} ({raw.stat().st_size if raw.exists() else 0} bytes)")
    return 0 if proc.returncode == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
