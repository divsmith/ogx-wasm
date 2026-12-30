# Storage, media and persistent settings (Appendix C, item 5)

Date: 2026-12-29. xemu references are to the pinned checkout `aebf218`
(`/Users/parker/code/xbox-emu-ref/xemu`), given as `file:line`.

**Evidence marks**

| Mark | Meaning |
|---|---|
| **V-src** | Verified by reading source (file:line). Says what that software does, not necessarily what hardware does. |
| **V-meas** | Verified by measurement on this machine (HDD image, Forza xiso, or an xemu trace). |
| **D** | Documented in a public source (URL), not independently checked here. |
| **I** | Inferred. |

## 0. Findings that affect the design

1. **The XMU "4096-byte sector" is a FATX unit, not a SCSI block size.** xemu exposes a
   memory unit as `usb-storage` with default 512-byte logical blocks, while the FATX
   superblock's `sectors_per_cluster = 4` means 4 × 4096 = 16 KiB clusters. See §5.
2. **The kernel asks the DVD drive for the Xbox security page (MODE SENSE 0x3E).** xemu
   does not implement it, returns an error, and the BIOS used here (`Complex_4627`, a
   modified retail BIOS) carries on. We inherit the same dependency: unmodified retail
   BIOSes need DVD authentication that neither xemu nor this plan implements. See §2.3.
3. **The kernel unlocks the HDD (`SECURITY UNLOCK`, 0xF2) right after IDENTIFY.** The ATA
   model must implement it and report word 128 correctly. See §2.2.
4. **Raw XGD support is an offset, `0x18300000`,** because after authentication the real
   drive presents the game partition at LBA 0. xemu itself only accepts extracted xiso.

## 1. Disc images: XDVDFS, xiso, raw XGD1

### 1.1 Volume descriptor (partition sector 32, 2048-byte sectors, little-endian)

| Offset | Size | Field |
|---|---|---|
| 0x000 | 20 | `MICROSOFT*XBOX*MEDIA` |
| 0x014 | 4 | root directory table sector (partition-relative) |
| 0x018 | 4 | root directory table size in bytes |
| 0x01C | 8 | FILETIME |
| 0x7EC | 20 | magic repeated |

- **D** https://xboxdevwiki.net/XDVDFS
- **V-meas** (Forza xiso): both magics present at sector 32; root at sector 264, 188 bytes.
- Some authoring tools write `XBOX_DVD_LAYOUT_TOOL_SIG` at sector 33 (**D**, same page).
  The Forza xiso does **not** have it (**V-meas**), so do not require it.
- The Forza xiso carries extract-xiso's `in!xiso` tag at byte 31337 (**V-meas**), so it is a
  rewritten filesystem: its file placement (and seek behaviour) is not the pressed disc's.

### 1.2 Directory entries

A directory table is a binary search tree. Each node:

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | left child offset, in 4-byte units from table start (0 = none) |
| 2 | 2 | right child offset, same units (0 = none) |
| 4 | 4 | start sector |
| 8 | 4 | size in bytes (for a directory, its table size) |
| 12 | 1 | attributes: 0x01 RO, 0x02 hidden, 0x04 system, 0x10 dir, 0x20 archive, 0x80 normal |
| 13 | 1 | name length |
| 14 | n | name; node padded to 4 bytes |

- **V-src** `/Users/parker/code/forza-explorer/extractor/fm1/xdvdfs.py` (`_ENTRY`,
  `_walk`, `_locate_volume`; it has already read this disc).
- Unused space is 0xFF. Entries do not straddle a sector; a `0xFFFF` in the left field at a
  traversal position marks padding, and reading resumes at the next sector. An empty
  directory may be a table of 0xFF or size 0. **V-src**
  https://github.com/XboxDev/extract-xiso (`extract-xiso.c`, directory traversal).
- Lookups are case-insensitive (**V-src** xdvdfs.py). The on-disc tree is ordered by
  case-insensitive name (**I**); walking the whole tree does not depend on that.

