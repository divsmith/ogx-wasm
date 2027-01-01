//! MCPX IDE channel: an ATA hard disk as master, an ATAPI DVD drive as slave and
//! the bus-master DMA engine, ported from xemu `hw/ide/{core,atapi,pci,piix}.c`.
//!
//! Host storage is asynchronous. A command that needs it sets BSY and queues an
//! [`IoRequest`]; the host later calls [`Ide::complete`] with the result.

use crate::ram::Ram;

const BSY: u8 = 0x80;
const RDY: u8 = 0x40;
const DSC: u8 = 0x10;
const DRQ: u8 = 0x08;
const ERR: u8 = 0x01;
const ABORTED: u8 = 0x04;

const CTRL_RESET: u8 = 0x04;
const CTRL_NO_IRQ: u8 = 0x02;
const CTRL_HOB: u8 = 0x80;

const BM_ACTIVE: u8 = 1;
const BM_ERROR: u8 = 2;
const BM_INT: u8 = 4;

const SECTOR: usize = 512;
const CD_SECTOR: usize = 2048;
const MAX_MULTIPLE: u32 = 16;
/// Largest piece of an ATAPI DMA read fetched at once.
const CD_DMA_CHUNK: u32 = 128 * 1024;

const SENSE_NOT_READY: u8 = 2;
const SENSE_ILLEGAL_REQUEST: u8 = 5;
const ASC_ILLEGAL_OPCODE: u8 = 0x20;
const ASC_LBA_OUT_OF_RANGE: u8 = 0x21;
const ASC_INVALID_FIELD: u8 = 0x24;
const ASC_INCOMPATIBLE_FORMAT: u8 = 0x30;
const ASC_SAVING_UNSUPPORTED: u8 = 0x39;
const ASC_NO_MEDIUM: u8 = 0x3a;
const ASC_REMOVAL_PREVENTED: u8 = 0x53;

pub const HDD: usize = 0;
pub const DVD: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IoOp {
    Read,
    Write,
    Flush,
}

/// Work for the host. `drive` is [`HDD`] or [`DVD`]; offsets are in bytes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IoRequest {
    pub id: u32,
    pub drive: usize,
    pub op: IoOp,
    pub offset: u64,
    pub len: u32,
    /// Bytes to write; empty for other operations.
    pub data: Vec<u8>,
}

/// What happens when the guest finishes the current PIO transfer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AfterPio {
    Stop,
    NextReadBlock,
    WriteBlock,
    Packet,
    PacketReply,
    Security,
}

impl AfterPio {
    fn guest_writes(self) -> bool {
        matches!(
            self,
            AfterPio::WriteBlock | AfterPio::Packet | AfterPio::Security
        )
    }
}

/// A command waiting for the bus-master engine to start.
#[derive(Clone, Copy)]
enum Dma {
    Read,
    Write,
    Packet,
}

/// What to do with a finished host request.
enum Waiting {
    PioRead,
    PioWrite,
    Flush,
    DmaRead(Vec<(u32, u32)>, bool),
    DmaWrite(bool),
    PacketPio,
    PacketDma,
}

struct Drive {
    atapi: bool,
    /// Medium size in 512-byte sectors; `None` with no drive or no disc.
    sectors: Option<u64>,
    cylinders: u32,
    heads: u32,
    track: u32,
    identify: Option<Box<[u8; SECTOR]>>,
    locked: bool,
    write_cache: bool,
    multiple: u32,
    smart: bool,

    feature: u8,
    error: u8,
    count: u32,
    lba: [u8; 3],
    hob_feature: u8,
    hob_count: u8,
    hob_lba: [u8; 3],
    select: u8,
    status: u8,
    lba48: bool,

    buf: Vec<u8>,
    pos: usize,
    end: usize,
    after: AfterPio,
    /// Sectors per interrupt for the current PIO command.
    block: u32,

    packet_dma: bool,
    sense: (u8, u8),
    tray_locked: bool,
    tray_open: bool,
    /// Bytes still to send for the current packet command.
    reply_left: u32,
    /// Byte offset of the next disc read, or `None` when `buf` is the reply.
    disc_pos: Option<u64>,
}

impl Drive {
    fn new(atapi: bool) -> Self {
        let mut d = Drive {
            atapi,
            sectors: None,
            cylinders: 0,
            heads: 0,
            track: 0,
            identify: None,
            locked: !atapi,
            write_cache: true,
            multiple: MAX_MULTIPLE,
            smart: true,
            feature: 0,
            error: 0,
            count: 0,
            lba: [0; 3],
            hob_feature: 0,
            hob_count: 0,
            hob_lba: [0; 3],
            select: 0,
            status: 0,
            lba48: false,
            buf: Vec::new(),
            pos: 0,
            end: 0,
            after: AfterPio::Stop,
            block: 1,
            packet_dma: false,
            sense: (0, 0),
            tray_locked: false,
            tray_open: false,
            reply_left: 0,
            disc_pos: None,
        };
        d.reset();
        d
    }

    fn present(&self) -> bool {
        self.atapi || self.sectors.is_some()
    }

    fn reset(&mut self) {
        self.multiple = MAX_MULTIPLE;
        self.feature = 0;
        self.error = 0;
        self.hob_feature = 0;
        self.hob_count = 0;
        self.hob_lba = [0; 3];
        self.select = 0xa0;
        self.status = RDY | DSC;
        self.lba48 = false;
        self.sense = (0, 0);
        self.tray_locked = false;
        self.tray_open = false;
        self.reply_left = 0;
        self.disc_pos = None;
        self.packet_dma = false;
        self.signature();
        self.stop_pio();
    }

    fn signature(&mut self) {
        self.select &= 0xf0;
        self.count = 1;
        self.lba = match (self.atapi, self.present()) {
            (true, _) => [1, 0x14, 0xeb],
            (false, true) => [1, 0, 0],
            (false, false) => [1, 0xff, 0xff],
        };
    }

    fn stop_pio(&mut self) {
        self.after = AfterPio::Stop;
        self.pos = 0;
        self.end = 0;
        self.status &= !DRQ;
    }

    fn start_pio(&mut self, pos: usize, len: usize, after: AfterPio) {
        self.pos = pos;
        self.end = pos + len;
        self.after = after;
        self.status |= DRQ;
    }

    fn abort(&mut self) {
        self.stop_pio();
        self.status = RDY | ERR;
        self.error = ABORTED;
    }

    fn sector(&self) -> u64 {
        let [low, mid, high] = self.lba.map(u64::from);
        if self.select & 0x40 == 0 {
            let cylinder = high << 8 | mid;
            let head = u64::from(self.select & 15);
            return (cylinder * u64::from(self.heads) + head) * u64::from(self.track)
                + low.wrapping_sub(1);
        }
        let base = high << 16 | mid << 8 | low;
        if self.lba48 {
            let [l, m, h] = self.hob_lba.map(u64::from);
            h << 40 | m << 32 | l << 24 | base
        } else {
            u64::from(self.select & 15) << 24 | base
        }
    }

