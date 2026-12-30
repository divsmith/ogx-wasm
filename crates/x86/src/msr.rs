//! CPUID and model-specific registers, following xemu's `pentium3` (6/8/10) model.

use crate::*;

pub(crate) const CPUID_SIGNATURE: u32 = 0x68A;
/// FPU VME DE PSE TSC MSR PAE MCE CX8 APIC SEP MTRR PGE MCA CMOV PAT PSE36 MMX FXSR SSE
const CPUID_FEATURES: u32 = 0x0383_FBFF;
const CPUID_APIC: u32 = 1 << 9;

const APIC_BSP: u64 = 1 << 8;
const APIC_ENABLE: u64 = 1 << 11;
const APIC_BASE: u64 = 0xFFFF_F000;

/// Model-specific register storage.
#[derive(Debug, Clone)]
pub struct Msrs {
    pub apic_base: u64,
    pub sysenter_cs: u32,
    pub sysenter_esp: u32,
    pub sysenter_eip: u32,
    pub pat: u64,
    pub star: u64,
    pub misc_enable: u64,
    pub bndcfgs: u64,
    pub mtrr_var_base: [u64; 8],
    pub mtrr_var_mask: [u64; 8],
    /// 64K, two 16K, eight 4K.
    pub mtrr_fixed: [u64; 11],
    pub mtrr_def_type: u64,
    pub mcg_status: u64,
    pub mcg_ctl: u64,
    pub mce_banks: [u64; 40],
}

impl Default for Msrs {
    fn default() -> Self {
        Msrs {
            apic_base: 0xFEE0_0000 | APIC_ENABLE | APIC_BSP,
            sysenter_cs: 0,
            sysenter_esp: 0,
            sysenter_eip: 0,
            pat: 0x0007_0406_0007_0406,
            star: 0,
            misc_enable: 1,
            bndcfgs: 0,
            mtrr_var_base: [0; 8],
            mtrr_var_mask: [0; 8],
            mtrr_fixed: [0; 11],
            mtrr_def_type: 0,
            mcg_status: 0,
            mcg_ctl: 0,
            mce_banks: [0; 40],
        }
    }
}

fn fixed_index(msr: u32) -> Option<usize> {
    match msr {
        0x250 => Some(0),
        0x258 | 0x259 => Some((msr - 0x258) as usize + 1),
        0x268..=0x26F => Some((msr - 0x268) as usize + 3),
        _ => None,
    }
}

impl Cpu {
    pub(crate) fn cpuid(&mut self) {
        let leaf = self.regs[EAX];
        // Out-of-range basic and extended leaves return the highest basic leaf (there are
        // no extended leaves on this model).
        let leaf = if leaf > 2 { 2 } else { leaf };
        let (a, b, c, d) = match leaf {
            0 => (2, 0x756E_6547, 0x6C65_746E, 0x4965_6E69), // "GenuineIntel"
            1 => {
                let mut features = CPUID_FEATURES;
                if self.msrs.apic_base & APIC_ENABLE == 0 {
                    features &= !CPUID_APIC;
                }
                (CPUID_SIGNATURE, 0, 0, features)
            }
            _ => (0x0302_0101, 0, 0, 0x0C04_0841),
        };
        self.regs[EAX] = a;
        self.regs[EBX] = b;
        self.regs[ECX] = c;
        self.regs[EDX] = d;
    }

    /// RDMSR. Unknown MSRs read as zero, as in xemu.
    pub(crate) fn rdmsr<B: Bus>(&mut self, _bus: &mut B) -> R<()> {
        let index = self.regs[ECX];
        let m = &self.msrs;
        let v: u64 = match index {
            0x1B => m.apic_base,
            0x2A => 0xC504_0000,
            0x35 => 0x0001_0001,
            0x8B => 0x1_0000_0000, // microcode update revision
            0xFE => 0x508,         // MTRRcap: 8 variable, fixed, WC
            0x174 => m.sysenter_cs.into(),
            0x175 => m.sysenter_esp.into(),
            0x176 => m.sysenter_eip.into(),
            0x179 => 0x0100_010A, // MCG_CAP
            0x17A => m.mcg_status,
            0x17B => m.mcg_ctl,
            0x198 => 1000 | (4 << 40),
            0x1A0 => m.misc_enable,
            0x200..=0x20F => {
                let n = (index - 0x200) as usize / 2;
                if index & 1 == 0 {
                    m.mtrr_var_base[n]
                } else {
                    m.mtrr_var_mask[n]
                }
            }
            0x277 => m.pat,
            0x2FF => m.mtrr_def_type,
            0x400..=0x427 => m.mce_banks[(index - 0x400) as usize],
            0x800..=0x8FF => return Err(gp(0)), // x2APIC not present
            0xD90 => m.bndcfgs,
            0xC000_0081 => m.star,
            _ => fixed_index(index).map_or(0, |i| m.mtrr_fixed[i]),
        };
        self.regs[EAX] = v as u32;
        self.regs[EDX] = (v >> 32) as u32;
        Ok(())
    }

    /// WRMSR. Writes to unknown MSRs are ignored, as in xemu.
    pub(crate) fn wrmsr<B: Bus>(&mut self, _bus: &mut B) -> R<()> {
        let index = self.regs[ECX];
        let v = u64::from(self.regs[EAX]) | (u64::from(self.regs[EDX]) << 32);
        let m = &mut self.msrs;
        match index {
            0x1B => {
                if v & !(APIC_BSP | APIC_ENABLE | APIC_BASE) != 0 {
                    return Err(gp(0));
                }
                // Once disabled, the APIC cannot be re-enabled (as in xemu).
                let enable = m.apic_base & v & APIC_ENABLE;
                m.apic_base = (v & APIC_BASE) | (m.apic_base & APIC_BSP) | enable;
            }
            0x174 => m.sysenter_cs = v as u32 & 0xFFFF,
            0x175 => m.sysenter_esp = v as u32,
            0x176 => m.sysenter_eip = v as u32,
            0x17A => m.mcg_status = v,
            0x17B if v == 0 || v == u64::MAX => m.mcg_ctl = v,
            0x1A0 => m.misc_enable = v,
            0x200..=0x20F => {
                let n = (index - 0x200) as usize / 2;
                if index & 1 == 0 {
                    m.mtrr_var_base[n] = v;
                } else {
                    m.mtrr_var_mask[n] = v;
                }
            }
            0x277 => m.pat = v,
            0x2FF => m.mtrr_def_type = v,
            0x400..=0x427 => {
                let off = (index - 0x400) as usize;
                if off & 3 != 0 || v == 0 || v == u64::MAX {
                    m.mce_banks[off] = v;
                }
            }
            0x800..=0x8FF => return Err(gp(0)),
            0xD90 => m.bndcfgs = v,
            0xC000_0081 => m.star = v,
            _ => {
                if let Some(i) = fixed_index(index) {
                    m.mtrr_fixed[i] = v;
                }
            }
        }
        Ok(())
    }
}
