//! The machine, its CPU and the disc cache, run in slices on behalf of a host.
//!
//! For each slice the host calls [`Console::run_slice`], carries out
//! [`Console::take_fetches`] (now or later) and [`Console::due_hdd`], and then
//! calls [`Console::end_slice`].

use xbox_x86::{Cpu, Exit};
use xbox_xbe::Header;

use crate::readahead::{Fetch, ReadAhead};
use crate::{DVD, GamepadState, IoOp, IoRequest, Machine};

/// Instructions per slice. Interrupts and completions are delivered between slices.
pub const SLICE: u64 = 256;
/// Virtual time a hard disk request takes.
const HDD_DELAY_NS: u64 = 200_000;
/// The same for the DVD when the data is in the read-ahead cache.
const DVD_HIT_NS: u64 = 200_000;
/// Slices between looks at which title is loaded.
const TITLE_CHECK: u64 = 1024;
const PRESS_NS: u64 = 200_000_000;
/// Where every retail title is loaded.
const XBE_BASE: u32 = 0x10000;
/// Virtual milliseconds without an interrupt before a halted CPU counts as stuck.
const MAX_IDLE_MS: u32 = 2000;

/// A title the kernel has loaded.
pub struct Title {
    pub header: Header,
    pub loaded_at_instruction: u64,
    pub loaded_at_ns: u64,
    /// Slices that ended inside its image.
    pub slices: u64,
}

/// A scheduled button press: (virtual time in ns, input while it is held).
pub type Press = (u64, GamepadState);

/// Parse `<button>@<virtual ms>,...`. Each press lasts 200 ms.
pub fn parse_presses(list: &str) -> Result<Vec<Press>, String> {
    const DIGITAL: [&str; 6] = ["up", "down", "left", "right", "start", "back"];
    const ANALOG: [&str; 4] = ["a", "b", "x", "y"];
    list.split(',')
        .map(|item| {
            let (button, ms) = item
                .split_once('@')
                .ok_or_else(|| format!("{item}: expected <button>@<ms>"))?;
            let ms: u64 = ms.parse().map_err(|e| format!("{item}: {e}"))?;
            let mut state = GamepadState::default();
            if let Some(n) = DIGITAL.iter().position(|b| *b == button) {
                state.buttons = 1 << n;
            } else if let Some(n) = ANALOG.iter().position(|b| *b == button) {
                state.analog[n] = 0xff;
            } else {
                return Err(format!("unknown button {button}"));
            }
            Ok((ms.saturating_mul(1_000_000), state))
        })
        .collect()
}

pub struct Console {
    pub cpu: Cpu,
    pub machine: Machine,
    /// 733 MHz cycles of virtual time per instruction.
    cpi: u64,
    cache: ReadAhead,
    hdd: Vec<(u64, IoRequest)>,
    /// Disc reads under way, with their start.
    asked: Vec<(u32, u64)>,
    /// Disc reads with data, and when the guest may have it.
    finished: Vec<(u64, u32, Result<Vec<u8>, ()>)>,
    /// Delay the guest saw for each disc read, in ns.
    disc_waits: Vec<u64>,
    presses: Vec<Press>,
    held: GamepadState,
    slices: u64,
    titles: Vec<Title>,
    /// The last of `titles` is still loaded.
    title_loaded: bool,
    idle_ms: u32,
}

impl Console {
    /// `disc_size` is zero without a disc.
    pub fn new(machine: Machine, disc_size: u64, cpi: u64) -> Self {
        Console {
            cpu: Cpu::new(),
            machine,
            cpi,
            cache: ReadAhead::new(disc_size),
            hdd: Vec::new(),
            asked: Vec::new(),
            finished: Vec::new(),
            disc_waits: Vec::new(),
            presses: Vec::new(),
            held: GamepadState::default(),
            slices: 0,
            titles: Vec::new(),
            title_loaded: false,
            idle_ms: 0,
        }
    }

    /// Hold these buttons on the first gamepad at the given virtual times.
    pub fn set_presses(&mut self, presses: Vec<Press>) {
        self.presses = presses;
    }

    pub fn titles(&self) -> &[Title] {
        &self.titles
    }

    /// Reads served at once, and reads that had to wait for the host.
    pub fn disc_stats(&self) -> (u64, u64) {
        self.cache.stats()
    }

    pub fn disc_waits(&self) -> &[u64] {
        &self.disc_waits
    }

