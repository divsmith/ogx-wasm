#!/usr/bin/env python3
"""Run one isolated xemu instance, capture screenshots/serial/log, then quit it.

Nothing outside --run-dir is written by design: BIOS, MCPX and HDD are copied
into the run directory, xemu gets its own config file and EEPROM there, the
shader cache is disabled, and the DVD image is opened from a read-only medium.
The only process that is stopped is the one this script started.

Screenshots come from QMP `screendump` (guest framebuffer) and, with
--window-capture, from macOS `screencapture` of the xemu window (needs Screen
Recording permission).

Example:
  run_xemu.py --run-dir artifacts/xemu/forza --shots-dir reference/forza \
      --dvd "/path/to/game.xiso.iso" --at 10,20,30
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FILES = ROOT / "Xbox-Emulator-Files"
DEFAULT_XEMU = "/Applications/xemu.app/Contents/MacOS/xemu"


class Qmp:
    def __init__(self, path: str, proc: subprocess.Popen) -> None:
        deadline = time.time() + 60
        self.sock = socket.socket(socket.AF_UNIX)
        while True:
            try:
                self.sock.connect(path)
                break
            except OSError:
                if proc.poll() is not None or time.time() > deadline:
                    raise RuntimeError("xemu exited or QMP socket never appeared")
                time.sleep(0.2)
        self.sock.settimeout(60)
        self.f = self.sock.makefile("rwb")
        self.f.readline()  # greeting
        self.cmd("qmp_capabilities")

    def cmd(self, execute: str, **arguments) -> dict:
        msg = {"execute": execute}
        if arguments:
            msg["arguments"] = arguments
        self.f.write(json.dumps(msg).encode() + b"\n")
        self.f.flush()
        while True:
            line = self.f.readline()
            if not line:
                raise RuntimeError("QMP connection closed")
            reply = json.loads(line)
            if "return" in reply or "error" in reply:
                return reply


def window_id(pid: int) -> int | None:
    code = (
        'import CoreGraphics\n'
        'let l = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]\n'
        f'for w in l where (w["kCGWindowOwnerPID"] as! Int) == {pid} && (w["kCGWindowLayer"] as! Int) == 0 '
        '{ print(w["kCGWindowNumber"] as! Int); break }\n'
    )
    out = subprocess.run(["swift", "-"], input=code, capture_output=True, text=True, timeout=120)
    return int(out.stdout.split()[0]) if out.stdout.strip() else None


def clone(src: Path, dst: Path) -> None:
    """Copy-on-write copy on APFS, plain copy otherwise; result is writable."""
    if dst.exists():
        dst.unlink()
    if subprocess.run(["cp", "-c", str(src), str(dst)], capture_output=True).returncode:
        shutil.copyfile(src, dst)
    dst.chmod(0o600)


def toml_str(value: str) -> str:
    if "'" in value:
        raise ValueError(f"path contains a quote: {value}")
    return f"'{value}'"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--xemu", default=os.environ.get("XEMU_BIN", DEFAULT_XEMU))
    ap.add_argument("--run-dir", type=Path, required=True)
    ap.add_argument("--shots-dir", type=Path, help="default: <run-dir>/shots")
    ap.add_argument("--dvd", type=Path, help="XISO to insert (never written)")
    ap.add_argument("--at", default="10,20,30", help="capture times, seconds after start")
    ap.add_argument("--window-capture", action="store_true")
    args = ap.parse_args()

    run = args.run_dir.resolve()
    shots = (args.shots_dir or run / "shots").resolve()
    run.mkdir(parents=True, exist_ok=True)
    shots.mkdir(parents=True, exist_ok=True)

    clone(FILES / "mcpx/mcpx_1.0.bin", run / "mcpx.bin")
    clone(FILES / "bios/Complex_4627.bin", run / "bios.bin")
    clone(FILES / "hdd/xbox_hdd.qcow2", run / "hdd.qcow2")

    files = {
        "bootrom_path": run / "mcpx.bin",
        "flashrom_path": run / "bios.bin",
        "hdd_path": run / "hdd.qcow2",
        "eeprom_path": run / "eeprom.bin",
    }
    if args.dvd:
        files["dvd_path"] = args.dvd.resolve()
    config = run / "xemu.toml"
    config.write_text(
        "[general]\nshow_welcome = false\n"
        f"screenshot_dir = {toml_str(str(shots))}\n"
        "[general.updates]\ncheck = false\n"
        "[perf]\ncache_shaders = false\n"
        # A controller in port 1 so titles do not stop at "reconnect controller".
        "[input.bindings]\nport1_driver = 'usb-xbox-gamepad'\nport1 = 'keyboard'\n"
        "[sys.files]\n" + "".join(f"{k} = {toml_str(str(v))}\n" for k, v in files.items())
    )

    # AF_UNIX paths are limited to ~100 bytes, so the socket lives in a temp dir.
    sockdir = tempfile.mkdtemp(prefix="xq")
    sockpath = os.path.join(sockdir, "qmp")
    serial = run / "serial.txt"
    cmd = [
        args.xemu, "-config_path", str(config),
        "-qmp", f"unix:{sockpath},server=on,wait=off",
        "-device", "lpc47m157", "-serial", f"file:{serial}",
    ]
    print("command:", " ".join(cmd))
    started = time.time()
    with (run / "xemu-output.txt").open("wb") as out:
        proc = subprocess.Popen(cmd, stdout=out, stderr=subprocess.STDOUT)
        try:
            qmp = Qmp(sockpath, proc)
            print(f"pid {proc.pid}")
            win = None
            for at in [float(x) for x in args.at.split(",") if x]:
                time.sleep(max(0.0, started + at - time.time()))
                if proc.poll() is not None:
                    print(f"xemu exited early rc={proc.returncode}")
                    break
                stem = shots / f"t{int(at):04d}"
                reply = qmp.cmd("screendump", filename=f"{stem}-guest.png", format="png")
                print(f"t={at:g}s screendump: {reply.get('error', {}).get('desc', 'ok')}")
                if args.window_capture:
                    win = win or window_id(proc.pid)
                    if win is None:
                        print(f"t={at:g}s window capture: no on-screen window found")
                    else:
                        r = subprocess.run(
                            ["screencapture", "-x", "-o", f"-l{win}", f"{stem}-window.png"],
                            capture_output=True, text=True, timeout=30,
                        )
                        print(f"t={at:g}s window capture rc={r.returncode} {r.stderr.strip()}")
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
    size = serial.stat().st_size if serial.exists() else 0
    print(f"xemu rc={proc.returncode}; serial log {serial} ({size} bytes)")
    return 0 if proc.returncode == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
