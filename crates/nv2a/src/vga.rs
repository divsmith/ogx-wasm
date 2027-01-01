//! The legacy VGA registers, reached through PRMVIO and PRMCIO.

const SEQUENCER_MASKS: [u8; 8] = [0x03, 0x3d, 0x0f, 0x3f, 0x0e, 0, 0, 0xff];
const GRAPHICS_MASKS: [u8; 9] = [0x0f, 0x0f, 0x0f, 0x1f, 0x03, 0x7b, 0x0f, 0x0f, 0xff];
const DISPLAY_ENABLED: u8 = 0x20;

pub struct Vga {
    misc: u8,
    feature: u8,
    /// Toggles on each read, so polls for either state finish.
    status: u8,
    attribute: [u8; 32],
    attribute_index: u8,
    attribute_data_next: bool,
    sequencer: [u8; 8],
    sequencer_index: u8,
    graphics: [u8; 16],
    graphics_index: u8,
    crtc: [u8; 256],
    crtc_index: u8,
}

impl Default for Vga {
    fn default() -> Self {
        Vga {
            misc: 1, // colour mode: CRTC registers at 0x3d4
            feature: 0,
            status: 0,
            attribute: [0; 32],
            attribute_index: 0,
            attribute_data_next: false,
            sequencer: [0; 8],
            sequencer_index: 0,
            graphics: [0; 16],
            graphics_index: 0,
            crtc: [0; 256],
            crtc_index: 0,
        }
    }
}

impl Vga {
    /// Colour and monochrome modes each hide the other's port range.
    fn hidden(&self, port: u32) -> bool {
        let range = if self.misc & 1 != 0 { 0x3b0 } else { 0x3d0 };
        port & !15 == range
    }

    pub fn read(&mut self, port: u32) -> u8 {
        if self.hidden(port) {
            return 0xff;
        }
        match port {
            0x3c0 if !self.attribute_data_next => self.attribute_index,
            0x3c1 if self.attribute_index & 31 < 0x15 => {
                self.attribute[usize::from(self.attribute_index & 31)]
            }
            0x3c4 => self.sequencer_index,
            0x3c5 => self.sequencer[usize::from(self.sequencer_index)],
            0x3ca => self.feature,
            0x3cc => self.misc,
            0x3ce => self.graphics_index,
            0x3cf => self.graphics[usize::from(self.graphics_index)],
            0x3b4 | 0x3d4 => self.crtc_index,
            0x3b5 | 0x3d5 => self.crtc[usize::from(self.crtc_index)],
            0x3ba | 0x3da => {
                self.attribute_data_next = false;
                self.status ^= 0x09;
                self.status
            }
            _ => 0,
        }
    }

    /// `crtc_block`: written through PRMCIO, which keeps the display enabled.
    pub fn write(&mut self, port: u32, val: u8, crtc_block: bool) {
        if self.hidden(port) {
            return;
        }
        match port {
            0x3c0 => {
                if self.attribute_data_next {
                    let index = usize::from(self.attribute_index & 31);
                    let mask = match index {
                        0x00..=0x0f => 0x3f,
                        0x10 => 0xef,
                        0x11 => 0xff,
                        0x12 => 0x3f,
                        0x13 | 0x14 => 0x0f,
                        _ => 0,
                    };
                    self.attribute[index] = val & mask;
                } else {
                    let enable = if crtc_block { DISPLAY_ENABLED } else { 0 };
                    self.attribute_index = (val | enable) & 0x3f;
                }
                self.attribute_data_next ^= true;
            }
            0x3c2 => self.misc = val & !0x10,
            0x3c4 => self.sequencer_index = val & 7,
            0x3c5 => {
                let index = usize::from(self.sequencer_index);
                self.sequencer[index] = val & SEQUENCER_MASKS[index];
            }
            0x3ce => self.graphics_index = val & 15,
            0x3cf => {
                let index = usize::from(self.graphics_index);
                self.graphics[index] = val & GRAPHICS_MASKS.get(index).unwrap_or(&0);
            }
            0x3b4 | 0x3d4 => self.crtc_index = val,
            0x3b5 | 0x3d5 => {
                let index = usize::from(self.crtc_index);
                if self.crtc[0x11] & 0x80 != 0 && index <= 7 {
                    // Timing registers are locked, except one line-compare bit.
                    if index == 7 {
                        self.crtc[7] = self.crtc[7] & !0x10 | val & 0x10;
                    }
                } else {
                    self.crtc[index] = val;
                }
            }
            0x3ba | 0x3da => self.feature = val & 0x10,
            _ => {}
        }
    }
}
