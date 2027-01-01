//! The voice processor: front-end methods and per-frame voice state, which
//! lives in guest memory. Methods and frames return true if they may have
//! raised an interrupt.

use crate::SAMPLES;
use crate::{FECTL, FECTL_MODE, FECTL_REASON, FECTL_TRAPPED, ISTS, ISTS_NOTIFY, Memory, Regs};

const CURRENT_VOICE: u32 = 0x1110;
const ANTECEDENT: u32 = 0x1118;
const NOTIFIERS: u32 = 0x115c;
const DECODED_METHOD: u32 = 0x1300;
const DECODED_PARAM: u32 = 0x1304;
const TRAP_ENABLES: u32 = 0x1504;
const TRAP_IDLE_VOICE: u32 = 1 << 15;
const VOICE_BASE: u32 = 0x202c;
const PAGE_TABLE: u32 = 0x2030;
const SEGMENT_TABLE: u32 = 0x2034;
/// Top, current and next voice of the 2D, 3D and multipass lists.
const LISTS: [u32; 3] = [0x2054, 0x2060, 0x206c];

const VOICES: u32 = 256;
const NO_VOICE: u32 = 0xffff;
const IDLE_VOICE: u32 = 0x8000;

/// A bit field of the in-memory voice structure: offset and mask.
#[derive(Clone, Copy)]
struct Field(u32, u32);

const FORMAT: u32 = 0x04;
const MULTIPASS: Field = Field(FORMAT, 1 << 21);
const PERSIST: Field = Field(FORMAT, 1 << 23);
const STREAM: Field = Field(FORMAT, 1 << 24);
const LOOP: Field = Field(FORMAT, 1 << 25);
const PITCH_SCALE: Field = Field(0x08, 0xff << 24);
const BUFFER_BASE: Field = Field(0x20, 0xff_ffff);
const LOOP_START: Field = Field(0x24, 0xff_ffff);
const STATE: u32 = 0x54;
const PAUSED: Field = Field(STATE, 1 << 18);
const NEW_VOICE: Field = Field(STATE, 1 << 20);
const ACTIVE: Field = Field(STATE, 1 << 21);
const POSITION: Field = Field(0x58, 0xff_ffff);
const BUFFER_END: Field = Field(0x5c, 0xff_ffff);
const HRTF: Field = Field(0x1c, 0xffff);
const NEXT: Field = Field(0x7c, 0xffff);
const PITCH: Field = Field(0x7c, 0xffff << 16);

/// Where an envelope keeps its parameters and progress.
struct Envelope {
    phase: Field,
    count: Field,
    level: Field,
    attack: Field,
    delay: Field,
    decay: Field,
    hold: Field,
    sustain: Field,
    release: Field,
}

const AMPLITUDE: Envelope = Envelope {
    phase: Field(STATE, 0xf << 28),
    count: Field(0x34, 0xffff),
    level: Field(0x58, 0xff << 24),
    attack: Field(0x08, 0xfff),
    delay: Field(0x08, 0xfff << 12),
    decay: Field(0x0c, 0xfff),
    hold: Field(0x0c, 0xfff << 12),
    sustain: Field(0x0c, 0xff << 24),
    release: Field(0x6c, 0xfff),
};
const FILTER: Envelope = Envelope {
    phase: Field(STATE, 0xf << 24),
    count: Field(0x34, 0xffff << 16),
    level: Field(0x5c, 0xff << 24),
    attack: Field(0x10, 0xfff),
    delay: Field(0x10, 0xfff << 12),
    decay: Field(0x14, 0xfff),
    hold: Field(0x14, 0xfff << 12),
    sustain: Field(0x14, 0xff << 24),
    release: Field(0x18, 0xfff),
};

const OFF: u32 = 0;
const DELAY: u32 = 1;
const ATTACK: u32 = 2;
const HOLD: u32 = 3;
const DECAY: u32 = 4;
const SUSTAIN: u32 = 5;
const RELEASE: u32 = 6;

/// A stream's two alternating segment lists and its place in them.
#[derive(Clone, Copy, Default)]
struct Stream {
    base: [u32; 2],
    count: [u32; 2],
    list: usize,
    segment: u32,
    /// Fraction of a source sample left over from the last frame.
    fraction: f32,
}

