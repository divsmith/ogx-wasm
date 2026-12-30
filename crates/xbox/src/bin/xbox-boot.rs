//! Native boot runner: run the ROMs on the interpreter and write the access trace.
//!
//! xbox-boot --mcpx <file> --bios <file> [--trace <file>] [--max <instructions>]

use std::fs::File;
use std::io::BufWriter;
use std::process::ExitCode;

use xbox_x86::{Cpu, Exit};
use xbox_xbox::Machine;

const SLICE: u64 = 256;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let (mut mcpx, mut bios, mut trace, mut max) = (None, None, None, 200_000_000u64);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let v = args.next().ok_or_else(|| format!("{a} needs a value"))?;
        match a.as_str() {
            "--mcpx" => mcpx = Some(v),
            "--bios" => bios = Some(v),
            "--trace" => trace = Some(v),
            "--max" => max = v.parse().map_err(|e| format!("--max: {e}"))?,
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let read = |p: Option<String>, name: &str| {
        let p = p.ok_or_else(|| format!("{name} is required"))?;
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    };
    let mut machine =
        Machine::new(&read(mcpx, "--mcpx")?, &read(bios, "--bios")?).map_err(|e| e.to_string())?;
    if let Some(p) = trace {
        let f = File::create(&p).map_err(|e| format!("{p}: {e}"))?;
        machine.set_trace(Box::new(BufWriter::new(f)));
    }
    let mut cpu = Cpu::new();
    let started = std::time::Instant::now();
    let mut mcpx_off_at = None;
    let mut idle_ms = 0u32;
    let reason = loop {
        if cpu.instructions() >= max {
            break "instruction budget reached".to_string();
        }
        let before = cpu.instructions();
        let exit = cpu.run(&mut machine, SLICE);
        let ran = cpu.instructions() - before;
        // One instruction per 733 MHz cycle of virtual time.
        machine.advance(ran * 1000 / 733);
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
    println!("stop: {reason}");
    println!("instructions: {}", cpu.instructions());
    println!("host seconds: {:.2}", started.elapsed().as_secs_f64());
    println!("virtual ms: {}", machine.now_ns() / 1_000_000);
    println!("mcpx disabled at instruction: {mcpx_off_at:?}");
    println!(
        "smc challenge response: {:02x?}",
        machine.smc_challenge_response()
    );
    println!("serial bytes: {}", machine.serial_output().len());
    println!("unhandled (op, address) pairs: {}", machine.unhandled.len());
    for ((op, addr), n) in machine.unhandled.iter().take(40) {
        println!("  {op} {addr:08x} x{n}");
    }
    println!("{}", cpu.dump());
    Ok(())
}