    fn set_sector(&mut self, n: u64) {
        let b = n.to_le_bytes();
        if self.select & 0x40 == 0 {
            let (heads, track) = (u64::from(self.heads), u64::from(self.track));
            if heads * track == 0 {
                return;
            }
            let (cylinder, rest) = (n / (heads * track), n % (heads * track));
            self.lba = [
                (rest % track) as u8 + 1,
                cylinder as u8,
                (cylinder >> 8) as u8,
            ];
            self.select = self.select & 0xf0 | (rest / track) as u8;
            return;
        }
        self.lba = [b[0], b[1], b[2]];
        if self.lba48 {
            self.hob_lba = [b[3], b[4], b[5]];
        } else {
            self.select = self.select & 0xf0 | b[3] & 15;
        }
    }

    fn in_range(&self, sector: u64, n: u32) -> bool {
        let total = self.sectors.unwrap_or(0);
        sector <= total && u64::from(n) <= total - sector
    }

    /// Resolve the sector count register, where zero means the maximum.
    fn take_count(&mut self, lba48: bool) {
        self.lba48 = lba48;
        if lba48 {
            self.count = (self.count & 0xff) | u32::from(self.hob_count) << 8;
            if self.count == 0 {
                self.count = 65_536;
            }
        } else if self.count == 0 {
            self.count = 256;
        }
    }

