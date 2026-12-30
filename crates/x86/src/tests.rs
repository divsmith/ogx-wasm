use crate::flags::*;
use crate::*;

const RAM: usize = 0x80_0000;
const ROM_BASE: u32 = 0xFFFF_0000;

struct Machine {
    ram: Vec<u8>,
    rom: Vec<u8>,
    irq: Option<u8>,
    out: Vec<(u16, u32)>,
}

impl Machine {
    fn new() -> Self {
        Machine {
            ram: vec![0; RAM],
            rom: vec![0xF4; 0x10000],
            irq: None,
            out: Vec::new(),
        }
    }
    fn byte(&mut self, a: u32) -> Option<&mut u8> {
        if a >= ROM_BASE {
            self.rom.get_mut((a - ROM_BASE) as usize)
        } else {
            self.ram.get_mut(a as usize)
        }
    }
    fn put(&mut self, a: u32, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            *self.byte(a + i as u32).unwrap() = b;
        }
    }
    fn put32(&mut self, a: u32, v: u32) {
        self.put(a, &v.to_le_bytes());
    }
    fn get32(&mut self, a: u32) -> u32 {
        self.mem_read(a, 4)
    }
}

impl Bus for Machine {
    fn mem_read(&mut self, a: u32, size: u8) -> u32 {
        (0..size).fold(0, |v, i| {
            v | u32::from(self.byte(a + u32::from(i)).map_or(0xFF, |b| *b)) << (8 * i)
        })
    }
    fn mem_write(&mut self, a: u32, size: u8, v: u32) {
        for i in 0..size {
            if let Some(b) = self.byte(a + u32::from(i)) {
                *b = (v >> (8 * i)) as u8;
            }
        }
    }
    fn io_read(&mut self, _: u16, _: u8) -> u32 {
        !0
    }
    fn io_write(&mut self, port: u16, _: u8, v: u32) {
        self.out.push((port, v));
    }
    fn tsc(&mut self) -> u64 {
        0x1_2345_6789
    }
    fn irq_pending(&mut self) -> bool {
        self.irq.is_some()
    }
    fn irq_ack(&mut self) -> u8 {
        self.irq.take().unwrap()
    }
}

const GDT: u32 = 0x1000;
const IDT: u32 = 0x2000;
const TSS_BASE: u32 = 0x3000;
const HANDLERS: u32 = 0x4000;
const CODE: u32 = 0x1_0000;
const STACK: u32 = 0x2_0000;

const KCODE: u16 = 0x08;
const KDATA: u16 = 0x10;
const UCODE: u16 = 0x1B;
const UDATA: u16 = 0x23;
const TSS_SEL: u16 = 0x28;

fn descriptor(base: u32, limit: u32, attr: u16) -> u64 {
    let (base, limit) = (u64::from(base), u64::from(limit));
    (limit & 0xFFFF)
        | ((base & 0xFF_FFFF) << 16)
        | (u64::from(attr & 0xFF) << 40)
        | ((limit >> 16 & 0xF) << 48)
        | (u64::from(attr >> 12) << 52)
        | ((base >> 24) << 56)
}

fn flat(selector: u16, attr: u16) -> Segment {
    Segment {
        selector,
        base: 0,
        limit: 0xFFFF_FFFF,
        attr,
    }
}