pub struct Voices {
    streams: [Stream; VOICES as usize],
    locked: [bool; VOICES as usize],
    page: [u32; 2],
    segment_page: u32,
}

impl Default for Voices {
    fn default() -> Self {
        Voices {
            streams: [Stream::default(); VOICES as usize],
            locked: [false; VOICES as usize],
            page: [0; 2],
            segment_page: 0,
        }
    }
}

/// One voice's structure in memory.
struct Voice<'a, M> {
    mem: &'a mut M,
    base: u32,
}

impl<M: Memory> Voice<'_, M> {
    fn get(&self, Field(at, mask): Field) -> u32 {
        (self.mem.read32(self.base.wrapping_add(at)) & mask) >> mask.trailing_zeros()
    }

    fn set(&mut self, Field(at, mask): Field, v: u32) {
        let at = self.base.wrapping_add(at);
        let v = v << mask.trailing_zeros() & mask;
        self.mem.write32(at, self.mem.read32(at) & !mask | v);
    }

    fn flag(&self, f: Field) -> bool {
        self.get(f) != 0
    }

    /// Advance an envelope by one frame; returns its level, 0 to 1.
    fn step(&mut self, e: &Envelope) -> f32 {
        let phase = self.get(e.phase);
        let count = self.get(e.count);
        let (level, next) = match phase {
            OFF => (Some(255.0), Some(0)),
            DELAY => (Some(0.0), count.checked_sub(1)),
            ATTACK => {
                let length = self.get(e.attack) * 16;
                let level = if count < length {
                    (count * 255 / length) as f32
                } else {
                    255.0
                };
                (Some(level), (count != length).then_some(count + 1))
            }
            HOLD => (Some(255.0), count.checked_sub(1)),
            DECAY => {
                let rate = self.get(e.decay);
                let done = (rate * 16).saturating_sub(count) * 4096;
                let power = done.checked_div(rate).map(|n| n as f32);
                let level = power.map_or(0.0, |n| 255.0 * 0.999_888_f32.powf(n));
                if level <= self.get(e.sustain) as f32 + 0.2 {
                    (None, None)
                } else {
                    (Some(level), Some(count.saturating_sub(1)))
                }
            }
            SUSTAIN => (Some(self.get(e.sustain) as f32), Some(0)),
            RELEASE => {
                let length = self.get(e.release) * 16;
                if length == 0 || count == 0 {
                    self.set(e.phase, phase + 1);
                    return 0.0;
                }
                let done = (1.0 - count as f32 / length as f32).clamp(0.0, 1.0);
                self.set(e.count, count - 1);
                return (-6.91 * done).exp() * self.get(e.level) as f32 / 255.0;
            }
            _ => return 0.0, // released: the caller ends the voice
        };
        if let Some(level) = level {
            self.set(e.level, level as u32);
        }
        let count = next.unwrap_or_else(|| {
            self.set(e.phase, phase + 1);
            match phase {
                ATTACK => self.get(e.hold) * 16,
                HOLD => self.get(e.decay) * 16,
                DELAY => 0,
                _ => count,
            }
        });
        self.set(e.count, count);
        level.unwrap_or(self.get(e.sustain) as f32) / 255.0
    }
}

fn voice<'a, M: Memory>(regs: &Regs, mem: &'a mut M, v: u32) -> Voice<'a, M> {
    Voice {
        base: regs.get(VOICE_BASE).wrapping_add((v & 0xffff) * 0x80),
        mem,
    }
}

/// Tell software that segment list or buffer `n` of voice `v` is done.
fn notify(regs: &mut Regs, mem: &mut impl Memory, v: u32, n: u32) {
    let at = regs.get(NOTIFIERS).wrapping_add(16 * (2 + 4 * v + n));
    mem.write8(at.wrapping_add(15), 1); // success
    mem.write8(at.wrapping_add(14), 1);
    regs.set(ISTS, regs.get(ISTS) | ISTS_NOTIFY);
}

impl Voices {
    fn stream(&mut self, v: u32) -> &mut Stream {
        &mut self.streams[(v % VOICES) as usize]
    }

    fn stop(&mut self, v: u32, regs: &mut Regs, mem: &mut impl Memory) {
        let mut s = voice(regs, mem, v);
        s.set(ACTIVE, 0);
        let list = if s.flag(STREAM) {
            self.stream(v).list as u32
        } else {
            0
        };
        notify(regs, mem, v, list);
    }