    fn set_word(&mut self, word: usize, v: u16) {
        if let Some(id) = self.identify.as_mut() {
            id[word * 2..word * 2 + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    fn identify(&mut self) {
        if self.identify.is_none() {
            let mut w = [0u16; 256];
            text(
                &mut w[10..20],
                if self.atapi { "QM00002" } else { "QM00001" },
            );
            text(&mut w[23..27], "2.5+");
            text(
                &mut w[27..47],
                if self.atapi {
                    "QEMU DVD-ROM"
                } else {
                    "QEMU HARDDISK"
                },
            );
            (w[20], w[21], w[22]) = (3, 512, 4);
            w[48] = 1;
            (w[53], w[62], w[63], w[64]) = (7, 7, 7, 3);
            w[88] = 0x203f;
            if self.atapi {
                w[0] = 0x85c0;
                w[49] = 0x0300;
                w[65..69].copy_from_slice(&[0xb4, 0xb4, 0x12c, 0xb4]);
                (w[71], w[72]) = (30, 30);
                w[80] = 0x1e;
            } else {
                let (c, h, s) = (self.cylinders, self.heads, self.track);
                let total = self.sectors.unwrap_or(0);
                let lba28 = total.min(0x0fff_ffff) as u32;
                (w[0], w[1], w[3], w[6]) = (0x40, c as u16, h as u16, s as u16);
                (w[4], w[5]) = ((512 * s) as u16, 512);
                w[47] = 0x8000 | MAX_MULTIPLE as u16;
                w[49] = 0x0b00;
                (w[51], w[52]) = (0x200, 0x200);
                (w[54], w[55], w[56]) = (c as u16, h as u16, s as u16);
                let old = c * h * s;
                (w[57], w[58]) = (old as u16, (old >> 16) as u16);
                if self.multiple != 0 {
                    w[59] = 0x100 | self.multiple as u16;
                }
                (w[60], w[61]) = (lba28 as u16, (lba28 >> 16) as u16);
                w[65..69].fill(120);
                (w[69], w[169]) = (0x4000, 1); // TRIM
                (w[80], w[81]) = (0xf0, 0x16);
                (w[82], w[83], w[84]) = (0x4021, 0x7400, 0x4000);
                w[85] = if self.write_cache { 0x4021 } else { 0x4001 };
                (w[86], w[87]) = (0x3400, 0x4000);
                w[93] = 0x6001;
                for (i, w) in w[100..104].iter_mut().enumerate() {
                    *w = (total >> (16 * i)) as u16;
                }
                w[106] = 0x6000;
                w[128] = if self.locked { 7 } else { 1 };
            }
            let mut id = Box::new([0; SECTOR]);
            for (b, w) in id.chunks_exact_mut(2).zip(w) {
                b.copy_from_slice(&w.to_le_bytes());
            }
            self.identify = Some(id);
        }
        self.buf = self.identify.as_ref().expect("just built").to_vec();
    }

    fn disc_sectors(&self) -> u64 {
        if self.tray_open {
            0
        } else {
            self.sectors.unwrap_or(0) / 4
        }
    }

    fn byte_count_limit(&self) -> u32 {
        match u16::from_le_bytes([self.lba[1], self.lba[2]]) {
            0xffff => 0xfffe,
            n => u32::from(n),
        }
    }
}

/// ATA strings are space padded with the bytes of each word swapped.
fn text(words: &mut [u16], s: &str) {
    let mut bytes = s.bytes().chain(std::iter::repeat(b' '));
    for w in words {
        let (a, b) = (bytes.next().unwrap(), bytes.next().unwrap());
        *w = u16::from_be_bytes([a, b]);
    }
}

fn be16(b: &[u8]) -> u32 {
    u32::from(b[0]) << 8 | u32::from(b[1])
}

fn be32(b: &[u8]) -> u32 {
    be16(b) << 16 | be16(&b[2..])
}

#[derive(Default)]
struct BusMaster {
    cmd: u8,
    status: u8,
    table: u32,
    next: u32,
    last: bool,
    addr: u32,
    len: u32,
    waiting: Option<Dma>,
}

impl BusMaster {
    /// Load the next descriptor; false at the end of the table.
    fn advance(&mut self, ram: &Ram) -> bool {
        if self.len != 0 {
            return true;
        }
        if self.last || self.next.wrapping_sub(self.table) >= 4096 {
            return false;
        }
        self.addr = ram.read32(self.next);
        let size = ram.read32(self.next.wrapping_add(4));
        self.next = self.next.wrapping_add(8);
        self.last = size & 0x8000_0000 != 0;
        self.len = match size & 0xfffe {
            0 => 0x1_0000,
            n => n,
        };
        true
    }

    /// Scatter list for `limit` bytes, plus the bytes the whole table describes.
    fn gather(&mut self, ram: &Ram, limit: u32) -> (Vec<(u32, u32)>, u32, u64) {
        let (mut list, mut listed, mut described) = (Vec::new(), 0, 0u64);
        while self.advance(ram) {
            let n = self.len.min(limit - listed);
            if n != 0 {
                list.push((self.addr, n));
                listed += n;
            }
            described += u64::from(self.len);
            self.len = 0;
        }
        (list, listed, described)
    }

    /// Copy device data to memory; false if the table ran out first.
    fn store(&mut self, ram: &mut Ram, mut data: &[u8]) -> bool {
        while !data.is_empty() {
            if !self.advance(ram) {
                return false;
            }
            let n = (self.len as usize).min(data.len());
            ram.dma_write(self.addr, &data[..n]);
            self.addr = self.addr.wrapping_add(n as u32);
            self.len -= n as u32;
            data = &data[n..];
        }
        true
    }
}

pub struct Ide {
    drives: [Drive; 2],
    unit: usize,
    control: u8,
    irq: bool,
    /// The line went low since [`Ide::take_irq`], so a high level is a new edge.
    irq_dropped: bool,
    bm: BusMaster,
    reset_pending: bool,
    next_id: u32,
    /// The single outstanding host request.
    waiting: Option<(u32, usize, Waiting)>,
    requests: Vec<IoRequest>,
}

impl Default for Ide {
    fn default() -> Self {
        Ide {
            drives: [Drive::new(false), Drive::new(true)],
            unit: 0,
            control: 0,
            irq: false,
            irq_dropped: false,
            bm: BusMaster::default(),
            reset_pending: false,
            next_id: 0,
            waiting: None,
            requests: Vec::new(),
        }
    }
}

impl Ide {
    pub fn attach_hdd(&mut self, bytes: u64) {
        let sectors = bytes / SECTOR as u64;
        let d = &mut self.drives[HDD];
        d.sectors = Some(sectors);
        (d.heads, d.track) = (16, 63);
        d.cylinders = (sectors / (16 * 63)).clamp(2, 16_383) as u32;
        d.signature();
    }

    pub fn insert_disc(&mut self, bytes: u64) {
        self.drives[DVD].sectors = Some(bytes / SECTOR as u64);
    }

    pub fn take_requests(&mut self) -> Vec<IoRequest> {
        std::mem::take(&mut self.requests)
    }

    /// Interrupt level, and whether it dropped since the last call.
    pub fn take_irq(&mut self) -> (bool, bool) {
        (self.irq, std::mem::take(&mut self.irq_dropped))
    }

    fn raise(&mut self) {
        if self.control & CTRL_NO_IRQ == 0 {
            self.irq = true;
            self.bm.status |= BM_INT;
        }
    }

    fn lower(&mut self) {
        self.irq = false;
        self.irq_dropped = true;
    }

    fn request(
        &mut self,
        unit: usize,
        op: IoOp,
        offset: u64,
        len: u32,
        data: Vec<u8>,
        then: Waiting,
    ) {
        self.next_id = self.next_id.wrapping_add(1);
        self.waiting = Some((self.next_id, unit, then));
        self.requests.push(IoRequest {
            id: self.next_id,
            drive: unit,
            op,
            offset,
            len,
            data,
        });
    }

    fn cancel(&mut self) {
        self.waiting = None;
        self.bm.waiting = None;
        self.bm.status &= !BM_ACTIVE;
    }

    /// Work xemu defers to its main loop.
    pub fn poll(&mut self) {
        if !std::mem::take(&mut self.reset_pending) {
            return;
        }
        self.cancel();
        for unit in [HDD, DVD] {
            self.drives[unit].reset();
            self.diagnose(unit);
        }
        self.control &= !CTRL_RESET;
    }

    /// Deliver a host result. Results for cancelled requests are ignored.
    pub fn complete(&mut self, id: u32, result: Result<Vec<u8>, ()>, ram: &mut Ram) {
        let Some((_, unit, then)) = self.waiting.take_if(|(want, ..)| *want == id) else {
            return;
        };
        let d = &mut self.drives[unit];
        let Ok(data) = result else {
            match then {
                Waiting::PacketPio | Waiting::PacketDma => {
                    self.packet_error(unit, SENSE_ILLEGAL_REQUEST, ASC_LBA_OUT_OF_RANGE);
                }
                _ => {
                    d.abort();
                    self.raise();
                }
            }
            self.bm.waiting = None;
            self.bm.status &= !BM_ACTIVE;
            return;
        };
        match then {
            Waiting::PioRead => {
                let n = d.count.min(d.block);
                d.set_sector(d.sector() + u64::from(n));
                d.count -= n;
                d.status &= !BSY;
                let len = data.len();
                d.buf = data;
                d.start_pio(0, len, AfterPio::NextReadBlock);
                self.raise();
            }
            Waiting::PioWrite => {
                let n = d.count.min(d.block);
                d.set_sector(d.sector() + u64::from(n));
                d.count -= n;
                d.status &= !BSY;
                if d.count == 0 {
                    d.stop_pio();
                } else {
                    let len = d.count.min(d.block) as usize * SECTOR;
                    d.buf = vec![0; len];
                    d.start_pio(0, len, AfterPio::WriteBlock);
                }
                self.raise();
            }
            Waiting::Flush => {
                d.status = RDY | DSC;
                self.raise();
            }
            Waiting::DmaRead(list, more) => {
                let mut at = 0;
                for (addr, n) in list {
                    ram.dma_write(addr, &data[at..at + n as usize]);
                    at += n as usize;
                }
                self.finish_ata_dma(unit, more);
            }
            Waiting::DmaWrite(more) => self.finish_ata_dma(unit, more),
            Waiting::PacketPio => {
                d.status &= !BSY;
                let size = data.len() as u32;
                d.disc_pos = d.disc_pos.map(|p| p + u64::from(size));
                d.buf = data;
                d.pos = 0;
                self.present_reply(unit, size);
            }
            Waiting::PacketDma => {
                d.disc_pos = d.disc_pos.map(|p| p + data.len() as u64);
                d.reply_left -= data.len() as u32;
                if self.bm.store(ram, &data) {
                    self.packet_dma_step(unit, ram);
                } else {
                    self.finish_dma(false);
                }
            }
        }
    }

    fn finish_dma(&mut self, more: bool) {
        self.bm.waiting = None;
        if more {
            self.bm.status |= BM_ACTIVE;
        } else {
            self.bm.status &= !BM_ACTIVE;
        }
    }

    fn finish_ata_dma(&mut self, unit: usize, more: bool) {
        let d = &mut self.drives[unit];
        d.set_sector(d.sector() + u64::from(d.count));
        d.count = 0;
        d.status = RDY | DSC;
        self.raise();
        self.finish_dma(more);
    }

    // ---- bus master registers ----

    pub fn bm_read(&self, offset: u32, size: u8) -> u32 {
        if offset >= 8 {
            return if offset >= 12 { 0 } else { u32::MAX };
        }
        if offset >= 4 {
            return self.bm.table >> (8 * (offset - 4));
        }
        match (offset, size) {
            (0, 1) => u32::from(self.bm.cmd),
            (2, 1) => u32::from(self.bm.status),
            _ => u32::MAX,
        }
    }

    pub fn bm_write(&mut self, offset: u32, size: u8, val: u32, ram: &mut Ram) {
        match (offset, size) {
            (0, 1) => {
                let val = val as u8;
                let changed = (val ^ self.bm.cmd) & 1 != 0;
                self.bm.cmd = val & 9;
                if changed && val & 1 == 0 {
                    if matches!(
                        self.waiting,
                        Some((
                            _,
                            _,
                            Waiting::DmaRead(..) | Waiting::DmaWrite(_) | Waiting::PacketDma
                        ))
                    ) {
                        self.waiting = None;
                    }
                    self.bm.status &= !BM_ACTIVE;
                } else if changed {
                    self.bm.next = self.bm.table;
                    if self.bm.status & BM_ACTIVE == 0 {
                        self.bm.status |= BM_ACTIVE;
                        self.run_dma(ram);
                    }
                }
            }
            (2, 1) => {
                let val = val as u8;
                self.bm.status = val & 0x60
                    | self.bm.status & BM_ACTIVE
                    | self.bm.status & !val & (BM_ERROR | BM_INT);
            }
            (4..=7, _) => {
                let shift = 8 * (offset - 4);
                let mask = (u32::MAX >> (32 - 8 * u32::from(size))) << shift;
                self.bm.table = (self.bm.table & !mask | val << shift & mask) & !3;
            }
            _ => {}
        }
    }

    fn start_dma(&mut self, kind: Dma, ram: &mut Ram) {
        self.bm.waiting = Some(kind);
        self.bm.last = false;
        self.bm.len = 0;
        if self.bm.status & BM_ACTIVE != 0 {
            self.run_dma(ram);
        }
    }

    fn run_dma(&mut self, ram: &mut Ram) {
        let unit = self.unit;
        let Some(kind) = self.bm.waiting else { return };
        if let Dma::Packet = kind {
            return self.packet_dma_step(unit, ram);
        }
        let d = &mut self.drives[unit];
        let (sector, count) = (d.sector(), d.count);
        let len = count * SECTOR as u32;
        let (list, listed, described) = self.bm.gather(ram, len);
        if listed < len {
            // Table too short: stop without an interrupt.
            d.status = RDY | DSC;
            return self.finish_dma(false);
        }
        if !d.in_range(sector, count) {
            d.abort();
            self.finish_dma(false);
            return self.raise();
        }
        let more = described > u64::from(len);
        let offset = sector * SECTOR as u64;
        if let Dma::Read = kind {
            let then = Waiting::DmaRead(list, more);
            return self.request(unit, IoOp::Read, offset, len, Vec::new(), then);
        }
        let mut data = vec![0; len as usize];
        let mut at = 0;
        for (addr, n) in list {
            ram.dma_read(addr, &mut data[at..at + n as usize]);
            at += n as usize;
        }
        self.request(
            unit,
            IoOp::Write,
            offset,
            len,
            data,
            Waiting::DmaWrite(more),
        );
    }

    // ---- task file ----

    pub fn read(&mut self, reg: u16) -> u8 {
        let any = self.drives.iter().any(Drive::present);
        let hob = self.control & CTRL_HOB != 0;
        let d = &self.drives[self.unit];
        if !any {
            if reg == 7 {
                self.lower();
            }
            return 0;
        }
        match reg {
            0 => self.read_data(2) as u8,
            1 if !d.present() => 0,
            1 => {
                if hob {
                    d.hob_feature
                } else {
                    d.error
                }
            }
            2 => {
                if hob {
                    d.hob_count
                } else {
                    d.count as u8
                }
            }
            3..=5 => {
                let i = usize::from(reg - 3);
                if hob { d.hob_lba[i] } else { d.lba[i] }
            }
            6 => d.select,
            _ => {
                let v = self.alt_status();
                self.lower();
                v
            }
        }
    }

    pub fn alt_status(&self) -> u8 {
        let d = &self.drives[self.unit];
        if d.present() { d.status } else { 0 }
    }

    pub fn write_control(&mut self, val: u8) {
        if self.control & CTRL_RESET == 0 && val & CTRL_RESET != 0 {
            for d in &mut self.drives {
                d.status |= BSY;
            }
            self.reset_pending = true;
        }
        self.control = val;
    }

    pub fn write(&mut self, reg: u16, val: u8, ram: &mut Ram) {
        if reg != 7 && self.drives[self.unit].status & (BSY | DRQ) != 0 {
            return;
        }
        self.control &= !CTRL_HOB;
        match reg {
            0 => {}
            7 => {
                self.lower();
                self.command(val, ram);
            }
            _ => {
                for d in &mut self.drives {
                    match reg {
                        1 => d.hob_feature = std::mem::replace(&mut d.feature, val),
                        2 => {
                            d.hob_count = d.count as u8;
                            d.count = u32::from(val);
                        }
                        3..=5 => {
                            let i = usize::from(reg - 3);
                            d.hob_lba[i] = std::mem::replace(&mut d.lba[i], val);
                        }
                        _ => d.select = val | 0xa0,
                    }
                }
                if reg == 6 {
                    self.unit = usize::from(val >> 4 & 1);
                }
            }
        }
    }

    pub fn read_data(&mut self, size: usize) -> u32 {
        let d = &mut self.drives[self.unit];
        if d.status & DRQ == 0 || d.after.guest_writes() || d.pos + size > d.end {
            return 0;
        }
        let mut v = [0; 4];
        v[..size].copy_from_slice(&d.buf[d.pos..d.pos + size]);
        d.pos += size;
        if d.pos >= d.end {
            d.status &= !DRQ;
            let unit = self.unit;
            match d.after {
                AfterPio::NextReadBlock => self.read_block(unit),
                AfterPio::PacketReply => self.send_reply(unit),
                _ => d.stop_pio(),
            }
        }
        u32::from_le_bytes(v)
    }

    pub fn write_data(&mut self, size: usize, val: u32, ram: &mut Ram) {
        let unit = self.unit;
        let d = &mut self.drives[unit];
        if d.status & DRQ == 0 || !d.after.guest_writes() || d.pos + size > d.end {
            return;
        }
        d.buf[d.pos..d.pos + size].copy_from_slice(&val.to_le_bytes()[..size]);
        d.pos += size;
        if d.pos < d.end {
            return;
        }
        d.status &= !DRQ;
        match d.after {
            AfterPio::WriteBlock => self.write_block(unit),
            AfterPio::Packet => self.packet(unit, ram),
            _ => {
                // Any password unlocks the disk, as in xemu.
                d.locked = false;
                d.set_word(128, 3);
                d.stop_pio();
                d.status = RDY | DSC;
                self.raise();
            }
        }
    }

    fn read_block(&mut self, unit: usize) {
        let d = &mut self.drives[unit];
        d.status = RDY | DSC;
        d.error = 0;
        let n = d.count.min(d.block);
        if n == 0 {
            return d.stop_pio();
        }
        let sector = d.sector();
        if !d.in_range(sector, n) {
            d.abort();
            return self.raise();
        }
        d.status |= BSY;
        let offset = sector * SECTOR as u64;
        let len = n * SECTOR as u32;
        self.request(unit, IoOp::Read, offset, len, Vec::new(), Waiting::PioRead);
    }

    fn write_block(&mut self, unit: usize) {
        let d = &mut self.drives[unit];
        let n = d.count.min(d.block);
        let sector = d.sector();
        if !d.in_range(sector, n) {
            d.abort();
            return self.raise();
        }
        d.status = RDY | DSC | BSY;
        let data = std::mem::take(&mut d.buf);
        let offset = sector * SECTOR as u64;
        let len = data.len() as u32;
        self.request(unit, IoOp::Write, offset, len, data, Waiting::PioWrite);
    }

    fn diagnose(&mut self, unit: usize) {
        let d = &mut self.drives[unit];
        d.select = 0xa0;
        d.signature();
        d.error = 1;
        d.status = if d.atapi { 0 } else { RDY | DSC };
        if !d.atapi {
            self.raise();
        }
    }

    fn command(&mut self, cmd: u8, ram: &mut Ram) {
        let unit = self.unit;
        let d = &mut self.drives[unit];
        if !d.present() {
            return;
        }
        if d.status & (BSY | DRQ) != 0 && !(cmd == 0x08 && d.atapi) {
            return;
        }
        d.status = RDY | BSY;
        d.error = 0;
        let mut seek_done = false;
        let mut ok = true;
        match (cmd, d.atapi) {
            (0x00, _) => {}
            (0x08, true) => {
                self.cancel();
                let d = &mut self.drives[unit];
                d.reset();
                d.status = 0;
                return;
            }
            (0x90, _) => return self.diagnose(unit),
            (0xa0, true) => {
                if d.feature & 2 == 0 {
                    d.status = RDY | DSC;
                    d.packet_dma = d.feature & 1 != 0;
                    d.count = 1;
                    d.buf = vec![0; 12];
                    return d.start_pio(0, 12, AfterPio::Packet);
                }
                ok = false;
            }
            (0xa1, true) | (0xec, false) => {
                d.identify();
                d.status = RDY | DSC;
                d.start_pio(0, SECTOR, AfterPio::Stop);
                return self.raise();
            }
            (0xec, true) => {
                d.signature();
                ok = false;
            }
            (0xe7 | 0xea, _) | (0xef, _) if cmd != 0xef || d.feature == 0x82 => {
                if cmd == 0xef {
                    d.write_cache = false;
                    d.set_word(85, 0x4001);
                }
                return self.request(unit, IoOp::Flush, 0, 0, Vec::new(), Waiting::Flush);
            }
            (0xef, _) => {
                seek_done = true;
                ok = set_features(d);
            }
            (_, true) => ok = false,
            (0x10 | 0x70, _) => seek_done = true,
            (0x20 | 0x21 | 0x24 | 0xc4 | 0x29, _) => {
                d.take_count(matches!(cmd, 0x24 | 0x29));
                let multiple = matches!(cmd, 0xc4 | 0x29);
                if !multiple || d.multiple != 0 {
                    d.block = if multiple { d.multiple } else { 1 };
                    return self.read_block(unit);
                }
                ok = false;
            }
            (0x30 | 0x31 | 0x34 | 0xc5 | 0x39, _) => {
                d.take_count(matches!(cmd, 0x34 | 0x39));
                let multiple = matches!(cmd, 0xc5 | 0x39);
                if !multiple || d.multiple != 0 {
                    d.block = if multiple { d.multiple } else { 1 };
                    let len = d.count.min(d.block) as usize * SECTOR;
                    d.status = RDY | DSC;
                    d.buf = vec![0; len];
                    return d.start_pio(0, len, AfterPio::WriteBlock);
                }
                ok = false;
            }
            (0x25 | 0xc8 | 0xc9 | 0x35 | 0xca | 0xcb, _) => {
                d.take_count(matches!(cmd, 0x25 | 0x35));
                d.status = RDY | DSC | DRQ;
                let write = matches!(cmd, 0x35 | 0xca | 0xcb);
                return self.start_dma(if write { Dma::Write } else { Dma::Read }, ram);
            }
            (0x40..=0x42, _) => {
                d.take_count(cmd == 0x42);
                seek_done = true;
            }
            (0x27 | 0xf8, _) => {
                d.lba48 = cmd == 0x27;
                let last = d.sectors.unwrap_or(1) - 1;
                d.set_sector(if d.lba48 { last } else { last.min(0x0fff_ffff) });
                seek_done = true;
            }
            (0x91, _) => {
                d.heads = u32::from(d.select & 15) + 1;
                d.track = d.count & 0xff;
                seek_done = true;
            }
            (0x94..=0x97 | 0x99 | 0xe0..=0xe3 | 0xe6, _) => {}
            (0x98 | 0xe5, _) => {
                d.count = 0xff;
                seek_done = true;
            }
            (0xb0, _) => {
                seek_done = true;
                ok = smart(d);
            }
            (0xc6, _) => {
                seek_done = true;
                let n = d.count & 0xff;
                ok = n == 0 || (n <= MAX_MULTIPLE && n.is_power_of_two());
                if ok {
                    d.multiple = n;
                }
            }
            (0xf2, _) => {
                d.status = RDY | DSC;
                d.buf = vec![0; SECTOR];
                return d.start_pio(0, SECTOR, AfterPio::Security);
            }
            _ => ok = false,
        }
        if ok {
            d.status &= !BSY;
            if seek_done {
                d.status |= DSC;
            }
        } else {
            d.abort();
        }
        self.raise();
    }

    // ---- ATAPI ----

    fn packet_error(&mut self, unit: usize, key: u8, asc: u8) {
        let d = &mut self.drives[unit];
        d.stop_pio();
        d.error = key << 4;
        d.status = RDY | ERR;
        d.count = d.count & !7 | 3;
        d.sense = (key, asc);
        self.raise();
    }

    fn packet_ok(&mut self, unit: usize) {
        let d = &mut self.drives[unit];
        d.stop_pio();
        d.error = 0;
        d.status = RDY | DSC;
        d.count = d.count & !7 | 3;
        self.raise();
    }

    /// Start the next piece of a PIO reply, fetching disc data first if needed.
    fn send_reply(&mut self, unit: usize) {
        let d = &mut self.drives[unit];
        if d.reply_left == 0 {
            return self.packet_ok(unit);
        }
        let limit = d.byte_count_limit();
        let size = if d.reply_left > limit {
            limit & !1
        } else {
            d.reply_left
        };
        match d.disc_pos {
            Some(at) => {
                d.status |= BSY;
                self.request(unit, IoOp::Read, at, size, Vec::new(), Waiting::PacketPio);
            }
            None => self.present_reply(unit, size),
        }
    }

    /// Offer `size` bytes at the buffer position to the guest.
    fn present_reply(&mut self, unit: usize, size: u32) {
        let d = &mut self.drives[unit];
        d.count = d.count & !7 | 2;
        [d.lba[1], d.lba[2]] = (size as u16).to_le_bytes();
        d.reply_left -= size;
        let pos = d.pos;
        d.start_pio(pos, size as usize, AfterPio::PacketReply);
        self.raise();
    }

    fn packet_dma_step(&mut self, unit: usize, ram: &mut Ram) {
        let d = &mut self.drives[unit];
        if d.reply_left != 0 {
            if let Some(at) = d.disc_pos {
                let len = d.reply_left.min(CD_DMA_CHUNK);
                return self.request(unit, IoOp::Read, at, len, Vec::new(), Waiting::PacketDma);
            }
            let data = std::mem::take(&mut d.buf);
            let n = std::mem::take(&mut d.reply_left) as usize;
            if !self.bm.store(ram, &data[..n]) {
                return self.finish_dma(false);
            }
        }
        d.status = RDY | DSC;
        d.count = d.count & !7 | 3;
        self.raise();
        self.finish_dma(false);
    }

    fn reply(&mut self, unit: usize, data: Vec<u8>, max: u32, ram: &mut Ram) {
        let d = &mut self.drives[unit];
        d.reply_left = (data.len() as u32).min(max);
        d.buf = data;
        d.pos = 0;
        d.disc_pos = None;
        if d.packet_dma {
            d.status = RDY | DSC | DRQ;
            self.start_dma(Dma::Packet, ram);
        } else {
            d.status = RDY | DSC;
            self.send_reply(unit);
        }
    }

    fn packet(&mut self, unit: usize, ram: &mut Ram) {
        let d = &mut self.drives[unit];
        let c: [u8; 12] = d.buf[..12].try_into().expect("packet is 12 bytes");
        let total = d.disc_sectors();
        let needs_disc = matches!(
            c[0],
            0x00 | 0x25 | 0x28 | 0x2b | 0x43 | 0x51 | 0xa8 | 0xad | 0xbe
        );
        if needs_disc && total == 0 {
            return self.packet_error(unit, SENSE_NOT_READY, ASC_NO_MEDIUM);
        }
        let returns_data = matches!(
            c[0],
            0x03 | 0x12
                | 0x25
                | 0x28
                | 0x43
                | 0x46
                | 0x4a
                | 0x51
                | 0x5a
                | 0xa8
                | 0xad
                | 0xbd
                | 0xbe
        );
        if returns_data && !d.packet_dma && d.byte_count_limit() == 0 {
            d.abort();
            return self.raise();
        }
        let invalid = (SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
        let max10 = be16(&c[7..]);
        let reply: Result<(Vec<u8>, u32), (u8, u8)> = match c[0] {
            0x00 | 0xbb => return self.packet_ok(unit),
            0x03 => {
                let mut b = vec![0; 18];
                b[0] = 0xf0;
                b[2] = d.sense.0;
                b[7] = 10;
                b[12] = d.sense.1;
                Ok((b, u32::from(c[4])))
            }
            0x12 if c[1] & 1 == 0 => {
                let mut b = vec![5, 0x80, 0, 0x21, 31, 0, 0, 0];
                b.extend_from_slice(b"QEMU    QEMU DVD-ROM    2.5+");
                Ok((b, u32::from(c[4])))
            }
            0x1b => {
                let (start, load) = (c[4] & 1 != 0, c[4] & 2 != 0);
                if c[4] & 0xf0 == 0 && load {
                    if !start && !d.tray_open && d.tray_locked {
                        let key = if d.sectors.is_some() {
                            SENSE_NOT_READY
                        } else {
                            SENSE_ILLEGAL_REQUEST
                        };
                        return self.packet_error(unit, key, ASC_REMOVAL_PREVENTED);
                    }
                    d.tray_open = !start;
                }
                return self.packet_ok(unit);
            }
            0x1e => {
                d.tray_locked = c[4] & 1 != 0;
                return self.packet_ok(unit);
            }
            0x25 => {
                let mut b = ((total - 1) as u32).to_be_bytes().to_vec();
                b.extend_from_slice(&(CD_SECTOR as u32).to_be_bytes());
                Ok((b, 8))
            }
            0x28 | 0xa8 | 0xbe => {
                let count = match c[0] {
                    0x28 => max10,
                    0xa8 => be32(&c[6..]),
                    _ => u32::from(c[6]) << 16 | be16(&c[7..]),
                };
                // READ CD: only "user data" is supported, not raw 2352-byte frames.
                let kind = if c[0] == 0xbe { c[9] & 0xf8 } else { 0x10 };
                if count == 0 || kind == 0 {
                    return self.packet_ok(unit);
                }
                let lba = u64::from(be32(&c[2..]));
                let bytes = count.checked_mul(CD_SECTOR as u32);
                match bytes {
                    _ if kind != 0x10 => Err(invalid),
                    Some(bytes) if lba + u64::from(count) <= total => {
                        d.disc_pos = Some(lba * CD_SECTOR as u64);
                        d.reply_left = bytes;
                        d.buf.clear();
                        if d.packet_dma {
                            d.status = RDY | DSC | DRQ | BSY;
                            return self.start_dma(Dma::Packet, ram);
                        }
                        return self.send_reply(unit);
                    }
                    _ => Err((SENSE_ILLEGAL_REQUEST, ASC_LBA_OUT_OF_RANGE)),
                }
            }
            0x2b if u64::from(be32(&c[2..])) < total => return self.packet_ok(unit),
            0x2b => Err((SENSE_ILLEGAL_REQUEST, ASC_LBA_OUT_OF_RANGE)),
            0x43 => match (c[9] >> 6, c[6]) {
                (0, 0 | 1 | 0xaa) => Ok((toc(total as u32, c[1] & 2 != 0, c[6]), max10)),
                (1, _) => {
                    let mut b = vec![0; 12];
                    b[1..4].copy_from_slice(&[0x0a, 1, 1]);
                    Ok((b, max10))
                }
                _ => Err(invalid),
            },
            0x46 if c[2] == 0 && c[3] == 0 => {
                let mut b = vec![0; 20];
                b[3] = 16;
                let profile = match total {
                    0 => 0,
                    1..=405_000 => 0x08,
                    _ => 0x10,
                };
                b[7] = profile;
                b[10] = 3;
                b[11] = 8;
                b[13] = 0x10;
                b[14] = u8::from(profile == 0x10);
                b[17] = 0x08;
                b[18] = u8::from(profile == 0x08);
                Ok((b, max10.min(SECTOR as u32)))
            }
            0x4a if c[1] & 1 != 0 => {
                let b = if c[4] & 0x10 != 0 {
                    let media = match (d.tray_open, d.sectors) {
                        (true, _) => 1,
                        (false, Some(_)) => 2,
                        _ => 0,
                    };
                    vec![0, 4, 4, 0x10, 0, media, 0, 0]
                } else {
                    vec![0, 0, 0x80, 0x10]
                };
                Ok((b, max10))
            }
            0x51 if c[1] & 7 == 0 => {
                let mut b = vec![0; 34];
                b[1..8].copy_from_slice(&[32, 0x0e, 1, 1, 1, 1, 0x20]);
                Ok((b, max10))
            }
            0x5a => mode_sense(c[2], d.tray_locked)
                .map(|b| (b, max10))
                .map_err(|asc| (SENSE_ILLEGAL_REQUEST, asc)),
            0xad if total <= 405_000 && c[7] != 0xff => {
                Err((SENSE_ILLEGAL_REQUEST, ASC_INCOMPATIBLE_FORMAT))
            }
            0xad if c[1] == 0 => match dvd_structure(c[7], c[6], total as u32) {
                Some(b) => Ok((b, be16(&c[8..]))),
                None => Err(invalid),
            },
            0xbd => Ok((vec![0, 0, 0, 0, 0, 1, 0, 0], be16(&c[8..]))),
            0x12 | 0x46 | 0x4a | 0x51 | 0xad => Err(invalid),
            _ => Err((SENSE_ILLEGAL_REQUEST, ASC_ILLEGAL_OPCODE)),
        };
        match reply {
            Ok((data, max)) => self.reply(unit, data, max, ram),
            Err((key, asc)) => self.packet_error(unit, key, asc),
        }
    }
}

fn set_features(d: &mut Drive) -> bool {
    match d.feature {
        0x02 => {
            d.write_cache = true;
            d.set_word(85, 0x4021);
        }
        0x03 => {
            let mode = 1u16 << ((d.count & 7) + 8);
            let (single, multi, ultra) = match (d.count & 0xff) >> 3 {
                0 | 1 => (0, 0, 0),
                2 => (mode, 0, 0),
                4 => (0, mode, 0),
                8 => (0, 0, mode),
                _ => return false,
            };
            d.set_word(62, 7 | single);
            d.set_word(63, 7 | multi);
            d.set_word(88, 0x3f | ultra);
        }
        0xcc | 0x66 | 0xaa | 0x55 | 0x05 | 0x85 | 0x69 | 0x67 | 0x96 | 0x9a | 0x42 | 0xc2 => {}
        _ => return false,
    }
    true
}

/// SMART enable, disable and status; the log and data pages abort.
fn smart(d: &mut Drive) -> bool {
    if d.lba[1..] != [0x4f, 0xc2] || (!d.smart && d.feature != 0xd8) {
        return false;
    }
    match d.feature {
        0xd8 => d.smart = true,
        0xd9 => d.smart = false,
        0xda => {} // healthy: signature bytes unchanged
        _ => return false,
    }
    true
}

fn toc(total: u32, msf: bool, start: u8) -> Vec<u8> {
    let position = |lba: u32| {
        if msf {
            let f = lba + 150;
            [0, (f / 75 / 60) as u8, (f / 75 % 60) as u8, (f % 75) as u8]
        } else {
            lba.to_be_bytes()
        }
    };
    let mut b = vec![0, 0, 1, 1];
    if start <= 1 {
        b.extend_from_slice(&[0, 0x14, 1, 0]);
        b.extend_from_slice(&position(0));
    }
    b.extend_from_slice(&[0, 0x16, 0xaa, 0]);
    b.extend_from_slice(&position(total));
    b[1] = b.len() as u8 - 2;
    b
}

fn mode_sense(page: u8, tray_locked: bool) -> Result<Vec<u8>, u8> {
    let (len, code) = match (page >> 6, page & 0x3f) {
        (3, _) => return Err(ASC_SAVING_UNSUPPORTED),
        (0, 0x01) => (16, 0x01),
        (0, 0x0e) => (24, 0x0e),
        (0, 0x2a) => (30, 0x2a),
        _ => return Err(ASC_INVALID_FIELD),
    };
    let mut b = vec![0u8; len];
    b[1] = len as u8 - 2;
    b[2] = 0x70;
    b[8] = code;
    b[9] = len as u8 - 10;
    match code {
        0x01 => b[11] = 5,
        0x2a => {
            b[10] = 0x3b;
            b[12] = 0x71;
            b[13] = 0x60;
            b[14] = 0x29 | if tray_locked { 2 } else { 0 };
            b[16..18].copy_from_slice(&704u16.to_be_bytes());
            b[19] = 2;
            b[20..22].copy_from_slice(&512u16.to_be_bytes());
            b[22..24].copy_from_slice(&704u16.to_be_bytes());
        }
        _ => {}
    }
    Ok(b)
}

fn dvd_structure(format: u8, layer: u8, total: u32) -> Option<Vec<u8>> {
    let mut b;
    match format {
        0x00 if layer == 0 => {
            b = vec![0; CD_SECTOR + 4];
            b[4..8].copy_from_slice(&[1, 0x0f, 1, 0]);
            b[12..16].copy_from_slice(&(total - 1).to_be_bytes());
            b[16..20].copy_from_slice(&(total - 1).to_be_bytes());
        }
        0x01 => b = vec![0; 8],
        0x04 => b = vec![0; CD_SECTOR + 4],
        0xff => {
            b = vec![0; 4];
            for (code, len) in [(0u8, 2052u16), (1, 8), (3, 192), (4, 2052)] {
                let [h, l] = len.to_be_bytes();
                b.extend_from_slice(&[code, 0x40, h, l]);
            }
        }
        _ => return None,
    }
    let len = (b.len() - 2) as u16;
    b[..2].copy_from_slice(&len.to_be_bytes());
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: u32 = 0x1000;
    const BUFFER: u32 = 0x8000;

    struct Bench {
        ide: Ide,
        ram: Ram,
    }

    impl Bench {
        fn new() -> Self {
            let mut ide = Ide::default();
            ide.attach_hdd(8 << 30);
            ide.insert_disc(1 << 30);
            Bench {
                ide,
                ram: Ram::new(0x10_0000),
            }
        }

        fn out(&mut self, reg: u16, val: u8) {
            self.ide.write(reg, val, &mut self.ram);
        }

        fn ata(&mut self, cmd: u8, lba: u32, count: u8) {
            self.out(6, 0xe0 | (lba >> 24) as u8);
            self.out(2, count);
            for (i, b) in lba.to_le_bytes()[..3].iter().enumerate() {
                self.out(3 + i as u16, *b);
            }
            self.out(7, cmd);
        }

        fn packet(&mut self, dma: bool, limit: u16, cdb: &[u8]) {
            self.out(6, 0xb0);
            self.out(1, dma.into());
            self.out(4, limit as u8);
            self.out(5, (limit >> 8) as u8);
            self.out(7, 0xa0);
            let mut full = [0; 12];
            full[..cdb.len()].copy_from_slice(cdb);
            for w in full.chunks(2) {
                let w = u16::from_le_bytes([w[0], w[1]]);
                self.ide.write_data(2, w.into(), &mut self.ram);
            }
        }

        fn start_dma(&mut self, pieces: &[(u32, u32)], to_memory: bool) {
            for (i, &(addr, len)) in (0..).zip(pieces) {
                let last = u32::from(i + 1 == pieces.len() as u32) << 31;
                self.ram.write32(TABLE + 8 * i, addr);
                self.ram.write32(TABLE + 8 * i + 4, len | last);
            }
            self.ide.bm_write(4, 4, TABLE, &mut self.ram);
            let cmd = if to_memory { 9 } else { 1 };
            self.ide.bm_write(0, 1, cmd, &mut self.ram);
        }

        fn request(&mut self) -> IoRequest {
            let mut r = self.ide.take_requests();
            assert_eq!(r.len(), 1);
            r.remove(0)
        }

        fn finish(&mut self, r: &IoRequest) {
            let data = (0..r.len).map(|i| (i / 512 + 1) as u8).collect();
            self.ide.complete(r.id, Ok(data), &mut self.ram);
        }

        fn data(&mut self, bytes: usize) -> Vec<u8> {
            (0..bytes / 2)
                .flat_map(|_| (self.ide.read_data(2) as u16).to_le_bytes())
                .collect()
        }
    }

    #[test]
    fn identify_describes_the_disk() {
        let mut b = Bench::new();
        b.ata(0xec, 0, 0);
        assert!(b.ide.take_irq().0);
        let id = b.data(512);
        let word = |n: usize| u32::from(u16::from_le_bytes([id[2 * n], id[2 * n + 1]]));
        assert_eq!(word(60) | word(61) << 16, 16 << 20);
        assert_eq!(b.ide.read(7), RDY | DSC);
    }

    #[test]
    fn pio_read_interrupts_for_every_sector() {
        let mut b = Bench::new();
        b.ata(0x20, 0x12_3456, 2);
        for n in 0..2 {
            assert_eq!(b.ide.alt_status() & BSY, BSY);
            assert!(!b.ide.take_irq().0);
            let r = b.request();
            let want = (HDD, IoOp::Read, (0x12_3456 + n) * 512, 512);
            assert_eq!((r.drive, r.op, r.offset, r.len), want);
            b.finish(&r);
            assert!(b.ide.take_irq().0);
            assert_eq!(b.ide.read(7), RDY | DSC | DRQ);
            assert!(!b.ide.take_irq().0, "reading status acknowledges");
            assert_eq!(b.data(512), [1; 512]);
        }
        assert_eq!(b.ide.read(7), RDY | DSC);
        assert!(b.ide.take_requests().is_empty());
    }

    #[test]
    fn dma_read_scatters_and_waits_for_the_host() {
        let mut b = Bench::new();
        b.ata(0xc8, 8, 2);
        b.start_dma(&[(BUFFER, 512 + 128), (BUFFER + 0x1000, 384)], true);
        let r = b.request();
        assert_eq!((r.offset, r.len), (8 * 512, 1024));
        assert_eq!(b.ide.bm_read(2, 1) as u8 & 7, BM_ACTIVE);
        b.finish(&r);
        assert_eq!(b.ide.bm_read(2, 1) as u8 & 7, BM_INT);
        assert!(b.ide.take_irq().0);
        let at = BUFFER as usize;
        assert_eq!(b.ram.bytes[at + 511..at + 513], [1, 2]);
        assert_eq!(b.ram.bytes[at + 639..at + 641], [2, 0]);
        assert_eq!(b.ram.bytes[at + 0x1000..at + 0x1180], [2; 384]);
        // The status bit is write-one-to-clear.
        b.ide.bm_write(2, 1, BM_INT.into(), &mut b.ram);
        assert_eq!(b.ide.bm_read(2, 1) as u8 & 7, 0);
    }

    #[test]
    fn dma_write_gathers() {
        let mut b = Bench::new();
        b.ram.dma_write(BUFFER, &[7; 256]);
        b.ram.dma_write(BUFFER + 0x1000, &[9; 256]);
        b.ata(0xca, 5, 1);
        b.start_dma(&[(BUFFER, 256), (BUFFER + 0x1000, 256)], false);
        let r = b.request();
        assert_eq!((r.op, r.offset, r.len), (IoOp::Write, 5 * 512, 512));
        assert_eq!((r.data[255], r.data[256]), (7, 9));
        b.ide.complete(r.id, Ok(Vec::new()), &mut b.ram);
        assert!(b.ide.take_irq().0);
        assert_eq!(b.ide.read(7), RDY | DSC);
    }

    #[test]
    fn lba48_read_uses_the_previous_register_values() {
        let mut b = Bench::new();
        b.out(6, 0xe0);
        for (reg, high, low) in [(2, 0, 1), (3, 0, 4), (4, 0, 3), (5, 0, 2)] {
            b.out(reg, high);
            b.out(reg, low);
        }
        b.out(7, 0x24);
        assert_eq!(b.request().offset, 0x02_0304 * 512);
    }

    #[test]
    fn reads_past_the_end_are_refused() {
        let mut b = Bench::new();
        b.ata(0x20, 16 << 20, 1);
        assert!(b.ide.take_requests().is_empty());
        assert_ne!(b.ide.read(7) & ERR, 0);
    }

    #[test]
    fn host_errors_reach_the_guest() {
        let mut b = Bench::new();
        b.ata(0x20, 0, 1);
        let r = b.request();
        b.ide.complete(r.id, Err(()), &mut b.ram);
        assert!(b.ide.take_irq().0);
        assert_ne!(b.ide.read(7) & ERR, 0);
        assert_eq!(b.ide.read(1), ABORTED);
    }

    #[test]
    fn a_reset_drops_the_outstanding_request() {
        let mut b = Bench::new();
        b.ata(0xc8, 0, 1);
        b.start_dma(&[(BUFFER, 512)], true);
        let r = b.request();
        b.ide.write_control(CTRL_RESET);
        b.ide.write_control(0);
        b.ide.poll();
        b.finish(&r);
        assert_eq!(b.ram.read32(BUFFER), 0, "late data is ignored");
        assert_eq!(b.ide.bm_read(2, 1) as u8 & BM_ACTIVE, 0);
        b.out(6, 0xb0);
        assert_eq!([b.ide.read(4), b.ide.read(5)], [0x14, 0xeb]);
    }

    #[test]
    fn disc_dma_read_is_fetched_in_pieces() {
        let mut b = Bench::new();
        // READ(10), 65 sectors from 16: one more than a chunk holds.
        b.packet(true, 0, &[0x28, 0, 0, 0, 0, 16, 0, 0, 65]);
        let len = 65 * 2048;
        // A length of zero means 64 KiB.
        b.start_dma(
            &[
                (BUFFER, 0),
                (BUFFER + 0x1_0000, 0),
                (BUFFER + 0x2_0000, 2048),
            ],
            true,
        );
        let r = b.request();
        assert_eq!((r.drive, r.offset, r.len), (DVD, 16 * 2048, CD_DMA_CHUNK));
        b.finish(&r);
        assert!(!b.ide.take_irq().0);
        let r = b.request();
        assert_eq!((r.offset, r.len), (80 * 2048, 2048));
        b.finish(&r);
        assert!(b.ide.take_irq().0);
        assert_eq!(b.ide.read(2) & 7, 3);
        assert_eq!(b.ide.read(7), RDY | DSC);
        assert_eq!(b.ram.bytes[(BUFFER + len - 1) as usize], 4);
    }

    #[test]
    fn disc_pio_reply_respects_the_byte_count_limit() {
        let mut b = Bench::new();
        b.packet(false, 1024, &[0x28, 0, 0, 0, 0, 1, 0, 0, 1]);
        for n in 0..2 {
            let r = b.request();
            assert_eq!((r.offset, r.len), (2048 + 1024 * n, 1024));
            b.finish(&r);
            assert_eq!([b.ide.read(4), b.ide.read(5)], [0, 4]);
            b.data(1024);
        }
        assert_eq!(b.ide.read(7), RDY | DSC);
    }

    #[test]
    fn packet_errors_leave_sense_data() {
        let mut b = Bench::new();
        b.packet(false, 2048, &[0x28, 0, 0xff, 0, 0, 0, 0, 0, 1]);
        assert_ne!(b.ide.read(7) & ERR, 0);
        b.packet(false, 18, &[0x03, 0, 0, 0, 18]);
        let sense = b.data(18);
        let want = (SENSE_ILLEGAL_REQUEST, ASC_LBA_OUT_OF_RANGE);
        assert_eq!((sense[2], sense[12]), want);
    }

    #[test]
    fn an_empty_drive_is_not_ready() {
        let mut b = Bench::new();
        b.ide = Ide::default();
        b.packet(false, 0, &[0]);
        assert_ne!(b.ide.read(7) & ERR, 0);
        assert_eq!(b.ide.read(1) >> 4, SENSE_NOT_READY);
    }
}
