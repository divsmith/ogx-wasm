//! Runs test programs for tools/cpu-diff/diff.py.
//!
//! stdin: repeated cases of
//!   u8 bits (16 or 32), u32 eflags, u32 regs[8], u32 end_eip, u32 code_len, code, [u8; DATA_LEN]
//! stdout: per case
//!   u32 status (0 ok, 0x100|vector exception, 2 unimplemented, 3 ran too long),
//!   u32 eip, u32 eflags, u32 regs[8], [u8; DATA_LEN]

use std::io::{Read, Write};
use xbox_x86::{Bus, CR0_PE, CR4_OSFXSR, CS, Cpu, Exit, Segment};

const CODE: usize = 0x1000;
const DATA: usize = 0x4000;
const DATA_LEN: usize = 0x2000;

struct Flat(Vec<u8>);

impl Bus for Flat {
    fn mem_read(&mut self, a: u32, size: u8) -> u32 {
        let mut v = 0;
        for i in 0..size {
            let b = self.0.get(a as usize + i as usize).copied().unwrap_or(0xFF);
            v |= u32::from(b) << (8 * i);
        }
        v
    }
    fn mem_write(&mut self, a: u32, size: u8, v: u32) {
        for i in 0..size {
            if let Some(b) = self.0.get_mut(a as usize + i as usize) {
                *b = (v >> (8 * i)) as u8;
            }
        }
    }
    fn io_read(&mut self, _: u16, _: u8) -> u32 {
        !0
    }
    fn io_write(&mut self, _: u16, _: u8, _: u32) {}
    fn tsc(&mut self) -> u64 {
        0
    }
    fn irq_pending(&mut self) -> bool {
        false
    }
    fn irq_ack(&mut self) -> u8 {
        0
    }
}

fn u32_at(r: &mut &[u8]) -> u32 {
    let (head, tail) = r.split_at(4);
    *r = tail;
    u32::from_le_bytes(head.try_into().unwrap())
}

fn main() {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).unwrap();
    let mut r = &input[..];
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut bus = Flat(vec![0; 0x10000]);
    while !r.is_empty() {
        let bits = r[0];
        r = &r[1..];
        let mut cpu = Cpu::new();
        cpu.eflags = u32_at(&mut r);
        for n in 0..8 {
            cpu.regs[n] = u32_at(&mut r);
        }
        let end = u32_at(&mut r);
        let len = u32_at(&mut r) as usize;
        bus.0.fill(0);
        bus.0[CODE..CODE + len].copy_from_slice(&r[..len]);
        r = &r[len..];
        bus.0[DATA..DATA + DATA_LEN].copy_from_slice(&r[..DATA_LEN]);
        r = &r[DATA_LEN..];

        let (limit, code_attr, data_attr) = if bits == 32 {
            (0xFFFF_FFFF, 0xC09B, 0xC093)
        } else {
            (0xFFFF, 0x009B, 0x0093)
        };
        for (i, s) in cpu.segs.iter_mut().enumerate() {
            *s = Segment {
                selector: 0,
                base: 0,
                limit,
                attr: if i == CS { code_attr } else { data_attr },
            };
        }
        if bits == 32 {
            cpu.cr0 |= CR0_PE;
        }
        cpu.cr4 |= CR4_OSFXSR;
        // No handlers: an exception escalates to shutdown with the state at the fault.
        cpu.idtr.limit = 0;
        cpu.eip = CODE as u32;

        let mut status = 3;
        let mut first = None;
        for _ in 0..5000 {
            if cpu.eip == end {
                status = 0;
                break;
            }
            let exit = cpu.run(&mut bus, 1);
            if first.is_none() {
                first = cpu.last_exception;
            }
            match exit {
                Exit::Budget => {}
                Exit::Unimplemented { what, .. } => {
                    eprintln!("unimplemented: {what}");
                    status = 2;
                    break;
                }
                _ => break,
            }
        }
        if let Some((v, _, _)) = first {
            status = 0x100 | u32::from(v);
        }
        for v in [status, cpu.eip, cpu.eflags].into_iter().chain(cpu.regs) {
            out.write_all(&v.to_le_bytes()).unwrap();
        }
        out.write_all(&bus.0[DATA..DATA + DATA_LEN]).unwrap();
    }
}
