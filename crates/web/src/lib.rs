//! WASM interface used by `web/src/machine-worker.ts`. Plain C ABI, no
//! generated glue. Byte offsets are `f64`, exact up to 2^53.
#![cfg(target_arch = "wasm32")]

use std::io::{self, Read, Seek, SeekFrom};
use std::slice;

use xbox_xbox::console::{Console, parse_presses};
use xbox_xbox::disk::DiskImage;
use xbox_xbox::readahead::Fetch;
use xbox_xbox::{HDD, IoOp, IoRequest, MCPX_SIZE, Machine, eeprom};

#[link(wasm_import_module = "host")]
unsafe extern "C" {
    /// Fill `len` bytes at `to` from the hard disk image; zero on failure.
    fn hdd_read(offset: f64, to: *mut u8, len: usize) -> u32;
    fn log(text: *const u8, len: usize);
}

fn say(text: &str) {
    // SAFETY: the host only reads the given range during the call.
    unsafe { log(text.as_ptr(), text.len()) }
}

/// The user's hard disk image, read through the host.
struct HostFile {
    at: u64,
    size: u64,
}

impl Read for HostFile {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = out.len().min(self.size.saturating_sub(self.at) as usize);
        // SAFETY: the host writes `n` bytes, which fit in `out`.
        if n != 0 && unsafe { hdd_read(self.at as f64, out.as_mut_ptr(), n) } == 0 {
            return Err(io::Error::other("the host could not read the file"));
        }
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for HostFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

pub struct App {
    console: Console,
    hdd: Option<DiskImage<HostFile>>,
    /// Stop after this many instructions.
    limit: u64,
    fetches: Vec<Fetch>,
    stopped: Option<String>,
    text: String,
}

fn serve(hdd: &mut Option<DiskImage<HostFile>>, r: &IoRequest) -> Result<Vec<u8>, String> {
    let disk = hdd.as_mut().filter(|_| r.drive == HDD);
    let d = disk.ok_or("no image in this drive")?;
    let mut data = Vec::new();
    match r.op {
        IoOp::Flush => Ok(()),
        IoOp::Write => d.write(r.offset, &r.data),
        IoOp::Read => {
            data.resize(r.len as usize, 0);
            d.read(r.offset, &mut data)
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(data)
}

/// Memory for the host to fill. Passing it to a function that says so, or to
/// [`release`], gives it back.
#[unsafe(no_mangle)]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
}

/// # Safety
/// `at` and `len` must come from one call of [`reserve`], not yet given back.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn release(at: *mut u8, len: usize) {
    // SAFETY: as the caller promises, this is the box leaked by `reserve`.
    drop(unsafe { Box::from_raw(slice::from_raw_parts_mut(at, len)) });
}

struct Setup<'a> {
    roms: &'a [u8],
    eeprom: &'a [u8],
    presses: &'a [u8],
    hdd: u64,
    disc: u64,
    time: i64,
    cpi: u64,
    limit: u64,
}

fn start(s: Setup) -> Result<App, String> {
    let (mcpx, bios) = s.roms.split_at_checked(MCPX_SIZE).ok_or("no ROMs")?;
    let mut machine = Machine::new(mcpx, bios).map_err(|e| e.to_string())?;
    let image = if let Ok(random) = s.eeprom.try_into() {
        eeprom::generate(random)
    } else {
        let image = s.eeprom.try_into();
        image.map_err(|_| format!("an EEPROM image is {} bytes", eeprom::SIZE))?
    };
    machine.set_eeprom(&image);
    machine.set_wall_clock(s.time);
    let hdd = (s.hdd != 0)
        .then(|| DiskImage::open(HostFile { at: 0, size: s.hdd }))
        .transpose()
        .map_err(|e| format!("hard disk image: {e}"))?;
    if let Some(d) = &hdd {
        machine.attach_hdd(d.size());
    }
    if s.disc != 0 {
        machine.insert_disc(s.disc);
    }
    machine.connect_gamepad(0, true);
    let mut console = Console::new(machine, s.disc, s.cpi);
    if !s.presses.is_empty() {
        let list = std::str::from_utf8(s.presses).map_err(|e| e.to_string())?;
        console.set_presses(parse_presses(list)?);
    }
    Ok(App {
        console,
        hdd,
        limit: s.limit,
        fetches: Vec::new(),
        stopped: None,
        text: String::new(),
    })
}