    fn start(&mut self, param: u32, regs: &mut Regs, mem: &mut impl Memory) {
        let v = param & 0xffff;
        // Link the voice at the top of a list, or after another voice.
        let antecedent = regs.get(ANTECEDENT);
        let next = match antecedent >> 16 & 3 {
            0 => {
                let mut before = voice(regs, mem, antecedent);
                let next = before.get(NEXT);
                before.set(NEXT, v);
                next
            }
            list => {
                let top = LISTS[list as usize - 1];
                let next = regs.get(top);
                regs.set(top, v);
                next
            }
        };
        let stream = self.stream(v);
        (stream.list, stream.segment, stream.fraction) = (0, 0, 0.0);
        let mut s = voice(regs, mem, v);
        s.set(NEXT, next);
        s.set(POSITION, 0);
        for (e, phase) in [(&AMPLITUDE, param >> 28), (&FILTER, param >> 24 & 15)] {
            s.set(e.phase, phase);
            match phase {
                DELAY => s.set(e.count, s.get(e.delay) * 16),
                ATTACK => s.set(e.count, 0),
                HOLD => s.set(e.count, s.get(e.hold) * 16),
                _ => {}
            }
        }
        s.set(ACTIVE, 1);
    }

    pub fn method(
        &mut self,
        method: u32,
        param: u32,
        regs: &mut Regs,
        mem: &mut impl Memory,
    ) -> bool {
        regs.set(DECODED_METHOD, method);
        regs.set(DECODED_PARAM, param);
        let current = regs.get(CURRENT_VOICE);
        // Most methods store their parameter in the current voice's structure.
        let field = match method {
            0x300..=0x318 => Some(Field(method - 0x300, !0)),
            0x31c => Some(HRTF),
            0x360..=0x36c | 0x374 | 0x378 => Some(Field(method - 0x300, !0)),
            0x37c => {
                voice(regs, mem, current).set(PITCH, param >> 16);
                return false;
            }
            0x3a0 => Some(BUFFER_BASE),
            0x3a4 => Some(LOOP_START),
            0x3d8 => Some(POSITION),
            0x3dc => Some(BUFFER_END),
            _ => None,
        };
        if let Some(f) = field {
            voice(regs, mem, current).set(f, param);
            return false;
        }
        match method {
            0x120 => regs.set(ANTECEDENT, param),
            0x124 => self.start(param, regs, mem),
            0x128 => {
                self.stop(param & 0xffff, regs, mem);
                return true;
            }
            0x12c => {
                let mut s = voice(regs, mem, param);
                for e in [&AMPLITUDE, &FILTER] {
                    s.set(e.count, s.get(e.release) * 16);
                    s.set(e.phase, RELEASE);
                }
            }
            0x140 => voice(regs, mem, param).set(PAUSED, param >> 18 & 1),
            0x190 => self.segment_page = param,
            0x2f8 => regs.set(CURRENT_VOICE, param),
            0x2fc => self.locked[(current % VOICES) as usize] = param & 1 != 0,
            0x320 | 0x35c => {
                let list = usize::from(method == 0x35c);
                let s = self.stream(current);
                s.base[list] = param >> 8;
                s.count[list] = param & 0xff;
            }
            0x600..0x800 => {
                let page = self.segment_page.wrapping_mul(8);
                let at = regs.get(SEGMENT_TABLE).wrapping_add(page);
                mem.write32(at.wrapping_add(method - 0x600), param);
            }
            // Pages of sample and output buffers share one table.
            0x804 => self.page[0] = param,
            0x1800 => self.page[1] = param,
            0x808 | 0x1808 => {
                let page = self.page[usize::from(method == 0x1808)];
                let at = regs.get(PAGE_TABLE).wrapping_add(page.wrapping_mul(8));
                mem.write32(at, param & !0xfff);
            }
            _ => {} // mixing and 3D parameters: nothing audible yet
        }
        false
    }