/// A CPU in flat ring-0 protected mode with a GDT, an IDT whose vector n handler is a HLT
/// at HANDLERS + n, and a TSS.
fn protected(code: &[u8]) -> (Cpu, Machine) {
    let mut m = Machine::new();
    let gdt = [
        0,
        descriptor(0, 0xFFFFF, 0xC09A),
        descriptor(0, 0xFFFFF, 0xC092),
        descriptor(0, 0xFFFFF, 0xC0FA),
        descriptor(0, 0xFFFFF, 0xC0F2),
        descriptor(TSS_BASE, 0x67, 0x0089),
    ];
    for (i, d) in gdt.iter().enumerate() {
        m.put(GDT + 8 * i as u32, &d.to_le_bytes());
    }
    for v in 0..64u32 {
        let handler = HANDLERS + v;
        m.put(handler, &[0xF4]);
        let gate = u64::from(handler & 0xFFFF)
            | (u64::from(KCODE) << 16)
            | (0x8E00u64 << 32)
            | (u64::from(handler >> 16) << 48);
        m.put(IDT + 8 * v, &gate.to_le_bytes());
    }
    m.put32(TSS_BASE + 4, STACK - 0x1000);
    m.put32(TSS_BASE + 8, KDATA.into());
    m.put(CODE, code);

    let mut cpu = Cpu::new();
    cpu.cr0 = CR0_PE | 0x10;
    cpu.gdtr = DescTable {
        base: GDT,
        limit: 8 * 6 - 1,
    };
    cpu.idtr = DescTable {
        base: IDT,
        limit: 64 * 8 - 1,
    };
    cpu.tr = Segment {
        selector: TSS_SEL,
        base: TSS_BASE,
        limit: 0x67,
        attr: 0x008B,
    };
    cpu.segs = [flat(KDATA, 0xC093); 6];
    cpu.segs[CS] = flat(KCODE, 0xC09B);
    cpu.regs[ESP] = STACK;
    cpu.eip = CODE;
    (cpu, m)
}

/// Run until HLT; returns the handler vector that was entered, if any.
fn run_to_halt(cpu: &mut Cpu, m: &mut Machine) -> Option<u32> {
    assert_eq!(cpu.run(m, 10_000), Exit::Halted, "{}", cpu.dump());
    (HANDLERS..HANDLERS + 64)
        .contains(&(cpu.eip - 1))
        .then(|| cpu.eip - 1 - HANDLERS)
}

#[test]
fn reset_state() {
    let cpu = Cpu::new();
    assert_eq!(cpu.eip, 0xFFF0);
    assert_eq!(cpu.eflags, 2);
    assert_eq!(cpu.cr0, 0x6000_0010);
    assert_eq!(
        (cpu.segs[CS].selector, cpu.segs[CS].base, cpu.segs[CS].limit),
        (0xF000, 0xFFFF_0000, 0xFFFF)
    );
    assert_eq!(cpu.segs[DS].base, 0);
    assert_eq!(cpu.regs[EDX], 0x68A);
    assert_eq!((cpu.gdtr.limit, cpu.idtr.limit), (0xFFFF, 0xFFFF));
}

#[test]
fn reset_vector_to_protected_mode() {
    let mut m = Machine::new();
    // At the reset vector: jmp near to F000:E000.
    m.put(0xFFFF_FFF0, &[0xE9, 0x0D, 0xE0]);
    // 16-bit real mode code. The GDT is inside the ROM segment.
    let code: &[u8] = &[
        0xFA, // cli
        0x66, 0x2E, 0x0F, 0x01, 0x16, 0x00, 0xF0, // o32 lgdt cs:[0xF000]
        0x0F, 0x20, 0xC0, // mov eax, cr0
        0x0C, 0x01, // or al, 1
        0x0F, 0x22, 0xC0, // mov cr0, eax
        0xB8, 0x34, 0x12, // mov ax, 0x1234 (still 16-bit until CS is reloaded)
        0x66, 0xEA, 0x00, 0xE1, 0xFF, 0xFF, 0x08, 0x00, // jmp far 08:FFFFE100
    ];
    m.put(0xFFFF_E000, code);
    let code32: &[u8] = &[
        0x66, 0xB8, 0x10, 0x00, // mov ax, 0x10
        0x8E, 0xD8, // mov ds, ax
        0x8E, 0xD0, // mov ss, ax
        0xBC, 0x00, 0x00, 0x02, 0x00, // mov esp, 0x20000
        0x68, 0x78, 0x56, 0x34, 0x12, // push 0x12345678
        0xF4,
    ];
    m.put(0xFFFF_E100, code32);
    m.put(0xFFFF_F000, &[0x17, 0x00, 0x00, 0xF1, 0xFF, 0xFF]);
    m.put(0xFFFF_F100, &0u64.to_le_bytes());
    m.put(0xFFFF_F108, &descriptor(0, 0xFFFFF, 0xC09A).to_le_bytes());
    m.put(0xFFFF_F110, &descriptor(0, 0xFFFFF, 0xC092).to_le_bytes());
    let mut cpu = Cpu::new();
    assert_eq!(cpu.run(&mut m, 100), Exit::Halted, "{}", cpu.dump());
    assert_eq!(cpu.cr0 & CR0_PE, 1);
    assert_eq!((cpu.segs[CS].selector, cpu.segs[CS].base), (8, 0));
    assert!(cpu.segs[CS].big());
    assert_eq!(cpu.regs[ESP], 0x2_0000 - 4);
    assert_eq!(m.get32(0x2_0000 - 4), 0x1234_5678);
}