/// Build a machine; null on failure, with the reason logged. `roms` is the MCPX
/// ROM followed by the BIOS. `eeprom` is an image, or 55 random bytes to
/// generate one from. A size of zero means no such drive image.
///
/// # Safety
/// The three pointers must be valid for their lengths.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn create(
    roms: *const u8,
    roms_len: usize,
    eeprom: *const u8,
    eeprom_len: usize,
    presses: *const u8,
    presses_len: usize,
    hdd: f64,
    disc: f64,
    time: f64,
    cpi: u32,
    limit: f64,
) -> *mut App {
    std::panic::set_hook(Box::new(|info| say(&info.to_string())));
    // SAFETY: as the caller promises.
    let setup = unsafe {
        Setup {
            roms: slice::from_raw_parts(roms, roms_len),
            eeprom: slice::from_raw_parts(eeprom, eeprom_len),
            presses: slice::from_raw_parts(presses, presses_len),
            hdd: hdd as u64,
            disc: disc as u64,
            time: time as i64,
            cpi: cpi.into(),
            limit: limit as u64,
        }
    };
    match start(setup) {
        Ok(app) => Box::into_raw(Box::new(app)),
        Err(e) => {
            say(&e);
            std::ptr::null_mut()
        }
    }
}

/// Run up to `slices` slices. Returns 1 once the machine has stopped.
#[unsafe(no_mangle)]
pub extern "C" fn run_slices(app: &mut App, slices: u32) -> u32 {
    for _ in 0..slices {
        if app.stopped.is_some() {
            break;
        }
        if app.console.cpu.instructions() >= app.limit {
            app.stopped = Some("instruction budget reached".to_string());
            break;
        }
        let exit = app.console.run_slice();
        app.fetches.extend(app.console.take_fetches());
        while let Some(r) = app.console.due_hdd() {
            let result = serve(&mut app.hdd, &r);
            let result =
                result.map_err(|e| say(&format!("disk {:?} at {:#x}: {e}", r.op, r.offset)));
            app.console.hdd_done(r.id, result);
        }
        app.stopped = app.console.end_slice(exit);
    }
    app.stopped.is_some().into()
}

/// Length of the next disc range to read, or 0. See [`fetch_offset`] and
/// [`fetch_done`].
#[unsafe(no_mangle)]
pub extern "C" fn fetch_len(app: &App) -> u32 {
    app.fetches.first().map_or(0, |f| f.len)
}

/// Offset of that range; takes it off the queue.
#[unsafe(no_mangle)]
pub extern "C" fn fetch_offset(app: &mut App) -> f64 {
    app.fetches.remove(0).offset as f64
}

/// Hand over disc data in a buffer from [`reserve`], which this frees. A null
/// buffer reports that the read failed.
///
/// # Safety
/// `data` must be null or come from `reserve(len)`, not yet given back.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fetch_done(app: &mut App, offset: f64, data: *mut u8, len: u32) {
    let result = if data.is_null() {
        Err(())
    } else {
        // SAFETY: as the caller promises, this is the box leaked by `reserve`.
        let data = unsafe { Box::from_raw(slice::from_raw_parts_mut(data, len as usize)) };
        Ok(data.into_vec())
    };
    let offset = offset as u64;
    app.console.fetched(Fetch { offset, len }, result);
}

#[unsafe(no_mangle)]
pub extern "C" fn instructions(app: &App) -> f64 {
    app.console.cpu.instructions() as f64
}

#[unsafe(no_mangle)]
pub extern "C" fn virtual_ns(app: &App) -> f64 {
    app.console.machine.now_ns() as f64
}

/// Write a progress report (with the state hash once stopped) and return its
/// length; [`text`] is its address.
#[unsafe(no_mangle)]
pub extern "C" fn report(app: &mut App) -> usize {
    app.text = app.console.report();
    if let Some(reason) = &app.stopped {
        let hash = app.console.state_hash();
        app.text = format!("stop: {reason}\nstate hash: {hash:016x}\n{}", app.text);
    }
    app.text.len()
}

/// Copy the serial output to the text buffer and return its length.
#[unsafe(no_mangle)]
pub extern "C" fn serial(app: &mut App) -> usize {
    app.text = String::from_utf8_lossy(app.console.machine.serial_output()).into_owned();
    app.text.len()
}

#[unsafe(no_mangle)]
pub extern "C" fn text(app: &App) -> *const u8 {
    app.text.as_ptr()
}
