use super::*;

struct Ram(Vec<u32>);

impl Memory for Ram {
    fn read32(&self, addr: u32) -> u32 {
        self.0[addr as usize / 4]
    }
    fn write32(&mut self, addr: u32, val: u32) {
        self.0[addr as usize / 4] = val;
    }
}

const PUSH_BUFFER: u32 = 0x1000;
const KELVIN_HANDLE: u32 = 0x11;
const DMA_HANDLE: u32 = 0x12;

fn read(g: &mut Nv2a, at: u32) -> u32 {
    g.read(at, 4, 0x0400_0000, &[0; 256], 0)
}

/// A GPU with channel 0 running from `PUSH_BUFFER`, a 3D object and a DMA
/// object covering all memory.
fn gpu() -> (Nv2a, Ram) {
    let mut g = Nv2a::default();
    let object = |g: &mut Nv2a, handle: u32, instance: u32| {
        g.ramin.write(handle * 8, 4, handle);
        g.ramin
            .write(handle * 8 + 4, 4, 1 << 31 | 1 << 16 | instance >> 4);
    };
    object(&mut g, KELVIN_HANDLE, 0x8000);
    object(&mut g, DMA_HANDLE, 0x8100);
    g.ramin.write(0x8000, 4, 0x97);
    g.ramin.write(0x8104, 4, 0x03ff_ffff);
    for (at, v) in [
        (0x00_2504, 1),       // channel 0 in DMA mode
        (0x00_3204, 0x100),   // active channel 0
        (0x00_322c, 0x810),   // push buffer DMA object
        (0x00_3200, 1),       // pusher on
        (0x00_3220, 1),       // DMA on
        (0x00_3250, 1),       // puller on
        (0x40_0144, 1 << 16), // channel valid
        (0x40_0720, 1),       // PGRAPH accepts commands
        (0x80_0044, PUSH_BUFFER),
        (0x80_0040, PUSH_BUFFER),
    ] {
        g.write(at, 4, v, 0);
    }
    (g, Ram(vec![0; 0x4000]))
}

fn push(g: &mut Nv2a, ram: &mut Ram, words: &[u32]) {
    let put = read(g, 0x80_0040);
    for (n, w) in words.iter().enumerate() {
        ram.write32(put + 4 * n as u32, *w);
    }
    g.write(0x80_0040, 4, put + 4 * words.len() as u32, 0);
    g.advance(0, ram);
}

fn header(method: u32, count: u32) -> u32 {
    count << 18 | method
}

#[test]
fn semaphore_release_reaches_memory() {
    let (mut g, mut ram) = gpu();
    push(&mut g, &mut ram, &[header(0, 1), KELVIN_HANDLE]);
    push(&mut g, &mut ram, &[header(0x1a4, 1), DMA_HANDLE]);
    push(&mut g, &mut ram, &[header(0x1d6c, 2), 0x40, 0xcafe]);
    assert_eq!(g.fifo_state(), (4, None));
    assert_eq!(ram.read32(0x40), 0xcafe);
    assert_eq!(read(&mut g, 0x80_0044), read(&mut g, 0x80_0040));
}

#[test]
fn nop_with_parameter_traps_until_acknowledged() {
    let (mut g, mut ram) = gpu();
    g.write(0x00_0140, 4, 1, 0);
    g.write(0x40_0140, 4, 1 << 20, 0);
    push(&mut g, &mut ram, &[header(0, 1), KELVIN_HANDLE]);
    push(
        &mut g,
        &mut ram,
        &[header(0x100, 1), 7, header(0x1d6c, 1), 0x50],
    );
    assert!(g.irq());
    assert_eq!(read(&mut g, 0x00_0100), INTR_PGRAPH);
    assert_eq!(read(&mut g, 0x40_0708), 7);
    assert_eq!(read(&mut g, 0x40_19a0), 0, "stalled");
    g.write(0x40_0100, 4, 1 << 20, 0);
    g.advance(0, &mut ram);
    assert!(!g.irq());
    assert_eq!(read(&mut g, 0x40_19a0), 0x50);
}

#[test]
fn clear_values_are_readable_registers() {
    let (mut g, mut ram) = gpu();
    push(&mut g, &mut ram, &[header(0, 1), KELVIN_HANDLE]);
    push(&mut g, &mut ram, &[header(0x1d8c, 2), 0x1234, 0x5678]);
    assert_eq!(read(&mut g, 0x40_1a88), 0x1234);
    assert_eq!(read(&mut g, 0x40_186c), 0x5678);
}