#[test]
fn big_real_mode_keeps_cached_limit() {
    let mut m = Machine::new();
    let mut cpu = Cpu::new();
    cpu.segs[DS].limit = 0xFFFF_FFFF;
    // mov ax, 0; mov ds, ax; a32 mov [0x100000], al; hlt
    m.put(
        0xFFFF_FFF0,
        &[0xB8, 0, 0, 0x8E, 0xD8, 0x67, 0xA2, 0, 0, 0x10, 0, 0xF4],
    );
    cpu.regs[EAX] = 0;
    assert_eq!(cpu.run(&mut m, 10), Exit::Halted);
    assert_eq!(cpu.segs[DS].limit, 0xFFFF_FFFF);
    assert!(cpu.last_exception.is_none());
}

#[test]
fn page_fault_is_precise() {
    // push eax with ESP just inside an unmapped page.
    let (mut cpu, mut m) = protected(&[0x50, 0xF4]);
    // Identity map the first 4 MB with 4 KB pages, except page 0x1F000.
    let (pd, pt) = (0x5000, 0x6000);
    m.put32(pd, pt | 7);
    for i in 0..1024 {
        m.put32(pt + 4 * i, (i << 12) | 7);
    }
    m.put32(pt + 4 * 0x1F, 0);
    cpu.cr3 = pd;
    cpu.cr0 |= CR0_PG;
    cpu.regs[ESP] = 0x2_0000;
    // A ring-0 fault would be delivered on the same bad stack, so push from ring 3.
    cpu.cpl = 3;
    cpu.segs = [flat(UDATA, 0xC0F3); 6];
    cpu.segs[CS] = flat(UCODE, 0xC0FB);
    cpu.eflags |= ZF;
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(14));
    assert_eq!(cpu.cr2, 0x1_FFFC);
    assert_eq!(cpu.cpl, 0);
    let sp = cpu.regs[ESP];
    assert_eq!(m.get32(sp), 0b110); // user, write, not present
    assert_eq!(m.get32(sp + 4), CODE);
    assert_eq!(m.get32(sp + 8), UCODE.into());
    assert_eq!(m.get32(sp + 12) & ZF, ZF);
    assert_eq!(
        m.get32(sp + 16),
        0x2_0000,
        "ESP must be unchanged by the faulting push"
    );
    assert_eq!(m.get32(sp + 20), UDATA.into());
    // Accessed and dirty bits.
    assert_eq!(m.get32(pt + 4 * 0x10) & 0x60, 0x20);
    assert_eq!(m.get32(pt + 4 * 0x1E) & 0x60, 0x60);
    assert_eq!(m.get32(pd) & 0x20, 0x20);
}

#[test]
fn large_pages_and_write_protect() {
    // mov [0x80100000], eax; hlt
    let (mut cpu, mut m) = protected(&[0xA3, 0x00, 0x00, 0x10, 0x80, 0xF4]);
    let pd = 0x5000;
    m.put32(pd, 0x83);
    m.put32(pd + 4 * 0x200, 0x81); // read-only alias of the first 4 MB
    cpu.cr3 = pd;
    cpu.cr4 = CR4_PSE;
    cpu.cr0 |= CR0_PG;
    cpu.regs[EAX] = 0xAABB_CCDD;
    assert_eq!(run_to_halt(&mut cpu, &mut m), None);
    assert_eq!(m.get32(0x10_0000), 0xAABB_CCDD);
    assert_eq!(cpu.translate_debug(&mut m, 0x8010_0000), Some(0x10_0000));
    assert_eq!(m.get32(pd + 4 * 0x200) & 0x60, 0x60);

    // With CR0.WP the same store faults, even in ring 0.
    cpu.cr0 |= CR0_WP;
    cpu.tlb.flush();
    cpu.halted = false;
    cpu.eip = CODE;
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(14));
    let sp = cpu.regs[ESP];
    assert_eq!(m.get32(sp), 0b011);
    assert_eq!(cpu.cr2, 0x8010_0000);
}