    /// FNV-1a over the registers and RAM, to compare two runs.
    pub fn state_hash(&self) -> u64 {
        let dump = self.cpu.dump();
        let bytes = dump.as_bytes().iter().chain(self.machine.ram());
        bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
        })
    }

    pub fn run_slice(&mut self) -> Exit {
        let before = self.cpu.instructions();
        let exit = self.cpu.run(&mut self.machine, SLICE);
        let ran = self.cpu.instructions() - before;
        self.machine.advance(ran * self.cpi * 1000 / 733);
        let now = self.machine.now_ns();
        self.press(now);
        self.slices += 1;
        if self.slices.is_multiple_of(TITLE_CHECK) {
            self.check_title(now);
        }
        if self.title_loaded
            && let Some(t) = self.titles.last_mut()
        {
            let at = self.cpu.eip.wrapping_sub(t.header.base);
            t.slices += u64::from(at < t.header.image_size);
        }
        for r in self.machine.take_io_requests() {
            if r.drive == DVD && r.op == IoOp::Read {
                self.asked.push((r.id, now));
                self.cache.read(r.id, r.offset, r.len);
            } else {
                self.hdd.push((now + HDD_DELAY_NS, r));
            }
        }
        exit
    }

    fn press(&mut self, now: u64) {
        let input = self
            .presses
            .iter()
            .find(|(at, _)| (*at..at.saturating_add(PRESS_NS)).contains(&now))
            .map_or_else(GamepadState::default, |(_, state)| *state);
        if input != self.held {
            self.held = input;
            self.machine.set_gamepad(0, input);
        }
    }

    fn check_title(&mut self, now: u64) {
        let page = self.cpu.translate_debug(&mut self.machine, XBE_BASE);
        let found = page.and_then(|p| {
            let p = p as usize;
            Header::parse(self.machine.ram().get(p..p + 0x1000)?)
        });
        let current = self.titles.last().filter(|_| self.title_loaded);
        if found.as_ref() == current.map(|t| &t.header) {
            return;
        }
        self.title_loaded = found.is_some();
        self.titles.extend(found.map(|header| Title {
            header,
            loaded_at_instruction: self.cpu.instructions(),
            loaded_at_ns: now,
            slices: 0,
        }));
    }

    /// Disc data the host should read, most urgent first.
    pub fn take_fetches(&mut self) -> Vec<Fetch> {
        self.cache.take_fetches()
    }

    pub fn fetched(&mut self, fetch: Fetch, result: Result<Vec<u8>, ()>) {
        self.cache.fetched(fetch, result);
    }

    /// A disk request to carry out now and report to [`Console::hdd_done`].
    pub fn due_hdd(&mut self) -> Option<IoRequest> {
        let now = self.machine.now_ns();
        let n = self.hdd.iter().position(|(t, _)| *t <= now)?;
        Some(self.hdd.swap_remove(n).1)
    }

    pub fn hdd_done(&mut self, id: u32, result: Result<Vec<u8>, ()>) {
        self.machine.io_complete(id, result);
    }

    /// Deliver disc data and account for an idle CPU. Returns why the machine
    /// cannot go on, if it cannot.
    pub fn end_slice(&mut self, exit: Exit) -> Option<String> {
        let now = self.machine.now_ns();
        for (id, result) in self.cache.take_ready() {
            let Some(n) = self.asked.iter().position(|(i, _)| *i == id) else {
                continue;
            };
            let (_, start) = self.asked.swap_remove(n);
            let at = now.max(start + DVD_HIT_NS);
            self.disc_waits.push(at - start);
            self.finished.push((at, id, result));
        }
        while let Some(n) = self.finished.iter().position(|(t, ..)| *t <= now) {
            let (_, id, result) = self.finished.swap_remove(n);
            self.machine.io_complete(id, result);
        }
        match exit {
            Exit::Budget => self.idle_ms = 0,
            Exit::Halted => {
                self.machine.advance(1_000_000);
                self.idle_ms += 1;
                if self.idle_ms > MAX_IDLE_MS {
                    return Some("halted for 2 s of virtual time".to_string());
                }
            }
            Exit::Shutdown => return Some("triple fault".to_string()),
            Exit::Unimplemented { eip, cs, what } => {
                return Some(format!("unimplemented at {cs:04x}:{eip:08x}: {what}"));
            }
        }
        None
    }

    /// Progress so far, one fact per line.
    pub fn report(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        for t in &self.titles {
            let _ = writeln!(
                s,
                "title {:08x} \"{}\": loaded at instruction {}, virtual ms {}; \
                 {} slices ended in its code",
                t.header.title_id,
                t.header.title,
                t.loaded_at_instruction,
                t.loaded_at_ns / 1_000_000,
                t.slices
            );
        }
        let _ = writeln!(s, "instructions: {}", self.cpu.instructions());
        let _ = writeln!(s, "virtual ms: {}", self.machine.now_ns() / 1_000_000);
        let gpu = self.machine.nv2a();
        let (commands, error) = gpu.fifo_state();
        let flips = gpu.flips();
        let _ = writeln!(
            s,
            "gpu: {commands} commands, {flips} flips, error {error:?}"
        );
        if !self.disc_waits.is_empty() {
            let mut waits = self.disc_waits.clone();
            waits.sort_unstable();
            let at = |q: usize| waits[(waits.len() - 1) * q / 100] as f64 / 1e6;
            let (hits, misses) = self.disc_stats();
            let _ = writeln!(
                s,
                "disc reads: {} ({hits} cached, {misses} waited); delay seen by the guest, ms: \
                 p50 {:.2} p95 {:.2} max {:.2}, total {:.1}",
                waits.len(),
                at(50),
                at(95),
                at(100),
                waits.iter().sum::<u64>() as f64 / 1e6
            );
        }
        let _ = writeln!(s, "serial bytes: {}", self.machine.serial_output().len());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_are_parsed() {
        let p = parse_presses("a@5,start@7").unwrap();
        assert_eq!((p[0].0, p[0].1.analog[0]), (5_000_000, 0xff));
        assert_eq!((p[1].0, p[1].1.buttons), (7_000_000, 1 << 4));
        assert!(parse_presses("a").is_err());
        assert!(parse_presses("turbo@1").is_err());
        assert!(parse_presses("a@soon").is_err());
    }

    #[test]
    fn stuck_cpu_is_reported() {
        // CLI; HLT at the reset vector.
        let mut bios = vec![0xf4; 0x10000];
        bios[0xfff0] = 0xfa;
        let mut mcpx = vec![0xf4; crate::MCPX_SIZE];
        mcpx[0x1f0] = 0xfa;
        let mut c = Console::new(Machine::new(&mcpx, &bios).unwrap(), 0, 1);
        let reason = (0..3000).find_map(|_| {
            let exit = c.run_slice();
            c.end_slice(exit)
        });
        assert_eq!(reason.as_deref(), Some("halted for 2 s of virtual time"));
    }
}
