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
//! y) for 200 ms. The report lists each title the kernel loaded.
//!
//! Disk images are never modified; guest writes last until exit.

use std::fs::File;
use std::io::{BufWriter, Read};
use std::process::ExitCode;

use xbox_xbox::console::{Console, parse_presses};
use xbox_xbox::disk::DiskImage;
use xbox_xbox::{DVD, HDD, IoOp, IoRequest, Machine, eeprom};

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
            "--press" => presses = parse_presses(&v).map_err(|e| format!("--press: {e}"))?,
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
    let disc_size = disks[DVD].as_ref().map_or(0, DiskImage::size);
    let mut console = Console::new(machine, disc_size, cpi);
    console.set_presses(presses);
    let mut fetching = Vec::new();
    let started = std::time::Instant::now();
    let mut mcpx_off_at = None;
    let reason = loop {
        if console.cpu.instructions() >= max {
            break "instruction budget reached".to_string();
        }
        if console.machine.traced() >= max_trace {
            break "trace limit reached".to_string();
        }
        let exit = console.run_slice();
        let now = console.machine.now_ns();
        let due = now + dvd_delay;
        fetching.extend(console.take_fetches().into_iter().map(|f| (due, f)));
        while let Some(n) = fetching.iter().position(|(t, _)| *t <= now) {
            let (_, f) = fetching.swap_remove(n);
            let mut data = vec![0; f.len as usize];
            let result = disks[DVD]
                .as_mut()
                .map_or(Err("no disc".to_string()), |d| {
                    d.read(f.offset, &mut data).map_err(|e| e.to_string())
                })
                .map_err(|e| eprintln!("disc read at {:#x}: {e}", f.offset));
            console.fetched(f, result.map(|()| data));
        }
        while let Some(r) = console.due_hdd() {
            let result = serve(&mut disks[r.drive], &r);
            let result = result.map_err(|e| eprintln!("disk {:?} at {:#x}: {e}", r.op, r.offset));
            console.hdd_done(r.id, result);
        }
        if mcpx_off_at.is_none() && console.machine.mcpx_disabled() {
            mcpx_off_at = Some(console.cpu.instructions());
        }
        if let Some(reason) = console.end_slice(exit) {
            break reason;
        }
    };
    let elapsed = started.elapsed().as_secs_f64();
    let machine = &mut console.machine;
    machine.flush_trace().map_err(|e| format!("trace: {e}"))?;
    println!("stop: {reason}");
    println!("host seconds: {elapsed:.2}");
    println!("mcpx disabled at instruction: {mcpx_off_at:?}");
    println!(
        "smc challenge response: {:02x?}",
        machine.smc_challenge_response()
    );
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
    println!("state hash: {:016x}", console.state_hash());
    print!("{}", console.report());
    println!("{}", console.cpu.dump());
    Ok(())
}