#[test]
fn flip_stalls_until_the_display_advances() {
    let (mut g, mut ram) = gpu();
    push(&mut g, &mut ram, &[header(0, 1), KELVIN_HANDLE]);
    push(&mut g, &mut ram, &[header(0x120, 3), 0, 0, 2]);
    push(
        &mut g,
        &mut ram,
        &[header(0x130, 1), 0, header(0x1d6c, 1), 0x60],
    );
    assert_eq!((g.flips(), read(&mut g, 0x40_19a0)), (1, 0));
    g.write(0x40_071c, 4, 2, 0);
    g.advance(0, &mut ram);
    assert_eq!(read(&mut g, 0x40_19a0), 0x60);
}

#[test]
fn unloaded_channel_requests_a_context_switch() {
    let (mut g, mut ram) = gpu();
    g.write(0x40_0144, 4, 0, 0);
    push(&mut g, &mut ram, &[header(0, 1), KELVIN_HANDLE]);
    assert_eq!(read(&mut g, 0x40_0100), 1 << 12);
    assert_eq!(g.fifo_state(), (0, None));
    g.write(0x40_0144, 4, 1 << 16, 0);
    g.write(0x40_0100, 4, 1 << 12, 0);
    g.advance(0, &mut ram);
    assert_eq!(g.fifo_state(), (1, None));
}

#[test]
fn jump_call_and_return() {
    let (mut g, mut ram) = gpu();
    push(&mut g, &mut ram, &[header(0, 1), KELVIN_HANDLE]);
    ram.write32(0x3000, header(0x1d6c, 1));
    ram.write32(0x3004, 0x70);
    ram.write32(0x3008, 0x0002_0000);
    push(&mut g, &mut ram, &[0x3000 | 2, 0]);
    assert_eq!(read(&mut g, 0x40_19a0), 0x70);
    assert_eq!(read(&mut g, 0x80_0044), read(&mut g, 0x80_0040));
    // An endless loop must not hang the caller.
    let put = read(&mut g, 0x80_0040);
    push(&mut g, &mut ram, &[put | 1, 0]);
    assert_eq!(g.fifo_state().1, None);
}

#[test]
fn bad_command_stops_the_fifo() {
    let (mut g, mut ram) = gpu();
    push(&mut g, &mut ram, &[0xffff_ffff]);
    assert!(g.fifo_state().1.is_some());
    assert_eq!(read(&mut g, 0x00_3228) >> 29, 4);
}

#[test]
fn timer_counts_and_alarms() {
    let (mut g, mut ram) = gpu();
    g.write(0x00_9420, 4, 32 * 233_333, 0); // about 1 ms
    g.write(0x00_9100, 4, 1, 0);
    g.write(0x00_9140, 4, 1, 0);
    g.write(0x00_0140, 4, 1, 0);
    g.advance(990_000, &mut ram);
    assert!(!g.irq());
    g.advance(1_010_000, &mut ram);
    assert_eq!(read(&mut g, 0x00_0100), INTR_PTIMER);
    let low = g.read(0x00_9400, 4, 0, &[0; 256], 1_000_000);
    assert_eq!(low, 233_333 << 5);
}

#[test]
fn vblank_is_periodic() {
    let (mut g, mut ram) = gpu();
    g.write(0x60_0140, 4, 1, 0);
    assert!(!g.advance(VBLANK_NS - 1, &mut ram));
    assert!(g.advance(VBLANK_NS, &mut ram));
    assert!(!g.advance(VBLANK_NS + 1, &mut ram));
    assert_eq!(read(&mut g, 0x00_0100), INTR_PCRTC);
    g.write(0x60_0100, 4, 1, 0);
    assert_eq!(read(&mut g, 0x00_0100), 0);
}

#[test]
fn crtc_timing_registers_can_be_locked() {
    let mut g = Nv2a::default();
    let mut set = |index, v| {
        g.write(0x60_13d4, 1, index, 0);
        g.write(0x60_13d5, 1, v, 0);
        g.read(0x60_13d5, 1, 0, &[0; 256], 0)
    };
    assert_eq!(set(0, 0x5f), 0x5f);
    assert_eq!(set(0x11, 0x80), 0x80);
    assert_eq!(set(0, 0x12), 0x5f);
    assert_eq!(set(7, 0xff), 0x10);
    assert_eq!(set(0x1f, 0x57), 0x57);
}
