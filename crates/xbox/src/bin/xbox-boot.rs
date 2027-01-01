//! Native boot runner: run the ROMs on the interpreter and write the access trace.
//!
//! xbox-boot --mcpx <file> --bios <file> [--eeprom <file>] [--hdd <raw|qcow2>]
//!           [--dvd <xiso>] [--time <unix seconds>] [--trace <file>]
//!           [--max <instructions>] [--max-trace <lines>]
//!           [--cpi <cycles per instruction>] [--gamepad 1]
//!           [--dvd-delay-us <host latency of a disc fetch>]
//!           [--press <button>@<virtual ms>,...] [--serial <file>]
//!           [--dump-ram <file>]
//!
//! --press holds a gamepad button (up, down, left, right, start, back, a, b, x,
//! y) for 200 ms. Each title is reported when the kernel has loaded it.
//!
//! Disk images are never modified; guest writes last until exit.

use std::fs::File;
use std::io::{BufWriter, Read};
use std::process::ExitCode;

use xbox_x86::{Cpu, Exit};
use xbox_xbe::Header;
use xbox_xbox::disk::DiskImage;
use xbox_xbox::readahead::ReadAhead;
use xbox_xbox::{DVD, GamepadState, HDD, IoOp, IoRequest, Machine, eeprom};