#[test]
fn divide_error_and_invalid_opcode() {
    // xor ecx, ecx; div ecx
    let (mut cpu, mut m) = protected(&[0x31, 0xC9, 0xF7, 0xF1]);
    cpu.regs[EAX] = 100;
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(0));
    assert_eq!(cpu.regs[EAX], 100);
    assert_eq!(m.get32(cpu.regs[ESP]), CODE + 2);

    let (mut cpu, mut m) = protected(&[0x90, 0x0F, 0x0B]);
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(6));
    assert_eq!(m.get32(cpu.regs[ESP]), CODE + 1);

    // LOCK on a register operand is invalid.
    let (mut cpu, mut m) = protected(&[0xF0, 0x01, 0xC0]);
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(6));
}

#[test]
fn segment_limit_and_missing_segment() {
    // mov al, es:[0x100]
    let (mut cpu, mut m) = protected(&[0x26, 0xA0, 0x00, 0x01, 0x00, 0x00]);
    cpu.segs[ES].limit = 0xFF;
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(13));
    assert_eq!(m.get32(cpu.regs[ESP]), 0);

    // mov ax, 0x40; mov ds, ax: beyond the GDT limit.
    let (mut cpu, mut m) = protected(&[0x66, 0xB8, 0x40, 0x00, 0x8E, 0xD8]);
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(13));
    assert_eq!(m.get32(cpu.regs[ESP]), 0x40);
    assert_eq!(cpu.segs[DS].selector, KDATA);
}

#[test]
fn interrupt_from_ring3_and_iret() {
    // Ring 0: set up an iret frame to ring 3, which executes int 0x30 (DPL 3 gate).
    let (mut cpu, mut m) = protected(&[0xCF]);
    let user = CODE + 0x100;
    for (i, v) in [user, UCODE.into(), IF | 2, STACK - 0x2000, UDATA.into()]
        .into_iter()
        .enumerate()
    {
        m.put32(STACK + 4 * i as u32, v);
    }
    // int 0x30
    m.put(user, &[0xCD, 0x30]);
    m.put(IDT + 8 * 0x30 + 5, &[0xEE]);
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(0x30));
    assert_eq!(cpu.cpl, 0);
    assert_eq!(cpu.eflags & IF, 0);
    let sp = cpu.regs[ESP];
    assert_eq!(sp, STACK - 0x1000 - 20);
    assert_eq!(m.get32(sp), user + 2);
    assert_eq!(m.get32(sp + 4), UCODE.into());
    assert_eq!(m.get32(sp + 12), STACK - 0x2000);
    assert_eq!(
        cpu.segs[DS].selector, 0,
        "ring-0 data segments are dropped on return to ring 3"
    );

    // A gate with DPL 0 gives #GP with the IDT index.
    cpu.halted = false;
    cpu.cpl = 3;
    cpu.segs[CS] = flat(UCODE, 0xC0FB);
    cpu.segs[SS] = flat(UDATA, 0xC0F3);
    m.put(user, &[0xCD, 0x31]);
    cpu.eip = user;
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(13));
    assert_eq!(m.get32(cpu.regs[ESP]), 0x31 * 8 + 2);
}

#[test]
fn sti_shadow_and_hlt_wakeup() {
    // sti; inc eax; inc eax; hlt
    let (mut cpu, mut m) = protected(&[0xFB, 0x40, 0x40, 0xF4]);
    cpu.regs[EAX] = 0;
    m.irq = Some(0x20);
    assert_eq!(cpu.run(&mut m, 100), Exit::Halted);
    // Exactly one instruction ran after STI before the interrupt was taken.
    assert_eq!(cpu.eip, HANDLERS + 0x20 + 1);
    assert_eq!(cpu.regs[EAX], 1);

    let (mut cpu, mut m) = protected(&[0xFB, 0xF4, 0x40]);
    assert_eq!(cpu.run(&mut m, 100), Exit::Halted);
    assert_eq!(cpu.run(&mut m, 100), Exit::Halted);
    m.irq = Some(0x21);
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(0x21));
    assert_eq!(m.get32(cpu.regs[ESP]), CODE + 2);
}