    /// Process every listed voice for one frame.
    pub fn frame(&mut self, regs: &mut Regs, mem: &mut impl Memory) -> bool {
        let mut interrupt = false;
        for list in LISTS {
            let (current, next) = (list + 4, list + 8);
            regs.set(current, regs.get(list));
            for _ in 0..VOICES {
                let v = regs.get(current);
                if v & 0xffff == NO_VOICE {
                    break;
                }
                let s = voice(regs, mem, v);
                regs.set(next, s.get(NEXT));
                let s = voice(regs, mem, v);
                if !s.flag(ACTIVE) {
                    interrupt |= trap_idle(regs, v);
                } else if !s.flag(PAUSED) && !self.locked[(v % VOICES) as usize] {
                    interrupt |= self.play(v, regs, mem);
                }
                regs.set(current, regs.get(next));
            }
        }
        interrupt
    }

    /// Move a voice on by one frame of output.
    fn play(&mut self, v: u32, regs: &mut Regs, mem: &mut impl Memory) -> bool {
        let mut s = voice(regs, mem, v);
        let filter = s.step(&FILTER);
        let pitch = s.get(PITCH) as u16 as i16;
        let scale = s.get(PITCH_SCALE) as u8 as i8;
        s.step(&AMPLITUDE);
        if s.get(AMPLITUDE.phase) > RELEASE {
            self.stop(v, regs, mem);
            return true;
        }
        if s.flag(MULTIPASS) {
            return false; // its input is other voices' output
        }
        s.set(NEW_VOICE, 0);
        let octaves = (f32::from(pitch) + f32::from(scale) * 32.0 * filter) / 4096.0;
        let wanted = self.stream(v).fraction + SAMPLES as f32 * octaves.exp2();
        self.stream(v).fraction = wanted.fract();
        self.consume(v, wanted as u32, regs, mem)
    }

    /// Consume source samples, wrapping or moving between segments.
    fn consume(&mut self, v: u32, mut left: u32, regs: &mut Regs, mem: &mut impl Memory) -> bool {
        let mut interrupt = false;
        while left > 0 {
            let s = voice(regs, mem, v);
            let position = s.get(POSITION);
            let (streaming, persist, looping) = (s.flag(STREAM), s.flag(PERSIST), s.flag(LOOP));
            let (start, phase) = (s.get(LOOP_START), s.get(AMPLITUDE.phase));
            let mut end = s.get(BUFFER_END);
            let st = *self.stream(v);
            if streaming {
                if !persist && phase < RELEASE {
                    self.stop(v, regs, mem);
                    return true;
                }
                if st.count[st.list] == 0 {
                    // Ran dry: end the voice, or wait for more segments.
                    voice(regs, mem, v).set(POSITION, 0);
                    self.stream(v).segment = 0;
                    if persist {
                        notify(regs, mem, v, st.list as u32);
                    } else {
                        self.stop(v, regs, mem);
                        self.stream(v).list = 0;
                    }
                    return true;
                }
                let entry = (st.base[st.list] + st.segment) * 8;
                let at = regs.get(SEGMENT_TABLE).wrapping_add(entry + 4);
                end = (mem.read32(at) & 0xffff).saturating_sub(1);
            }
            let step = left.min((end + 1).saturating_sub(position));
            left -= step;
            let mut to = position + step;
            if to >= end {
                if streaming {
                    to = 0;
                    let s = self.stream(v);
                    s.segment += 1;
                    if s.segment >= s.count[s.list] {
                        (s.list, s.segment) = (1 - s.list, 0);
                        notify(regs, mem, v, st.list as u32);
                        interrupt = true;
                    }
                    left = left.saturating_sub(u32::from(step == 0));
                } else if looping && start < end {
                    to = start;
                } else if looping {
                    (to, left) = (start, 0);
                } else {
                    voice(regs, mem, v).set(POSITION, end);
                    self.stop(v, regs, mem);
                    return true;
                }
            }
            voice(regs, mem, v).set(POSITION, to);
        }
        interrupt
    }
}

/// A listed voice that is not playing stops the front end for the driver to unlink.
fn trap_idle(regs: &mut Regs, v: u32) -> bool {
    regs.set(DECODED_METHOD, IDLE_VOICE);
    regs.set(DECODED_PARAM, v);
    if regs.get(TRAP_ENABLES) & TRAP_IDLE_VOICE == 0 {
        return false;
    }
    let control = regs.get(FECTL) & !(FECTL_MODE | FECTL_REASON);
    regs.set(FECTL, control | FECTL_TRAPPED | FECTL_REASON);
    true
}
