# Xbox hardware inventory (Appendix C, item 1)

Date: 2026-12-29. Source tree: xemu `aebf21894f` (`/Users/parker/code/xbox-emu-ref/xemu`); paths
below are relative to it, `file:line`. Public sources are cited by URL.

Confidence tags:

- **[S]** read in xemu source. This is what xemu models, not proof of what the console does.
- **[L]** observed live: xemu 0.8.141 (release commit `9896f073`, *not* the pinned source commit)
  booted with the supplied MCPX 1.0 and Complex 4627 ROMs, no disc, dashboard running; read via the
  QEMU monitor (`info pci/pic/qtree/mtree/registers/usb`, port I/O to `0xCF8/0xCFC`).
- **[P]** stated by a public source.
- **[I]** inferred.

Nothing here quotes or disassembles the user's ROM files.

## 1. Platform summary

| Item | Value | Basis |
|---|---|---|
| CPU | 1 × Pentium III (Coppermine-class), 733.33 MHz | [S] `hw/xbox/xbox.c:452,457`; `hw/i386/x86-cpu.c:35-39` |
| RAM | 64 MiB unified (CPU and GPU). 128 MiB optional (debug/Chihiro) | [S] `system/vl.c` `mem_limit`, `config_spec.yml:354-357`; [P] https://xboxdevwiki.net/Memory |
| Northbridge/GPU | NV2A | [S] |
| Southbridge | MCPX (nForce-like): LPC, SMBus, IDE, 2×OHCI, NIC, APU, AC97 | [S] `hw/xbox/xbox_pci.c`, `xbox.c` |
| Not present in the xbox machine | i8042, A20 gate / port 0x92, VGA BIOS, ACPI tables, IOAPIC in use | [S] `xbox.c:194-345` (none created), [L] I/O map |

## 2. Device list

| Device | xemu source | Bus / address | Notes |
|---|---|---|---|
| Machine, flash, MCPX ROM overlay | `hw/xbox/xbox.c` | memory | §4 |
| Host bridge, LPC bridge, SMBus function, AGP bridge | `hw/xbox/xbox_pci.c` | PCI | |
| Memory controller stub | QEMU `pci-testdev` (`xbox.c:340`) | 00:00.3 | placeholder only |
| PIC 2×8259 + ELCR | `hw/intc/i8259.c` (`xbox.c:272`) | 0x20, 0xA0, 0x4D0/1 | Xbox change: IRR follows line when deasserted (`i8259.c:139,151`) |
| PIT 8254 | `hw/timer/i8254.c` (`xbox.c:285`) | 0x40–0x43 | **input clock 1.125 MHz**, not 1.193182 (`include/hw/timer/i8254.h:33-38`; xemu uses 1125001) |
| RTC/CMOS | `hw/rtc/mc146818rtc.c` (`xbox.c:279`) | 0x70–0x73, IRQ 8 | century at index 0x7F (`include/hw/rtc/mc146818rtc_regs.h:52`); CMOS 0x10–0x6F, 0x80–0xFF preset to alternating 0x55/0xAA (`mc146818rtc.c:999-1012`) |
| DMA 2×8237 | `hw/dma/i8257.c` (`xbox.c:288`) | 0x00–0x0F, 0x80–0x8F, 0xC0–0xDF | legacy; no user found |
| PC speaker | `isa-pcspk` (`xbox.c:290-292`) | 0x61 | |
| IDE (PIIX3 model, NVIDIA IDs) | `hw/ide/{piix,core,atapi}.c` | 00:09.0 | HDD = primary master, DVD = primary slave [I] from `index=0/1` (`system/vl.c:3069,3093`) |
| SMC (PIC16LC) | `hw/xbox/smbus_xbox_smc.c` | SMBus 0x10 | §7 |
| EEPROM 256 B | `hw/xbox/smbus_storage.c` | SMBus 0x54 | §8 |
| Temperature ADM1032 | `smbus_adm1032.c` | SMBus 0x4C | returns 50 for regs 0 and 1 (`smbus_adm1032.c:66-83`) |
| Video encoder, one of: Conexant CX25871 (default) / Focus FS454 / Xcalibur | `smbus_cx25871.c`, `smbus_fs454.c`, `smbus_xcalibur.c` | 0x45 / 0x6A / 0x70 | register files; Conexant field counter bumps each vblank (`smbus_cx25871.c:142-151`). With Xcalibur, no ADM1032 (`xbox.c:305-314`) |
| Super-I/O LPC47M157 (2×16550) | `hw/xbox/lpc47m157.c` | 0x2E/0x2F | **not instantiated by default**; needs `-device lpc47m157` (no other reference in the tree) |
| ACPI PM / GPIO | `hw/xbox/acpi_xbox.c` | LPC BAR0 | **PM timer 3.375 MHz** (`include/hw/acpi/acpi.h:54-58`), 32-bit (`hw/acpi/core.c`, XBOX branches) |
| OHCI ×2 | `hw/usb/hcd-ohci*.c` | 00:02.0, 00:03.0 | 4 root ports each (`xbox.c:316-323`) |
| USB hub(s), XID gamepad, XMU, XBLC | `hw/usb/dev-hub.c`, `hw/xbox/xid*.c`, usb-storage, `xblc.c` | USB | §9 |
| NIC (nForce) | `hw/xbox/mcpx/nvnet/nvnet.c` | 00:04.0 | |
| APU (VP, GP DSP, EP DSP) | `hw/xbox/mcpx/apu/*` | 00:05.0 | |
| AC97 codec interface | `hw/xbox/mcpx/aci.c` + `hw/audio/ac97.c` | 00:06.0 | |
| NV2A | `hw/xbox/nv2a/*` | 01:00.0 | |
| Chihiro | `hw/xbox/chihiro*.c` | — | arcade; out of scope |