const SLICE: u64 = 256;
/// Slices between looks at which title is loaded.
const TITLE_CHECK: u64 = 1024;
const PRESS_NS: u64 = 200_000_000;
/// Where every retail title is loaded.
const XBE_BASE: u32 = 0x10000;
/// Virtual time a disk request takes.
const HDD_DELAY_NS: u64 = 200_000;
/// The same for the DVD when the data is in the read-ahead cache.
const DVD_HIT_NS: u64 = 200_000;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve(disk: &mut Option<DiskImage<File>>, r: &IoRequest) -> Result<Vec<u8>, String> {
    let d = disk.as_mut().ok_or("no image in this drive")?;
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

/// A scheduled button press: (virtual time in ns, input while it is held).
type Press = (u64, GamepadState);

fn parse_presses(list: &str) -> Result<Vec<Press>, String> {
    const DIGITAL: [&str; 6] = ["up", "down", "left", "right", "start", "back"];
    const ANALOG: [&str; 4] = ["a", "b", "x", "y"];
    list.split(',')
        .map(|item| {
            let (button, ms) = item
                .split_once('@')
                .ok_or_else(|| format!("--press: {item}: expected <button>@<ms>"))?;
            let ms: u64 = ms.parse().map_err(|e| format!("--press: {item}: {e}"))?;
            let mut state = GamepadState::default();
            if let Some(n) = DIGITAL.iter().position(|b| *b == button) {
                state.buttons = 1 << n;
            } else if let Some(n) = ANALOG.iter().position(|b| *b == button) {
                state.analog[n] = 0xff;
            } else {
                return Err(format!("--press: unknown button {button}"));
            }
            Ok((ms * 1_000_000, state))
        })
        .collect()
}

fn report_title(title: Option<(Header, u64)>) {
    if let Some((h, inside)) = title {
        println!(
            "title {:08x} \"{}\": {inside} slices ended in its code",
            h.title_id, h.title
        );
    }
}

/// The title in guest memory, if its header page is mapped.
fn loaded_title(cpu: &Cpu, machine: &mut Machine) -> Option<Header> {
    let at = cpu.translate_debug(machine, XBE_BASE)? as usize;
    Header::parse(machine.ram().get(at..at + 0x1000)?)
}

fn run() -> Result<(), String> {
    let (mut eeprom_path, mut hdd, mut dvd, mut time) = (None, None, None, None);
    let (mut mcpx, mut bios, mut trace, mut max) = (None, None, None, 200_000_000u64);
    let mut gamepad = false;
    let mut presses = Vec::new();
    let mut serial = None;
    let mut ram_dump = None;
    // Virtual time the host takes to fetch disc data.
    let mut dvd_delay = 1_000_000;
    // 733 MHz cycles of virtual time per instruction.
    let mut cpi = 1u64;
    let mut max_trace = u64::MAX;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let v = args.next().ok_or_else(|| format!("{a} needs a value"))?;
        match a.as_str() {
            "--mcpx" => mcpx = Some(v),
            "--bios" => bios = Some(v),
            "--eeprom" => eeprom_path = Some(v),
            "--hdd" => hdd = Some(v),
            "--dvd" => dvd = Some(v),
            "--time" => time = Some(v.parse::<i64>().map_err(|e| format!("--time: {e}"))?),
            "--trace" => trace = Some(v),
            "--max" => max = v.parse().map_err(|e| format!("--max: {e}"))?,
            "--gamepad" => gamepad = v == "1",
            "--press" => presses = parse_presses(&v)?,
            "--serial" => serial = Some(v),
            "--dump-ram" => ram_dump = Some(v),
            "--dvd-delay-us" => {
                dvd_delay = 1000
                    * v.parse::<u64>()
                        .map_err(|e| format!("--dvd-delay-us: {e}"))?;
            }
            "--cpi" => cpi = v.parse().map_err(|e| format!("--cpi: {e}"))?,
            "--max-trace" => max_trace = v.parse().map_err(|e| format!("--max-trace: {e}"))?,
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let read = |p: Option<String>, name: &str| {
        let p = p.ok_or_else(|| format!("{name} is required"))?;
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    };
    let mut machine =
        Machine::new(&read(mcpx, "--mcpx")?, &read(bios, "--bios")?).map_err(|e| e.to_string())?;
    let image = match eeprom_path {
        Some(p) => std::fs::read(&p)
            .map_err(|e| format!("{p}: {e}"))?
            .try_into()
            .map_err(|_| format!("{p}: an EEPROM image is {} bytes", eeprom::SIZE))?,
        None => {
            let mut random = [0u8; 55];
            File::open("/dev/urandom")
                .and_then(|mut f| f.read_exact(&mut random))
                .map_err(|e| format!("/dev/urandom: {e}"))?;
            eeprom::generate(&random)
        }
    };
    if !eeprom::is_valid(&image) {
        eprintln!("warning: EEPROM checksums do not match");
    }
    machine.set_eeprom(&image);
    machine.set_wall_clock(time.unwrap_or_else(|| {
        std::time::UNIX_EPOCH
            .elapsed()
            .map_or(0, |d| d.as_secs() as i64)
    }));
    let open = |p: Option<String>| {
        p.map(|p| {
            File::open(&p)
                .and_then(DiskImage::open)
                .map_err(|e| format!("{p}: {e}"))
        })
        .transpose()
    };
    let mut disks = [open(hdd)?, open(dvd)?];
    if let Some(d) = &disks[HDD] {
        machine.attach_hdd(d.size());
    }
    if let Some(d) = &disks[DVD] {
        machine.insert_disc(d.size());
    }
    machine.connect_gamepad(0, gamepad || !presses.is_empty());
    if let Some(p) = trace {
        let f = File::create(&p).map_err(|e| format!("{p}: {e}"))?;
        machine.set_trace(Box::new(BufWriter::new(f)));
    }
    let mut in_flight = Vec::new();
    let mut cache = ReadAhead::new(disks[DVD].as_ref().map_or(0, DiskImage::size));
    let mut fetching = Vec::new();
    // Disc reads under way, with their start; then the delay of each finished one.
    let mut asked = Vec::new();
    let mut waits = Vec::new();
    let mut finished = Vec::new();
    let mut cpu = Cpu::new();
    let started = std::time::Instant::now();
    let mut mcpx_off_at = None;
    let mut idle_ms = 0u32;
    let mut held = GamepadState::default();
    let mut slices = 0u64;
    // The loaded title, and the slices that ended inside its image.
    let mut title: Option<(Header, u64)> = None;
    let reason = loop {
        if cpu.instructions() >= max {
            break "instruction budget reached".to_string();
        }
        if machine.traced() >= max_trace {
            break "trace limit reached".to_string();
        }
        let before = cpu.instructions();
        let exit = cpu.run(&mut machine, SLICE);
        let ran = cpu.instructions() - before;
        machine.advance(ran * cpi * 1000 / 733);
        let now = machine.now_ns();
        let input = presses
            .iter()
            .find(|(at, _)| (*at..*at + PRESS_NS).contains(&now))
            .map_or_else(GamepadState::default, |(_, state)| *state);
        if input != held {
            held = input;
            machine.set_gamepad(0, input);
        }
        slices += 1;
        if slices.is_multiple_of(TITLE_CHECK) {
            let found = loaded_title(&cpu, &mut machine);
            if found.as_ref() != title.as_ref().map(|(h, _)| h) {
                report_title(title.take());
                if let Some(h) = &found {
                    println!(
                        "title {:08x} \"{}\" loaded: instruction {}, virtual ms {}",
                        h.title_id,
                        h.title,
                        cpu.instructions(),
                        now / 1_000_000
                    );
                }
                title = found.map(|h| (h, 0));
            }
        }
        if let Some((h, inside)) = &mut title {
            *inside += u64::from(cpu.eip.wrapping_sub(h.base) < h.image_size);
        }
        for r in machine.take_io_requests() {
            if r.drive == DVD && r.op == IoOp::Read {
                asked.push((r.id, now));
                cache.read(r.id, r.offset, r.len);
            } else {
                in_flight.push((now + HDD_DELAY_NS, r));
            }
        }
        fetching.extend(
            cache
                .take_fetches()
                .into_iter()
                .map(|f| (now + dvd_delay, f)),
        );
        while let Some(n) = fetching.iter().position(|(t, _)| *t <= now) {
            let (_, f) = fetching.swap_remove(n);
            let mut data = vec![0; f.len as usize];
            let result = disks[DVD]
                .as_mut()
                .map_or(Err("no disc".to_string()), |d| {
                    d.read(f.offset, &mut data).map_err(|e| e.to_string())
                })
                .map_err(|e| eprintln!("disc read at {:#x}: {e}", f.offset));
            cache.fetched(f, result.map(|()| data));
        }
        for (id, result) in cache.take_ready() {
            let Some(n) = asked.iter().position(|(i, _)| *i == id) else {
                continue;
            };
            let (_, start) = asked.swap_remove(n);
            let at = now.max(start + DVD_HIT_NS);
            waits.push(at - start);
            finished.push((at, id, result));
        }
        while let Some(n) = finished.iter().position(|(t, ..)| *t <= now) {
            let (_, id, result) = finished.swap_remove(n);
            machine.io_complete(id, result);
        }
        while let Some(n) = in_flight.iter().position(|(t, _)| *t <= now) {
            let (_, r) = in_flight.swap_remove(n);
            let result = serve(&mut disks[r.drive], &r);
            let result = result.map_err(|e| eprintln!("disk {:?} at {:#x}: {e}", r.op, r.offset));
            machine.io_complete(r.id, result);
        }
        if mcpx_off_at.is_none() && machine.mcpx_disabled() {
            mcpx_off_at = Some(cpu.instructions());
        }
        match exit {
            Exit::Budget => idle_ms = 0,
            Exit::Halted => {
                machine.advance(1_000_000);
                idle_ms += 1;
                if idle_ms > 2000 {
                    break "halted for 2 s of virtual time".to_string();
                }
            }
            Exit::Shutdown => break "triple fault".to_string(),
            Exit::Unimplemented { eip, cs, what } => {
                break format!("unimplemented at {cs:04x}:{eip:08x}: {what}");
            }
        }
    };
    machine.flush_trace().map_err(|e| format!("trace: {e}"))?;
    report_title(title);
    println!("stop: {reason}");
    println!("instructions: {}", cpu.instructions());
    println!("host seconds: {:.2}", started.elapsed().as_secs_f64());
    println!("virtual ms: {}", machine.now_ns() / 1_000_000);
    println!("mcpx disabled at instruction: {mcpx_off_at:?}");
    println!(
        "smc challenge response: {:02x?}",
        machine.smc_challenge_response()
    );
    let gpu = machine.nv2a();
    let (commands, error) = gpu.fifo_state();
    println!(
        "gpu: {commands} commands, {} flips, error {error:?}",
        gpu.flips()
    );
    if !waits.is_empty() {
        waits.sort_unstable();
        let at = |q: usize| waits[(waits.len() - 1) * q / 100] as f64 / 1e6;
        let (hits, misses) = cache.stats();
        println!(
            "disc reads: {} ({hits} cached, {misses} waited); delay seen by the guest, ms: \
             p50 {:.2} p95 {:.2} max {:.2}, total {:.1}",
            waits.len(),
            at(50),
            at(95),
            at(100),
            waits.iter().sum::<u64>() as f64 / 1e6
        );
    }
    println!("serial bytes: {}", machine.serial_output().len());
    if let Some(p) = serial {
        std::fs::write(&p, machine.serial_output()).map_err(|e| format!("{p}: {e}"))?;
    }
    if let Some(p) = ram_dump {
        std::fs::write(&p, machine.ram()).map_err(|e| format!("{p}: {e}"))?;
    }
    println!("unhandled (op, address) pairs: {}", machine.unhandled.len());
    for ((op, addr), n) in machine.unhandled.iter().take(40) {
        println!("  {op} {addr:08x} x{n}");
    }
    println!("{}", cpu.dump());
    Ok(())
}