The emulator never needs to parse XDVDFS for the guest: the kernel does that. The drive
only serves 2048-byte sectors. The parser is for the shell (title names, icons) and tests.

### 1.3 Plain xiso vs raw XGD1

| Image | Game partition byte offset | Note |
|---|---|---|
| xiso | 0 | **V-meas** Forza |
| raw XGD1 ("redump") | `0x18300000` (387 MiB, sector 198144) | **D** https://xemu.app/docs/disc-images/ ; **V-src** `extract-xiso.c:449`, `xdvdfs.py` `_PARTITION_STARTS` |

extract-xiso also probes `0x0FD90000` (XGD2) and `0x02080000` (XGD3), which are Xbox 360
formats and irrelevant here (**V-src** `extract-xiso.c:447-448`). Detection: look for the
magic at `offset + 0x10000` for offset 0, then `0x18300000`; then add the offset to every
guest LBA and report `(image_size − offset) / 2048` as capacity (**I**; exact XGD1 game
partition length should be used instead of "rest of file" once confirmed, see open Q1).

### 1.4 Layers and layer break

- Original Xbox pressed discs are dual-layer XGD1 with a small DVD-video partition, then
  the game partition. The PFI "end sector of layer 0" is always PSN `0x2033AF`
  (**D** https://xboxdevwiki.net/Xbox_Game_Disc).
- With the DVD data area starting at PSN `0x30000`, that gives 0x2033AF − 0x30000 + 1 =
  **1,913,776 sectors** on layer 0 (**I**, arithmetic). This matches the layer break Redump
  uses for Xbox (**D** http://forum.redump.org/topic/6073/xbox-1-360-dumping-instructions/page/2/).
- Relative to the game partition the break falls at 1,913,776 − 198,144 = 1,715,632
  sectors (**I**).
- A layer break is **not visible to READ(10)**: LBAs are contiguous. It would appear only
  in READ DVD STRUCTURE format 0 (and in seek timing). xiso images have no layer
  information; xemu reports one layer, start 0, end = last sector
  (**V-src** `hw/ide/atapi.c:482-514`). Copy that.
- Security sectors: 16 unreadable ranges inside the user area of a real disc; a complete
  dump has them as zeros (**D** xboxdevwiki Xbox_Game_Disc, https://github.com/Deterous/XboxKit).
  Nothing to emulate without authentication.

## 2. IDE: ATA and ATAPI

### 2.1 Topology

nForce IDE (vendor NVIDIA, rev 0xB1, built on QEMU's `piix3-ide`) at PCI 00:09.0
(**V-src** `hw/xbox/xbox.c:294`, `hw/ide/piix.c:190-193`). Primary channel `0x1F0/0x3F6`,
IRQ 14 (`piix.c:131`). HDD is master (`index=0`) and DVD is slave (`index=1`) on that one
channel (**V-src** `system/vl.c:3069,3093`; **V-meas** both traced on one bus).

### 2.2 What the kernel actually issued

Method (**V-meas**): xemu 0.8.141 (`9896f073`, **not** the pinned `aebf218`), MCPX 1.0 +
`Complex_4627`, the supplied HDD behind a throwaway qcow2 overlay, Forza xiso inserted, a
freshly generated scratch EEPROM, 60 s run with `-trace ide_bus_exec_cmd`,
`ide_atapi_cmd_packet`, `ide_atapi_cmd_error`, `ide_dma_cb`. This covers boot plus early
disc launch only, on a modified BIOS and against xemu's drive model.

**HDD (ATA), in order**

| Cmd | Name | Count |
|---|---|---|
| 0xEF | SET FEATURES | 2 |
| 0xEC | IDENTIFY DEVICE | 2 (one before and one after unlock) |
| 0xF2 | SECURITY UNLOCK | 1 |
| 0x91 | INITIALIZE DEVICE PARAMETERS | 1 |
| 0xC8 | READ DMA | 307, all 4 KiB reads inside partition E; no writes observed |

Order was EF, EF, EC, F2, EC, 91.

**DVD (ATAPI)**: ATA-level `0xEF` ×2, `0xA1` IDENTIFY PACKET DEVICE ×1, then `0xA0` PACKET:

| CDB (first bytes) | Command | Result |
|---|---|---|
| `00` | TEST UNIT READY | ok |
| `5A 00 3E … 00 1C` | MODE SENSE(10), page 0x3E, 28 bytes | **error** 05/24 (invalid field in CDB) |
| `03 … 12` | REQUEST SENSE | ok |
| `25` | READ CAPACITY | ok |
| `28` | READ(10) ×108 | first at LBA 0x20 (volume descriptor), 0x108 (root); 2-64 sectors |
| `AD D8 … 00 18` | READ DVD STRUCTURE, byte 1 = 0xD8, format 0, 24 bytes | **error** 05/24 |

Not observed: INQUIRY, READ TOC, GET CONFIGURATION, START STOP UNIT, MODE SELECT, READ(12).

### 2.3 DVD authentication / security

- Real Xbox drives expose a vendor security page **0x3E** through MODE SENSE/SELECT(10).
  Fields: page code, length (18), partition select (0 = video, 1 = game), a byte that must
  be 1 for the kernel to treat the disc as XGD, authenticated flag, book type/version (0xD
  for Xbox games), challenge ID, challenge value u32, response value u32
  (**D** https://xboxdevwiki.net/DVD_Drive).
- The challenge/response table is encrypted in the disc's security sector, which the drive
  reads; the host replays challenges and after the last one the drive switches partition
  select to the game partition (**D** same page, and https://multimedia.cx/eggs/?p=4195).
- xemu implements none of this: `0x3E` is not among its mode pages (**V-src**
  `hw/ide/atapi.c:860-962`) and its docs say unmodified retail BIOSes cannot boot games
  because key DRM functions are unimplemented (**D** https://xemu.app/docs/required-files/).
- For us (**I**): port xemu exactly, fail 0x3E with 05/24, require a modified or debug
  BIOS. Implementing authentication would be new work with no xemu reference, and an xiso
  carries no security sector to authenticate against. This is a scope statement for
  `decisions.md`, not something Phase 1 can quietly add.

### 2.4 xemu command coverage to port

- ATA dispatch table `hw/ide/core.c:2103-2164`; SECURITY UNLOCK `core.c:1818-1825` accepts
  512 bytes **without checking the password** (`core.c:2559-2567`) then sets word 128 to
  `enabled|supported`. IDENTIFY word 128 = 0x0007 when the drive is configured locked,
  else 0x0001 (`core.c:237-242`); xemu attaches the HDD with `locked=on` (`vl.c:3071`).
- ATAPI table `hw/ide/atapi.c:1283-1303`: 00 03 12 1B 1E 25 28 2B 43 46 4A 51 5A A8 AD BB
  BD BE. Port all of them, not only the observed set: games and the dashboard add eject,
  media-event and capability queries.
- Identify strings: model `QEMU HARDDISK` / `QEMU DVD-ROM`, serial `QM%05d` (**V-src**
  `core.c:2669-2686`).
- Likely but not yet observed from the kernel (**I**): WRITE DMA 0xCA, FLUSH CACHE 0xE7,
  power-management commands, START STOP UNIT for tray control.

### 2.5 HDD password (real hardware)

`HMAC-SHA1(key = EEPROM HDD key, data = model ‖ serial)`, strings taken from IDENTIFY with
byte swapping and trailing spaces trimmed; 20 bytes padded with zeros to 32
(**D** https://xboxdevwiki.net/Hard_Drive). xemu accepts anything, so the emulator needs no
derivation; an HDD-export-to-real-console feature would.

## 3. HDD layout and FATX

### 3.1 Retail partition map (no partition table on disk)

**V-meas** on the supplied image (superblock, FAT and root directory parsed at each offset).
Offsets agree with https://github.com/mborgerson/fatx (`pyfatx/pyfatx/__init__.py:65-69`)
and https://xboxdevwiki.net/Hard_Drive.

| Drive | Kernel partition | Byte offset | Size (bytes) | LBA (512) | Cluster | FAT | FAT bytes | Data area at |
|---|---|---|---|---|---|---|---|---|
| config | Partition0 | 0x00000000 | 0x00080000 | 0 | - | - | - | - |
| X (cache) | 3 | 0x00080000 | 0x2EE00000 (750 MiB) | 0x400 | 16 KiB | 16-bit | 0x18000 | 0x00099000 |
| Y (cache) | 4 | 0x2EE80000 | 0x2EE00000 (750 MiB) | 0x177400 | **64 KiB** | 16-bit | 0x6000 | 0x2EE87000 |
| Z (cache) | 5 | 0x5DC80000 | 0x2EE00000 (750 MiB) | 0x2EE400 | **64 KiB** | 16-bit | 0x6000 | 0x5DC87000 |
| C (system) | 2 | 0x8CA80000 | 0x1F400000 (500 MiB) | 0x465400 | 16 KiB | 16-bit | 0x10000 | 0x8CA91000 |
| E (data) | 1 | 0xABE80000 | 0x1312D6000 | 0x55F400 | 16 KiB | **32-bit** | 0x132000 | 0xABFB3000 |

- E ends at `0x1DD156000`; the rest of the 8 GiB image (0x22EAA000 bytes) has no FATX
  superblock at that point (**V-meas**). F:/G: are non-retail conventions.
- xboxdevwiki lists E's size as `0x131F00000`, which disagrees with libfatx. libfatx's
  `0x1312D6000` is used here (**I**, see open Q4).
- **Cluster sizes are per volume, read from the superblock.** Y and Z using 64 KiB in this
  image comes from the image builder; retail caches are commonly reported as 16 KiB and
  games can reformat cache partitions with other sizes (**I**). Never hard-code 16 KiB.
- C's root holds one file, `xboxdash.xbe` (**V-meas**).

### 3.2 Config area (first 512 KiB)

- Refurb info at `0x600`: u32 signature `0x42524652` (bytes `BRFR`), u32 boot count, u64
  first power-on (**V-src** libfatx `fatx_internal.h`; signature present, **V-meas**).
- Network settings from `0x1020` (**D** https://xboxdevwiki.net/Config_Sector).
- In this image only the 512-byte sectors at 0x600, 0x800 and 0x1000 are non-zero
  (**V-meas**). Contents of 0x800 not identified.

### 3.3 FATX on-disk format (all little-endian)

Superblock, 4096 bytes: `+0` `FATX`; `+4` volume id; `+8` sectors per cluster; `+12` root
cluster (1); `+16` u16 0; rest 0xFF (**V-src** libfatx `fatx_internal.h`; **V-meas** all
five volumes, root = 1, padding all 0xFF). A UTF-16LE volume name may sit at `+0x10`
(**D** https://xboxdevwiki.net/FATX), so do not require the 0xFF padding.

Sizing rule (**V-src** `libfatx/fatx.c:105-134`; **V-meas** reproduces all five root
directories):

```
cluster_bytes = sectors_per_cluster * sector_unit     # 512 on HDD, 4096 on XMU
entries       = partition_bytes // cluster_bytes + 1  # entry 0 is reserved
width         = 2 if entries < 0xFFF0 else 4
fat_bytes     = round_up(entries * width, 4096)
data_start    = 4096 + fat_bytes
cluster n (n>=1) at data_start + (n-1) * cluster_bytes
```

- One FAT copy. Entry 0 = `0xFFF8` / `0xFFFFFFF8` (**V-meas**); 0 = free; ≥ `0x…FFF8` = end
  of chain; `0x…FFF7` bad.
- Directory entry, 64 bytes: name length (`0xE5` deleted; `0x00` or `0xFF` end), attributes,
  name[42], u32 first cluster, u32 size, then (time, date) u16 pairs for modified, created,
  accessed (**V-src** libfatx `fatx_internal.h`).
- Date/time are FAT-style with year base **2000** in libfatx. Its hour mask is 4 bits, which
  cannot hold 12-23 past 15; the FAT layout would be 5 bits (**I**: libfatx bug). Confirm
  against kernel-written entries before writing timestamps (open Q5).

xemu does **not** format the HDD; a blank-HDD feature must write the five superblocks, FATs
and empty roots itself.

## 4. Save games and the save-image header

- `E:\UDATA\<titleid>\` holds `TitleMeta.xbx` and `TitleImage.xbx`; each save subfolder
  holds `SaveMeta.xbx` and optionally `SaveImage.xbx` (which also may exist at title level).
  `E:\TDATA\<titleid>\` is free-form (**D** https://xboxdevwiki.net/Xbox_Savegame_System).
- `*Meta.xbx` are text (`TitleName=…`, `Name=…`, optional `[DE]`/`[JA]`/`[default]`
  sections) (**D** same); UTF-16LE is reported
  (**D** https://mrmilenko.github.io/UIX-History/docs/xip-format.html).
- `TitleImage.xbx` is 128×128, `SaveImage.xbx` 64×64, both Xbox textures in an **XPR0**
  container (**D** same pages and https://xboxdevwiki.net/XPR):

| Offset | Size | Field |
|---|---|---|
| 0x00 | 4 | `XPR0` |
| 0x04 | 4 | total file size |
| 0x08 | 4 | header size, rounded to 2048; texel data starts here |
| 0x0C | 4 | resource type word (type in bits 16-18; texture = 4) |
| 0x10 | 4 | data offset, relative to the start of the data area (**I**) |
| 0x14 | 4 | 0 |
| 0x18 | 4 | NV2A texture format word (color format bits 8-15, log2 width 20-23, log2 height 24-27) |
| 0x1C | 4 | size word for non-power-of-two textures |
| … | | list terminated by `0xFFFFFFFF`, padded with `0xAD` |

  The wiki describes the data field as a "file offset"; reported relative-to-header use in
  other readers conflicts with that (open Q6). Usual texel format is DXT1 (**I**).
- No save image was present to check: the image's E: holds only the skeleton directories
  (30 used FAT entries, **V-meas**).
- The guest writes all of this itself. It matters only for a host save manager and
  import/export. Save-data signing is done by the game/XAPI, not the storage stack (**I**).

## 5. Memory units (XMU)

| Property | Value | Evidence |
|---|---|---|
| Bus | USB mass storage in the controller's internal hub: port 1 gamepad, port 2 slot A, port 3 slot B | **V-src** `ui/xemu-input.c:737-763,831,853` |
| Real unit USB ids | 045E:0280, class 08 / subclass 0x42 / protocol 0x50, bulk IN 0x81 + OUT 0x02, 64-byte packets | **D** https://xboxdevwiki.net/Xbox_Memory_Unit |
| Capacity | 8 MiB (official); larger third-party units exist | **D** same; xemu default 8,388,608 (**V-src** `ui/xui/main-menu.cc:45`) |
| Partitioning | none; FATX superblock at byte 0 | **V-src** `fatx.c:19-50`; **D** https://github.com/XboxDev/fatx/issues/57 |
| SCSI logical block | 512 in xemu | **V-src** raw drive, no override (`xemu-input.c:837-861`), default in `hw/block/block.c:153-158` |
| FATX sector unit | **4096** | **D** fatx issue 57 (a real-console-written image reads only with `--sector-size=4096`) |
| `sectors_per_cluster` | 4, so **16 KiB clusters** | **V-src** `fatx.c:30`; **D** issue 57 |
| 8 MiB geometry | FAT16, FAT = 4096 bytes, data at byte 8192 | **I** from §3.3 |
| Flash behaviour | official 8 MiB unit erases 8 KiB blocks; irrelevant to emulation | **D** https://github.com/kooscode/xodk/pull/9 |

xemu's formatter writes: superblock (0xFF filled, `spc=4`, root 1), then 4 bytes
`F8 FF FF FF` (FAT16 entries 0 = 0xFFF8, 1 = 0xFFFF), rest zero (**V-src** `fatx.c`).
Port that byte-for-byte. xboxdevwiki's FATX page implies 4 × 512 = 2 KiB clusters on XMUs;
that reading conflicts with issue 57 and is rejected here (**I**).

So the plan's "4096-byte sectors, unpartitioned" is right for the **filesystem**. The USB
storage model should not report 4096-byte blocks.

## 6. qcow2 import

### 6.1 The supplied image

**V-meas** (`qemu-img info`, header parse): qcow2 v3, header length 104, 64 KiB clusters,
8 GiB virtual, L1 = 16 entries, no backing file, no encryption, no snapshots, incompatible
features 0, refcount order 4, zlib type but **no compressed clusters**; 15,754 allocated
clusters (≈ 0.96 GiB) of 131,072; file 1,033,109,504 bytes.

### 6.2 Reader algorithm (read-only import)

Big-endian. Header: magic `QFI\xfb`, version 2/3, backing offset, `cluster_bits`, `size`,
`crypt_method`, `l1_size`, `l1_table_offset`, …; v3 adds feature bits and `header_length`.

```
l2_entries = cluster_size / 8
ci         = guest_offset / cluster_size
l1e        = L1[ci / l2_entries];  l2_off = l1e & 0x00FFFFFFFFFFFE00   # 0 => zeros
l2e        = L2[ci % l2_entries]
bit 62 set          => compressed (deflate)
bit 0 set (v3 zero) => zeros
(l2e & mask) == 0   => zeros (no backing file)
else host = (l2e & mask) + guest_offset % cluster_size
```

**V-meas**: a ~30-line Python implementation of this matched `qemu-img convert -O raw` on
all 131,072 clusters (0 mismatches). Spec: https://gitlab.com/qemu-project/qemu/-/blob/master/docs/interop/qcow2.rst
(also in the xemu tree, `docs/interop/qcow2.rst`).

Import policy (**I**): reject encryption, backing files, external data files, extended L2
and unknown incompatible bits with a clear message; reject compressed clusters initially
(or add inflate); ignore refcounts and snapshots; walk L1/L2 and copy only allocated
clusters into the OPFS sparse chunk store (≈ 1 GiB written for this image, not 8 GiB).

## 7. EEPROM (256 bytes, SMBus address 0x54)

Layout matches between `hw/xbox/eeprom_generation.h` (`XboxEEPROM`) and
https://xboxdevwiki.net/EEPROM. No values from the user's console are recorded here.

| Offset | Size | Field |
|---|---|---|
| 0x00 | 20 | HMAC-SHA1 over the decrypted security section |
| 0x14 | 8 | confounder (RC4) |
| 0x1C | 16 | HDD key (RC4) |
| 0x2C | 4 | game region (RC4) |
| 0x30 | 4 | factory checksum (covers 0x34-0x5F) |
| 0x34 | 12 | serial, ASCII digits |
| 0x40 | 6 | MAC |
| 0x46 | 2 | padding |
| 0x48 | 16 | online key |
| 0x58 | 4 | video standard |
| 0x5C | 4 | padding |
| 0x60 | 4 | user checksum (covers 0x64-0xBF) |
| 0x64 | 4 | time zone bias (minutes) |
| 0x68 / 0x6C | 4 / 4 | standard / daylight zone names |
| 0x78 / 0x7C | 4 / 4 | standard / daylight start rules |
| 0x88 / 0x8C | 4 / 4 | standard / daylight bias |
| 0x90 | 4 | language (1 = English) |
| 0x94 | 4 | video settings flags |
| 0x98 | 4 | audio settings flags |
| 0x9C / 0xA0 / 0xA4 | 4 each | game rating, passcode, movie rating |
| 0xA8-0xBB | | network settings |
| 0xBC | 4 | DVD region |
| 0xC0 | 64 | history / unknown; preserve |

Generation (**V-src** `eeprom_generation.c`):

- Checksum (`:25-35`): sum the range as LE u32 words into 64 bits, result = `~(hi32 + lo32)`.
- Defaults (`:98-117`): region 1 (North America), video standard `0x00400100` (NTSC-M),
  random confounder, HDD key, online key, serial digits, MAC with prefix `00:50:F2`,
  language 1.
- Security section (`:119-129`): `hash = H(data[0x14..0x30])`, `seed = H(hash)`,
  RC4(seed) over those 0x1C bytes. `H` is HMAC-SHA1 with precomputed per-kernel-revision
  states (debug, 1.0, 1.1-1.4, 1.6; `:37-91`). Port these constants from the GPL source.
- xemu always generates the **1.0** variant (`system/vl.c:2919`) and persists guest writes
  to the file (`smbus_storage.c:90-128`, byte-addressed with auto-increment). Read is
  "receive byte at current offset".

## 8. AV pack and video mode detection

The kernel reads the AV pack from the SMC (SMBus 0x10), register **0x04**
(**V-src** `hw/xbox/smbus_xbox_smc.c:66-73,185`; **D** https://xboxdevwiki.net/PIC):

| Value | Pack | xemu name |
|---|---|---|
| 0x00 | SCART | `scart` |
| 0x01 | HD component | `hdtv` (**default**, `hw/xbox/xbox.c:501`) |
| 0x02 | VGA | `vga` |
| 0x03 | RF | `rfu` |
| 0x04 | S-Video (Advanced) | `svideo` |
| 0x06 | Standard composite | `composite` |
| 0x07 | none | `none` |

- The value the kernel outputs is then constrained by EEPROM video standard (0x58) and
  video setting flags (0x94: widescreen, 480p/720p/1080i, letterbox, PAL60) (**D** EEPROM
  page; bit values not verified, open Q7).
- Plug/unplug raise interrupt-status bits 0x08 / 0x10 in register 0x11 (**V-src**
  `smbus_xbox_smc.c:88-89`). xemu never raises them after start.
- Tray state register 0x03: `0x10` open, `0x40` closed without media, `0x60` media
  detected; disc change also sets register 0x11 bits and asserts EXTSMI (**V-src**
  `smbus_xbox_smc.c:62-65,353-375`). This is the path for the shell's "change disc".
- The video encoder (Conexant 0x45, Focus 0x6A or Xcalibur 0x70) is a separate SMBus device
  chosen by board revision (**V-src** `xbox.c:302-314`).

## 9. Open questions

1. Exact XGD1 game-partition length and redump total size: not confirmed from a source
   here. No raw XGD dump was available to test.
2. Meaning of the `AD D8` READ DVD STRUCTURE variant, and whether a retail kernel treats a
   failed MODE SENSE 0x3E differently from this modified BIOS.
3. ATA/ATAPI traffic for the dashboard with no disc, tray eject, media change, saves
   (writes, flush), and cache formatting was not traced. Repeat the §2.2 trace for these in
   Phase 1; SET FEATURES subcommand values and IDENTIFY words the kernel depends on were
   not captured either.
4. E size: `0x1312D6000` (libfatx) vs `0x131F00000` (xboxdevwiki). The image's superblock
   does not encode a size, so this image cannot settle it.
5. FATX timestamp epoch and hour width as written by the retail kernel.
6. XPR0 data-offset base and actual formats of `TitleImage`/`SaveImage` (no sample).
7. EEPROM video/audio flag bit values; which EEPROM encryption variant kernel 4627 verifies
   (xemu writes the 1.0 variant and boots; whether the kernel tries several was not checked).
8. XMU: confirm with the kernel in xemu (mount and format an image made by the xemu
   formatter and inspect what the dashboard/kernel writes) that the unit is 4096 bytes and
   the USB block size 512 is accepted.