#[test]
fn double_and_triple_fault() {
    let (mut cpu, mut m) = protected(&[0x0F, 0x0B]);
    cpu.idtr.limit = 8 * 6 - 1; // #UD's gate is outside; #GP (13) too
    assert_eq!(cpu.run(&mut m, 10), Exit::Shutdown);
    assert_eq!(cpu.run(&mut m, 10), Exit::Shutdown);
    cpu.reset();
    assert_eq!(cpu.eip, 0xFFF0);

    let (mut cpu, mut m) = protected(&[0x0F, 0x0B]);
    m.put(IDT + 8 * 6 + 5, &[0x0E]); // #UD gate not present
    m.put(IDT + 8 * 11 + 5, &[0x0E]); // nor #NP: contributory pair gives #DF
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(8));
}

#[test]
fn rep_is_restartable_at_a_fault() {
    // rep stosd
    let (mut cpu, mut m) = protected(&[0xF3, 0xAB, 0xF4]);
    cpu.segs[ES].limit = 0x3_000F;
    cpu.regs[EDI] = 0x3_0000;
    cpu.regs[ECX] = 10;
    cpu.regs[EAX] = 0x1111_1111;
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(13));
    assert_eq!((cpu.regs[EDI], cpu.regs[ECX]), (0x3_0010, 6));
    assert_eq!(m.get32(cpu.regs[ESP] + 4), CODE);
}

#[test]
fn single_step_trap() {
    let (mut cpu, mut m) = protected(&[0x40, 0x40]);
    cpu.eflags |= TF;
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(1));
    assert_eq!(m.get32(cpu.regs[ESP]), CODE + 1);
    assert_eq!(cpu.dr[6] & (1 << 14), 1 << 14);
}

#[test]
fn cpuid_msr_and_tsc() {
    // cpuid with eax=1
    let (mut cpu, mut m) = protected(&[0x0F, 0xA2, 0xF4]);
    cpu.regs[EAX] = 1;
    run_to_halt(&mut cpu, &mut m);
    assert_eq!(
        (cpu.regs[EAX], cpu.regs[EBX], cpu.regs[ECX], cpu.regs[EDX]),
        (0x68A, 0, 0, 0x0383_FBFF)
    );

    let (mut cpu, mut m) = protected(&[0x0F, 0x32, 0x89, 0xC3, 0x0F, 0x31, 0xF4]);
    cpu.regs[ECX] = 0x2A;
    run_to_halt(&mut cpu, &mut m);
    assert_eq!(cpu.regs[EBX], 0xC504_0000);
    assert_eq!((cpu.regs[EDX], cpu.regs[EAX]), (1, 0x2345_6789));
}

#[test]
fn sysenter_sysexit() {
    // sysenter; at the target: sysexit
    let (mut cpu, mut m) = protected(&[0x0F, 0x34]);
    cpu.msrs.sysenter_cs = KCODE.into();
    cpu.msrs.sysenter_eip = CODE + 0x200;
    cpu.msrs.sysenter_esp = STACK - 0x800;
    m.put(CODE + 0x200, &[0x0F, 0x35]);
    m.put(CODE + 0x300, &[0x90, 0xF4]);
    cpu.regs[EDX] = CODE + 0x300;
    cpu.regs[ECX] = STACK - 0x400;
    // HLT in ring 3 raises #GP, ending the test.
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(13));
    let sp = cpu.regs[ESP];
    assert_eq!(m.get32(sp + 4), CODE + 0x301);
    assert_eq!(m.get32(sp + 8), 0x1B);
    assert_eq!(m.get32(sp + 16), STACK - 0x400);
}