## 3. PCI functions, BARs and interrupts

PCI config access: type-1 mechanism, ports 0xCF8/0xCFC (`xbox_pci.c:546-563`). All IDs have vendor
0x10DE except the stub. Subsystem IDs are 0 (`hw/pci/pci.c:338`).

**BAR addresses are not fixed by hardware models: xemu implements normal programmable BARs and the
guest (X-codes/2BL/kernel) writes them.** The bases below are what the guest programmed [L] and
match the retail values listed at https://xboxdevwiki.net/PCI [P].

| B:D.F | Device | ID / rev | xemu BARs (programmed base, size) | Additional BARs on hardware [P] | IRQ [L] |
|---|---|---|---|---|---|
| 00:00.0 | Host bridge | 02A5 / A1 | none | BAR0, 1 GiB memory aperture | — |
| 00:00.3 | DRAM controller | hw 02A6; xemu 1B36:0005 | stub, unmapped | | — |
| 00:01.0 | LPC/ISA bridge | 01B2 / B2 | BAR0 I/O 0x8000, 0x100 (ACPI) | | — |
| 00:01.1 | SMBus | 01B4 / B1 | BAR1 I/O 0xC000, 0x20 | BAR0 (16 B), BAR2 0xC200 (32 B); BAR1 is 16 B | 11 (routed, §5) |
| 00:02.0 | USB0 OHCI | 01C2 / B1 | BAR0 0xFED00000, 0x100 | size 0x1000 | 1 |
| 00:03.0 | USB1 OHCI | 01C2 / B1 | BAR0 0xFED08000, 0x100 | size 0x1000 | 9 |
| 00:04.0 | NIC | 01C3 / B1 | BAR0 0xFEF00000, 0x400; BAR1 I/O 0xE000, 8 | BAR1 16 B | 4 |
| 00:05.0 | APU | 01B0 / B1 | BAR0 0xFE800000, 0x80000 | | 5 |
| 00:06.0 | ACI (AC97) | 01B1 / B1 | BAR2 0xFEC00000, 0x1000 | BAR0 I/O 0xD000 (256), BAR1 I/O 0xD200 (128) | 6 |
| 00:08.0 | PCI-PCI bridge | 01B8 | **not modelled** | | — |
| 00:09.0 | IDE | 01BC / B1 | BAR4 I/O 0xFF60, 16 (bus master) | | 14 (legacy), 15 secondary |
| 00:1E.0 | AGP bridge | 01B7 / A1 | windows: mem 0xFD000000–0xFE7FFFFF, prefetch 0xF0000000–0xF3FFFFFF | | — |
| 01:00.0 | NV2A | 02A0 / A1, class VGA | BAR0 0xFD000000, 16 MiB; BAR1 0xF0000000, = RAM size | BAR1 128 MiB; BAR2 512 KiB | 3 |

Source: `xbox.c:294-340`, `xbox_pci.c:183-233,275-302,440-528`, `hw/ide/piix.c:157-160,192-193`,
`hw/usb/hcd-ohci-pci.c:68,138-139`, `aci.c:42-95`, `apu/apu.c:390-407,583-586`,
`nvnet/nvnet.c:35-36,906-916,1061-1064`, `nv2a/nv2a.c:225-227,358-371,606-609`,
`include/hw/pci/pci_ids.h:292-307`.

## 4. Memory map

