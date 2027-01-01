use super::*;

struct Ram(Vec<u8>);

impl Memory for Ram {
    fn read32(&self, a: u32) -> u32 {
        let a = a as usize;
        u32::from_le_bytes(self.0[a..a + 4].try_into().unwrap())
    }
    fn write32(&mut self, a: u32, v: u32) {
        let a = a as usize;
        self.0[a..a + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn write8(&mut self, a: u32, v: u8) {
        self.0[a as usize] = v;
    }
}

const VOICES_AT: u32 = 0x1000;
const NOTIFY_AT: u32 = 0x2000;
const SEGMENTS_AT: u32 = 0x4000;
const V: u32 = 3;

fn method(a: &mut Apu, ram: &mut Ram, at: u32, val: u32) {
    a.write(0x2_0000 + at, val, ram);
}

/// A running APU with voice `V` set up as a 100-sample buffer.
fn apu(format: u32) -> (Apu, Ram) {
    let (mut a, mut ram) = (Apu::default(), Ram(vec![0; 0x8000]));
    for (at, v) in [
        (0x202c, VOICES_AT),
        (0x2034, SEGMENTS_AT),
        (0x115c, NOTIFY_AT),
        (0x2054, 0xffff),
        (0x2060, 0xffff),
        (0x206c, 0xffff),
        (0x1504, 0x8000),
        (SECTL, 8),
        (IEN, 0x71),
    ] {
        a.write(at, v, &mut ram);
    }
    method(&mut a, &mut ram, 0x2f8, V);
    method(&mut a, &mut ram, 0x304, format);
    method(&mut a, &mut ram, 0x3dc, 99);
    method(&mut a, &mut ram, 0x120, 1 << 16); // top of the 2D list
    (a, ram)
}

fn position(ram: &Ram) -> u32 {
    ram.read32(VOICES_AT + V * 0x80 + 0x58) & 0xff_ffff
}

fn notified(ram: &Ram, n: u32) -> bool {
    ram.0[(NOTIFY_AT + 16 * (2 + 4 * V + n) + 15) as usize] == 1
}

#[test]
fn sample_counter_runs_only_when_enabled() {
    let (mut a, mut ram) = (Apu::default(), Ram(vec![0; 4096]));
    a.write(0x2054, 0xffff, &mut ram);
    a.write(0x2060, 0xffff, &mut ram);
    a.write(0x206c, 0xffff, &mut ram);
    a.advance(10 * FRAME_NS, &mut ram);
    assert_eq!(a.read(XGSCNT), 0);
    a.write(SECTL, 8, &mut ram);
    a.advance(12 * FRAME_NS, &mut ram);
    assert_eq!(a.read(XGSCNT), 2 * SAMPLES);
    a.write(FECTL, 0x80, &mut ram);
    a.advance(20 * FRAME_NS, &mut ram);
    assert_eq!(a.read(XGSCNT), 2 * SAMPLES);
}

#[test]
fn buffer_plays_once_then_traps_as_idle() {
    let (mut a, mut ram) = apu(0);
    method(&mut a, &mut ram, 0x124, V);
    a.advance(0, &mut ram);
    assert_eq!(position(&ram), 32);
    a.advance(2 * FRAME_NS, &mut ram);
    assert_eq!(position(&ram), 96);
    assert!(!notified(&ram, 0));
    a.advance(3 * FRAME_NS, &mut ram);
    assert!(notified(&ram, 0));
    assert!(a.irq());
    a.advance(4 * FRAME_NS, &mut ram);
    assert_eq!(a.read(FECTL) & 0xfe0, 0xfe0, "idle voice trap");
    assert_eq!(a.read(0x1304), V);
}

#[test]
fn looping_buffer_wraps_and_pitch_scales() {
    let (mut a, mut ram) = apu(1 << 25);
    method(&mut a, &mut ram, 0x37c, 4096 << 16); // an octave up
    method(&mut a, &mut ram, 0x3a4, 10);
    method(&mut a, &mut ram, 0x124, V);
    a.advance(FRAME_NS, &mut ram);
    assert_eq!(position(&ram), 10 + 128 - 100);
    assert!(!notified(&ram, 0));
}

#[test]
fn stream_alternates_segment_lists() {
    let (mut a, mut ram) = apu(1 << 24 | 1 << 23);
    ram.write32(SEGMENTS_AT + 4, 32);
    ram.write32(SEGMENTS_AT + 12, 64);
    method(&mut a, &mut ram, 0x320, 1); // list A: segment 0
    method(&mut a, &mut ram, 0x35c, 1 << 8 | 1); // list B: segment 1
    method(&mut a, &mut ram, 0x124, V);
    a.advance(0, &mut ram);
    assert_eq!((notified(&ram, 0), notified(&ram, 1)), (true, false));
    a.advance(2 * FRAME_NS, &mut ram);
    assert!(notified(&ram, 1));
}

#[test]
fn released_voice_stops() {
    let (mut a, mut ram) = apu(1 << 25);
    method(&mut a, &mut ram, 0x36c, 1); // 16 frames
    method(&mut a, &mut ram, 0x124, V | 0x5 << 28);
    method(&mut a, &mut ram, 0x12c, V);
    a.advance(15 * FRAME_NS, &mut ram);
    assert!(!notified(&ram, 0));
    a.advance(18 * FRAME_NS, &mut ram);
    assert!(notified(&ram, 0));
}

#[test]
fn voice_off_notifies_and_interrupts() {
    let (mut a, mut ram) = apu(0);
    method(&mut a, &mut ram, 0x128, V);
    a.advance(0, &mut ram);
    assert!(notified(&ram, 0));
    assert_eq!(a.read(ISTS), 0x61);
    a.write(ISTS, 0x61, &mut ram);
    assert!(!a.irq());
}