#[test]
fn unimplemented_is_reported_without_side_effects() {
    for code in [
        &[0xD9, 0x05, 0, 0, 0, 0][..],
        &[0x0F, 0x57, 0xC0],
        &[0x0F, 0x77],
        &[0x0F, 0xAE, 0x05, 0, 0, 0, 0],
    ] {
        let (mut cpu, mut m) = protected(code);
        let exit = cpu.run(&mut m, 10);
        assert!(
            matches!(
                exit,
                Exit::Unimplemented {
                    eip: CODE,
                    cs: KCODE,
                    ..
                }
            ),
            "{exit:?}"
        );
        assert_eq!(cpu.eip, CODE);
    }
}

#[test]
fn io_and_budget() {
    // mov al, 0x5A; out 0x80, al; jmp $
    let (mut cpu, mut m) = protected(&[0xB0, 0x5A, 0xE6, 0x80, 0xEB, 0xFE]);
    assert_eq!(cpu.run(&mut m, 50), Exit::Budget);
    assert_eq!(cpu.instructions(), 50);
    assert_eq!(m.out, vec![(0x80, 0x5A)]);
}

#[test]
fn call_gate_to_ring0() {
    let (mut cpu, mut m) = protected(&[0xCF]);
    // GDT entry 6: DPL-3 386 call gate to KCODE:HANDLERS+2, one parameter.
    let target = HANDLERS + 2;
    let gate = u64::from(target & 0xFFFF)
        | (u64::from(KCODE) << 16)
        | (0xEC01u64 << 32)
        | (u64::from(target >> 16) << 48);
    m.put(GDT + 48, &gate.to_le_bytes());
    cpu.gdtr.limit = 8 * 7 - 1;
    let user = CODE + 0x100;
    for (i, v) in [user, UCODE.into(), 2, STACK - 0x2000, UDATA.into()]
        .into_iter()
        .enumerate()
    {
        m.put32(STACK + 4 * i as u32, v);
    }
    // push 0x77; call far 0x33:0
    m.put(user, &[0x6A, 0x77, 0x9A, 0, 0, 0, 0, 0x33, 0]);
    assert_eq!(run_to_halt(&mut cpu, &mut m), Some(2));
    let sp = cpu.regs[ESP];
    assert_eq!(cpu.cpl, 0);
    assert_eq!(m.get32(sp), user + 9);
    assert_eq!(m.get32(sp + 8), 0x77);
    assert_eq!(m.get32(sp + 12), STACK - 0x2000 - 4);
}

#[test]
fn iret_to_ring3_pops_from_the_supervisor_stack() {
    // iretd with the ring-0 stack on a supervisor-only page.
    let (mut cpu, mut m) = protected(&[0xCF]);
    let (pd, pt) = (0x5000, 0x6000);
    m.put32(pd, pt | 7);
    for i in 0..1024 {
        m.put32(pt + 4 * i, (i << 12) | 7);
    }
    m.put32(pt + 4 * (STACK >> 12), STACK | 3);
    cpu.cr3 = pd;
    cpu.cr0 |= CR0_PG;
    let user = CODE + 0x100;
    for (i, v) in [user, UCODE.into(), 2, STACK - 0x2000, UDATA.into()]
        .into_iter()
        .enumerate()
    {
        m.put32(STACK + 4 * i as u32, v);
    }
    m.put(user, &[0x40]);
    cpu.regs[EAX] = 0;
    assert_eq!(cpu.run(&mut m, 2), Exit::Budget);
    assert!(cpu.last_exception.is_none(), "{}", cpu.dump());
    assert_eq!(
        (cpu.cpl, cpu.regs[ESP], cpu.regs[EAX]),
        (3, STACK - 0x2000, 1)
    );
}

#[test]
fn sti_shadow_survives_a_budget_boundary() {
    let (mut cpu, mut m) = protected(&[0xFB, 0x40, 0xF4]);
    cpu.regs[EAX] = 0;
    m.irq = Some(0x20);
    assert_eq!(cpu.run(&mut m, 1), Exit::Budget);
    assert_eq!(cpu.run(&mut m, 1), Exit::Budget);
    assert_eq!(cpu.regs[EAX], 1);
}