| Physical range | Contents | Basis |
|---|---|---|
| 0x00000000 – 0x03FFFFFF | RAM (64 MiB) | [S] `xbox.c:182-189` |
| RAM top – 0xFFFFFFFF | PCI space ("pci-hole" alias) | [S] `xbox_pci.c:192-201` |
| 0xF0000000 – 0xF3FFFFFF | NV2A BAR1: alias of the same RAM (guest uses it as write-combined view [I]) | [L], `nv2a.c:221-227` |
| 0xFD000000 – 0xFDFFFFFF | NV2A registers | [L] |
| 0xFE800000 – 0xFE87FFFF | APU | [L] |
| 0xFEC00000 – 0xFEC00FFF | ACI | [L] |
| 0xFED00000 / 0xFED08000 | OHCI 0 / 1 | [L] |
| 0xFEF00000 – 0xFEF003FF | NIC | [L] |
| 0xFF000000 – 0xFFFFFFFF | Flash, mirrored with period = image size | [S] `xbox.c:109-124` |
| top `bios_size` bytes (overlay, priority 1) | writable RAM copy of the flash image with the 512-byte MCPX ROM over its last 512 bytes | [S] `xbox.c:126-173` |

### 4.1 Flash size handling (`xbox.c:64-106`)

- Default `bios_size` is 256 KiB. A file replaces it only if its size is > 0 **and a multiple of
  64 KiB**; then `bios_size` = file size. Otherwise xemu reads the first 256 KiB; if that read is
  short the flash is filled with 0xFF.
- The image is aliased from 0xFF000000 up to 4 GiB in `bios_size` steps.
- User files (sizes and hashes only): MCPX 512 B, MD5 `d49c52a4102f6df7bcf8d0617ac475ed`, the value
  https://xemu.app/docs/required-files/ gives for a good 1.0 dump. `Complex_4627.bin` 1,048,576 B,
  MD5 `ec00e31e746de2473acfe7903c5a4cb7`; it is **four identical 256 KiB copies** (by SHA-256 of the
  quarters). So the mirror period is 1 MiB (flash aliases seen in `info mtree` [L]) and the overlay region
  is 0xFFF00000–0xFFFFFFFF [I from `xbox.c:165-171`].

### 4.2 MCPX overlay and disable

- MCPX file must be exactly 512 bytes (`xbox.c:150-156`; `system/vl.c` also rejects it).
- The overlay is writable on purpose: retail 1.1+ kernels write to a ROM address and read it back,
  relying on cache behaviour (`xbox.c:126-142`). After disable, such writes are not visible.
- Disable: config write to **00:01.0 register 0x80 with bit 1 set** (`xbox_pci.c:355-364`); xemu
  matches `addr == 0x80` exactly. The whole overlay is switched off, exposing the pristine flash
  alias. Re-enabled on reset (`xbox_pci.c:342-353`). Observed value after boot: 0x00000802 [L].

### 4.3 Guest virtual layout

- [P] https://xboxdevwiki.net/Boot_Process: 2BL builds a page directory at physical 0x0000F000:
  first 256 MiB identity mapped with 4 MiB pages at both 0 and 0x80000000; the directory itself
  visible at 0xC0000000; flash at 0xFFC00000; NV2A at 0xFD000000 uncached.
- [L] kernel running: CR3 = 0x0000F000, CR4 = 0x610 (PSE, OSFXSR, OSXMMEXCPT), CR0 = 0x8001003B,
  EIP in 0x8001xxxx. The kernel image base is 0x80010000 [P, same page].

## 5. Interrupts

### 5.1 Routing

`xbox_pci.c:81-161`. Three routing registers in the LPC bridge (00:01.0), all **guest-programmed**:

| Reg | Meaning | Value after kernel boot [L] |
|---|---|---|
| 0x64 | ACPI: byte 0 = SCI IRQ, byte 1 = SMBus IRQ | 0x00000B0C → SCI 12, SMBus 11 |
| 0x68 | PIRQA–D, one byte each | 0x00030000 → PIRQC = 3 |
| 0x6C | internal devices, one nibble each | 0x0E065491 |

Nibble index by slot (`xbox_pci.c:120-127`): slot 2→n0, 3→n1, 4→n2, 5→n3, 6→n4, 0→n5, 9→n6, 1→n7.
Slot 30 (AGP, so NV2A) → PIRQC (`:138`). A routing value of 0 or ≥16 drops the interrupt; an
unlisted slot asserts. The source comment says 0x68 reads 0x00031000; the observed value was
0x00030000. PIRQC = 3 either way.

### 5.2 IRQ map

| IRQ | Source | Trigger [L ELCR] | Vector [L] |
|---|---|---|---|
| 0 | PIT channel 0 | edge | 0x30 |
| 1 | USB0 (00:02.0) | edge | 0x31 |
| 2 | cascade | — | |
| 3 | NV2A | level | 0x33 |
| 4 | NIC (also the usual COM1 IRQ if a guest programs it) | edge | 0x34 |
| 5 | APU | level | 0x35 |
| 6 | ACI | level | 0x36 |
| 8 | RTC | edge | 0x38 |
| 9 | USB1 (00:03.0) | edge | 0x39 |
| 11 | SMBus | level | 0x3B |
| 12 | ACPI SCI (SMC events: power, eject, tray) | level | 0x3C |
| 14 | IDE primary (HDD and DVD) | edge | 0x3E |
| 15 | IDE secondary (unused) | edge | 0x3F |

Master PIC base 0x30, slave 0x38; master ELCR 0x68, slave 0x18; IMRs at the dashboard snapshot 0x92
and 0xA6. Cross-checks: IRQ 1,3,4,5,6,9,14 match the table in Cxbx-Reloaded
(https://github.com/Cxbx-Reloaded/Cxbx-Reloaded/blob/master/src/core/kernel/exports/EmuKrnlHal.cpp)
and nxdk (`lib/pbkit/pbkit.c:46`, `lib/hal/audio.c:35`, `lib/net/nvnetdrv/nvnetdrv.c:436`,
`lib/usb/libusbohci_xbox/usbh_config_xbox.h:18`). SCI/SMBus numbers come only from [L].

Device INTx lines go through `pci_irq_assert/deassert` and are level signals at the source
(e.g. `nv2a.c:26-62`, `apu/apu.c:26-43`).

## 6. I/O ports (as mapped after boot [L])

| Ports | Device |
|---|---|
| 0x00–0x0F, 0x81–0x8F (pages), 0xC0–0xDF | 8237 DMA |
| 0x20–0x21, 0xA0–0xA1 | PIC master, slave |
| 0x2E–0x2F | Super-I/O config (only with `lpc47m157`) |
| 0x40–0x43 | PIT |
| 0x61 | PC speaker / PIT gate |
| 0x70–0x73 | RTC index/data |
| 0x170–0x177, 0x376 | IDE secondary |
| 0x1F0–0x1F7, 0x3F6 | IDE primary |
| 0x3F8–0x3FF | COM1 (address chosen by the guest via Super-I/O; this mapping appeared at boot with `lpc47m157` attached) |
| 0x4D0, 0x4D1 | ELCR |
| 0xCF8–0xCFF | PCI config |
| 0x8000 + 0x00 / 0x04 / 0x08 | PM1 event / PM1 control / PM timer |
| 0x8000 + 0x20–0x23 | GPE0 |
| 0x8000 + 0xC0–0xD9 | GPIO: offset 0 bit 5 toggles on read (TV field pin); write of 5 to offset 0x16 = widescreen (`acpi_xbox.c:50-78`) |
| 0xC000–0xC01F | SMBus host |
| 0xD000, 0xD200 | ACI NAM/NABM on hardware; **not mapped by xemu** |
| 0xE000–0xE007 | NIC |
| 0xFF60–0xFF6F | IDE bus-master DMA |

### 6.1 SMBus host (AMD-756 model, `hw/xbox/amd_smbus.c`)

Offsets: 0x0 status, 0x2 control, 0x4 address (7-bit << 1 | read), 0x6/0x7 data0/1, 0x8 command,
0x9 block FIFO (32). Control bits 0–2 protocol (quick, byte, byte-data, word, process call, block),
bit 3 start, bit 4 interrupt enable, bit 5 abort. Status: 0x10 cycle done, 0x04 protocol error
(`amd_smbus.c:40-80,82-277`). Transactions complete instantly, inside the port write. Process call
is rejected. Software sometimes writes addresses in 8-bit form (SMC 0x20, EEPROM 0xA8, ADM1032
0x98, Conexant 0x8A, Focus 0xD4, Xcalibur 0xE0): https://xboxdevwiki.net/SMBus [P].

## 7. SMC (PIC16LC) registers and handshake

`smbus_xbox_smc.c:57-213`; register meanings also https://xboxdevwiki.net/PIC [P].

| Reg | Dir | Meaning | xemu behaviour |
|---|---|---|---|
| 0x01 | R/W | version string (3 chars, one per read); write resets index | default "P01" (`xbox.c` initfn) |
| 0x02 | W | 0x01 reset, 0x40 power cycle, 0x80 power off | reset/shutdown |
| 0x03 | R | tray: 0x10 open, 0x40 closed empty, 0x60 media present | from block backend (`:353-373`) |
| 0x04 | R | AV pack: 0 SCART, 1 HDTV, 2 VGA, 3 RFU, 4 S-Video, 6 composite, 7 none | default HDTV |
| 0x05/0x06 | W | fan mode / speed | ignored |
| 0x07/0x08 | W | LED mode / sequence | ignored |
| 0x09/0x0A | R | CPU / board temperature | returns 0 |
| 0x0C | W | tray eject/load | ignored |
| 0x0E/0x0F | W/R | error code write / read back | stored |
| 0x11 | R | interrupt reasons: 0x01 power, 0x02 tray closed, 0x04 tray opening, 0x08 AV plug, 0x10 AV unplug, 0x20 eject button, 0x40 closing | clear on read |
| 0x19, 0x1A | W | reset-on-eject, interrupt enable | ignored |
| 0x1B | R/W | scratch; bit 2 = short boot animation | stored |
| 0x1C–0x1F | R | boot challenge | fixed 0x52, 0x72, 0xEA, 0x46 |
| 0x20, 0x21 | W | challenge response | accepted, not checked |

Handshake [P] (Boot_Process, PIC pages): 2BL reads 0x1C–0x1F, powers off if all are zero, computes
a response and writes it to 0x20 then 0x21. Real hardware resets if no correct answer arrives within
about 250 ms; debug units return zeros. Event delivery: SMC → ACPI EXTSMI → SCI → guest reads 0x11
(`smbus_xbox_smc.c:328-348`).

## 8. EEPROM

256 bytes at SMBus 0x54. Offsets (`eeprom_generation.h:28-44`; https://xboxdevwiki.net/EEPROM [P]
agrees):

| Offset | Size | Field |
|---|---|---|
| 0x00 | 20 | HMAC-SHA1 of the encrypted section |
| 0x14 | 8 | confounder (encrypted) |
| 0x1C | 16 | HDD key (encrypted) |
| 0x2C | 4 | region (encrypted): 1 NA, 2 Japan, 4 EU/AU, 0x80000000 manufacturing |
| 0x30 | 4 | factory checksum over 0x34–0x5F |
| 0x34 | 12 | serial |
| 0x40 | 6 (+2) | MAC |
| 0x48 | 16 | online key |
| 0x58 | 4 (+4) | video standard |
| 0x60 | 4 | user checksum over 0x64–0xBF |
| 0x64 | 156 | user settings (time zone, language 0x90, video flags 0x94, audio 0x98, parental, network, DVD region 0xBC) |

Checksum: `~(high+low)` of a 32-bit sum with carry (`eeprom_generation.c:25-36`). Encryption: hash =
keyed double SHA-1 of the 0x1C plaintext bytes; RC4 key = same function over the hash; RC4 over
0x14–0x2F (`:38-91,123-129`). The key constants differ per kernel generation (debug, 1.0, 1.1–1.4,
1.6). xemu's auto-generation always uses the 1.0 set (`system/vl.c:2919`), region NA, NTSC-M
(`:97-99`). That a 4627 kernel accepts a 1.0-keyed EEPROM implies it tries several sets [I].

"Handshake" for EEPROM is just kernel SMBus reads of the 256 bytes, checksum and HMAC validation
[I]. `smbus-storage` supports byte-at-offset reads with auto-increment and persists writes
(`smbus_storage.c`).

## 9. USB topology and serial paths

### 9.1 USB

- xemu creates OHCI 00:03.0 before 00:02.0 (`xbox.c:316-323`). QEMU inserts new buses at the list
  head (`hw/core/bus.c:128`), so user devices without `bus=` attach to **00:02.0 (USB0)** [I].
- A 4-port hub sits on root port 1 (`system/vl.c:3102`). Players 1–4 map to hub ports 3, 4, 1, 2
  (`ui/xemu-input.c:261`). Each controller is a 3-port hub at `1.<p>` with the XID gamepad at `.1`
  and memory units at `.2`/`.3` (`ui/xemu-input.c:742,763,831,860`).
- Gamepad: Microsoft 045E:0202 (Duke) or 045E:0289 (S), interrupt endpoints, bInterval 4
  (`xid-gamepad.c:31-100`).

### 9.2 Serial / debug output

1. Super-I/O COM ports: guest writes 0x55 to 0x2E, selects logical device 4 (COM1) or 5 (COM2), sets
   base (regs 0x60/0x61), IRQ (0x70), activate (0x30), then 0xAA (`lpc47m157.c:30-44,97-206`). Only
   then does a 16550 appear. Needs `-device lpc47m157 -serial ...` in xemu.
2. SMC LED / error-code registers (0x07/0x08, 0x0E).
3. Kernel `DbgPrint` to serial is a **debug-kernel** feature
   (https://xboxdevwiki.net/Kernel_Debug [P]). In the [L] run (Complex 4627, `lpc47m157` and serial
   file attached, boot to dashboard) the serial file stayed **empty**.
4. For homebrew tests: write to the Super-I/O and UART directly from the test program [I].

## 10. CPU reset and boot flow

### 10.1 Reset state (`target/i386/cpu.c:8690-8730`)

CR0 = 0x60000010, EFLAGS = 2, CS selector 0xF000 base 0xFFFF0000 limit 0xFFFF, other segments base
0 limit 0xFFFF, EIP = 0xFFF0, EDX = CPUID signature, IDT/GDT limit 0xFFFF, A20 mask all ones. First
fetch is 0xFFFFFFF0, **inside the MCPX ROM**, not flash.

CPU identity: xemu `pentium3` with family 6, model 8, stepping 10 (signature 0x68A), feature set
`PENTIUM3_FEATURES` (`cpu.c:891-897,3580-3596`): FPU VME DE TSC MSR MCE CX8 MMX APIC PAE SEP MTRR
PGE MCA CMOV PAT PSE PSE36 FXSR SSE. CPUID leaf 1 EBX = 0; leaf 2 = 03020101/0/0/0C040841
(`cpu.c:7971-7979`). MSR 0x2A reads 0xC5040000 (`tcg/system/misc_helper.c:449-453`). TSC =
virtual_ns × 0.733333333.

### 10.2 Boot stages

**A. MCPX 1BL** — https://xboxdevwiki.net/MCPX_ROM, https://xboxdevwiki.net/Boot_Process, and
M. Steil, *17 Mistakes* (https://www.cs.oberlin.edu/~ctaylor/classes/341F2012/xbox.pdf) [P].

1. Reset at 0xFFFFFFF0 in real mode; load descriptors, enter 32-bit flat protected mode.
2. Run the **X-code interpreter** over a table in flash starting at 0xFF000080: memory peek/poke,
   PCI config read/write, port in/out, and/or, conditional jumps, end. This brings up the memory
   controller, so **RAM is not usable before it**. It masks reads to the low 256 MiB and blocks the
   exact write that would disable the MCPX ROM (address 0x80000880, bit 1).
3. Set MTRRs / enable caching.
4. MCPX 1.0 (the supplied ROM): RC4-decrypt 0x6000 bytes (2BL) from flash 0xFFFF9E00 to RAM
   0x90000, using a 16-byte key in the MCPX (S-box workspace 0x8F000); compare a magic dword
   (0x7854794A at 0x95FE4); jump to the address stored at 0x90000.
   MCPX 1.1: TEA-hash a cleartext FBL at 0xFFFFD400 instead and jump to it; the FBL verifies with
   RSA, derives the 2BL key and loads it (to 0x3FA000 per the wiki).
5. On failure: jump to the top of memory, disable the ROM and wrap EIP (on Intel CPUs this continues
   at 0; the "visor" behaviour).

**B. 2BL** [P, Boot_Process]

1. MTRRs; flat segments; ESP 0x00400000; copy itself from 0x90000 to 0x400000.
2. Build page tables at 0xF000, enable paging (CR0 PG, WP, NE), continue at 0x80400000.
3. Disable MCPX ROM (00:01.0 reg 0x80 = 2).
4. SMC challenge/response (§7).
5. Config writes: enable IDE/NIC (0x8000088C), LDT bus tuning (0x80000854, 0x64, 0x6C, 0x80),
   USB fix for MCPX revision ≥ 0xD1; RAM timing setup.
6. Copy kernel from flash, RC4-decrypt, LZX-decompress to 0x80010000, check MZ/PE, call the entry
   point with a command-line pointer and a pointer to the key array (EEPROM key at 0, certificate key
   at 16, kernel key at 32). Loops forever if the image is invalid.

A modified BIOS such as Complex 4627 may differ in any of these steps; none of B or C has been
traced on the supplied image.

**C. Kernel** [P, partial]

1. Cold-boot-only stages: parse arguments, GDT, TSS, microcode update; then IDT (shared with warm
   reboot through `HalReturnToFirmware`, which skips PCI setup, EEPROM decrypt, AV check and video
   init).
2. Hardware bring-up (order not documented): interrupt routing and BARs (§3, §5), PIC/PIT, EEPROM,
   SMC, AV pack and video mode, boot animation (kernel-drawn; skipped when SMC 0x1B bit 2 is set).
3. HDD checks then DVD checks, in the order of the error table below [P].
4. Launch `D:\default.xbe` if media is valid, else the dashboard from HDD [I].

**Observed state with dashboard running** [L]: GDT base 0x8003B298 limit 0x38; CS=0008, DS/ES/SS=0010
flat, FS=0020 (base 0x80035BDC), TR=0018; IDT base 0x80035E60 limit 0x200 (64 vectors).

What xemu does **not** need for this flow [I from absence]: no SMM, no A20 gate, no APIC use, no
legacy BIOS services.

## 11. Kernel error codes

https://xboxdevwiki.net/Fatal_Error [P]; shown on screen ("Please contact customer support" screen).
Listed here in the page's cold-boot check order where one is given.

| Code | Meaning |
|---|---|
| 07 | HDD never left busy after reset |
| 09 | HDD: set PIO mode failed, set DMA mode failed, or too small for cache partitions |
| 08 | HDD: ATA IDENTIFY failed (before or after unlock), or SET DEVICE PARAMETERS failed |
| 06 | Unable to unlock HDD |
| 10 | DVD never left busy after reset |
| 12 | DVD: set PIO or DMA mode failed |
| 11 | DVD: ATAPI IDENTIFY failed |
| 05 | HDD not locked (suppressed for some XBE flags, manufacturing region, XDK/Chihiro kernels) |
| 00 | no error (clears stored error) |
| 02 | EEPROM checksum failure |
| 04 | bad RAM |
| 13 | dashboard broken (launch reason main menu) |
| 14 | dashboard broken (launch reason error) |
| 16 | dashboard settings error (page marks citation needed) |
| 20 | dashboard failed to launch, DVD check had succeeded |
| 21 | error requested deliberately after reboot |
| 01, 03, 15, 17–19 | undocumented on the page |

Early failures before the screen works are signalled by LED patterns via the SMC; the public pages
consulted do not tabulate them.

## 12. DMA masters

Every one of these writes or reads guest RAM without the CPU. A translator must bump code-page
versions for the writes.

| Master | What it accesses | Source |
|---|---|---|
| IDE bus master (PIO transfers go through the CPU instead) | PRD tables, HDD/DVD data | `hw/ide/piix.c:38-106`, `hw/ide/core.c`, `hw/ide/atapi.c` |
| OHCI 0/1 | HCCA (0x100 B, written each 1 ms frame), ED/TD lists, buffers | `hw/usb/hcd-ohci.c:471-565` |
| NIC | descriptor rings, packet buffers | `nvnet.c:349,371,424,525` |
| APU voice processor | voice structures, notifiers, SGE lists, sample data | `apu/vp/vp.c:43-47,104-114,444-535,667-1076` |
| APU GP/EP DSP | scratch and FIFO memory via scatter-gather; direct `memcpy` into RAM | `apu/dsp/gp_ep.c:51-90` |
| APU front end | notify "magic write" | `apu/apu.c:84-91` |
| AC97 | buffer descriptor list, PCM in/out | `hw/audio/ac97.c:163,932,1016` |
| NV2A PFIFO/PGRAPH | pushbuffer, vertex/index data, textures, surface write-back, semaphores, notifiers, reports | `nv2a/pfifo.c:296`, `nv2a.c:64-94` (DMA objects in RAMIN; targets are RAM offsets), `pgraph/*` |
| NV2A scanout (PCRTC/PVIDEO/VGA) | read only | `nv2a.c:147-217` |

DMA masters see **physical** addresses. NV2A registers of note for bring-up: blocks listed with
offsets in `nv2a.c:117-144` (PMC 0x000000, PBUS 0x001000, PFIFO 0x002000, PRMA 0x007000, PVIDEO
0x008000, PTIMER 0x009000, PCOUNTER 0x00A000, PVPE 0x00B000, PTV 0x00D000, PRMFB 0x0A0000, PRMVIO
0x0C0000, PFB 0x100000, PSTRAPS 0x101000, PGRAPH 0x400000, PCRTC 0x600000, PRMCIO 0x601000,
PRAMDAC 0x680000, PRMDIO 0x681000, RAMIN 0x700000 (1 MiB, separate memory in xemu, `:230-236`),
USER 0x800000). PMC_BOOT_0 = 0x02A000A3 (`pmc.c:31-35`); PFB_CSTATUS = RAM size (`pfb.c:30-32`).
APU windows: VP +0x20000, GP +0x30000, EP +0x50000 (`apu.c:395-405`).

## 13. Corrections to the plan and verified-facts

| # | Document says | Finding |
|---|---|---|
| 1 | Plan §0/§5: real kernel performs region/media checks, "no bypass" | The supplied BIOS is **Complex 4627, a modified retail BIOS**. xemu documents that an unmodified retail BIOS will not boot games there because DRM-related functions are unimplemented, and that a modified or debug BIOS is needed (https://xemu.app/docs/required-files/). With this asset, checks are patched [I]; with a retail BIOS, XISO boot would need emulation xemu does not have. Needs a decision. |
| 2 | Appendix B: `0xFE80_0000 / 0xFED0_0000 … APU/ACI, OHCI, NIC — exact bases copied from xemu`; "MMIO bases … copied from `hw/xbox/xbox.c`" | ACI is 0xFEC00000, NIC 0xFEF00000. None of these bases is in `xbox.c`: they are PCI BARs written by the guest. Implement programmable BARs. |
| 3 | Appendix B: port list | SMBus is 0xC000, ACPI 0x8000, NIC 0xE000, IDE bus master 0xFF60 (all guest-assigned). |
| 4 | Plan §4.2: IRQ routing "copied verbatim" | Routing is guest-programmed (LPC 0x64/0x68/0x6C); port the mechanism, not a table. |
| 5 | Plan §4.2/§7: PIT, timing | PIT clock is **1.125 MHz** and ACPI PM timer **3.375 MHz** in xemu, not PC values. TSC 733,333,333 Hz. |
| 6 | Plan §4.2, §4.8, Phase 1 exit: kernel `DbgPrint`/nxdk output over serial | Retail-derived kernel printed nothing on serial [L]; Super-I/O is not even instantiated by default in xemu. Phase 1a/exit "serial output" needs a different signal (LED/SMC writes, I/O trace) or test programs that drive the UART themselves. |
| 7 | Plan §4.1/§5/Phase 1a: CPU resets "at the flash reset vector"; "1BL in real mode" | Reset vector is in the **MCPX ROM overlay**. 1BL leaves real mode almost immediately. |
| 8 | Verified-facts §2: "`bios_size = 256*1024` unless the supplied BIOS file is larger" | Any non-empty file whose size is a multiple of 64 KiB sets the size (also smaller than 256 KiB). Other sizes fall back to reading 256 KiB. Image is mirrored across the top 16 MiB. |
| 9 | Verified-facts §2: MCPX "mapped at the top of the flash" | It is a `bios_size`-wide **writable** RAM overlay at the top of 4 GiB with the 512 bytes at its end, removed by LPC config 0x80 bit 1. The writability is required by 1.1+ kernels. |
| 10 | Verified-facts §5: "256 KB–1 MB BIOS image" | xemu enforces no range (only the 64 KiB rule). The supplied 1 MiB file is 4 × 256 KiB identical. |
| 11 | xemu itself vs hardware (port deliberately) | Missing 00:00.3 real ID 02A6 and 00:08.0; OHCI BAR 256 B vs 4 KiB; NV2A BAR1 = RAM size vs 128 MiB; SMBus BAR 32 B vs 16 B; no ACI I/O BARs. These evidently suffice for the kernel and dashboard [L]. |
| 12 | Plan §4.2 table | Also needed: RTC (0x70, IRQ 8, pre-seeded CMOS), ELCR, 8237, the two i8259/acpi Xbox deviations in §2, and the fixed USB hub topology (§9.1). |

## 14. Open questions

1. Exact X-codes, 2BL and kernel behaviour of the supplied Complex 4627 image: not traced. An I/O +
   PCI-config trace from the source-built xemu would give the real register sequence.
2. Kernel initialisation order after entry (public documentation is incomplete).
3. Which BIOS, if any unmodified one, Phase 1+ must support; and MCPX 1.1 support (TEA path).
4. Whether the kernel depends on MSR writes, MTRR or microcode-update MSR behaviour beyond
   "accept and ignore" (the wiki mentions a microcode update).
5. Hardware behaviour of 00:00.3 and 00:08.0, and why IRQ 1/4/9 were masked at the [L] snapshot.
6. LED blink codes for pre-video failures.
7. ATA security (HDD unlock) and ATAPI command set: covered by `storage.md`, not here.

## 15. How the [L] data was produced

xemu 0.8.141 launched with a scratch config (`-config_path`), the supplied ROMs read-only, a qcow2
overlay on the HDD image (original not written), a freshly generated EEPROM, `-device lpc47m157
-serial file:...` and `-monitor tcp:127.0.0.1:...`; queried after 30 s, then terminated. The scratch
files are not committed.
