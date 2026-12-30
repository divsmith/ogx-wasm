//! Compares uniform-block byte layouts of the SPIR-V input (what xemu's
//! reflection-based uniform upload would use) with the layout WGSL derives for
//! naga's emitted text. A mismatch is silent data corruption at run time.
//!
//! usage: uniform-layout-check <dir>   (pairs of <name>.spv and <name>.wgsl)
use naga::{AddressSpace, Module, TypeInner};

/// (byte offset, size) of every scalar/vector leaf, in declaration order.
fn leaves(m: &Module, ty: naga::Handle<naga::Type>, base: u32, spv: bool, out: &mut Vec<(u32, u32)>) {
    match m.types[ty].inner {
        TypeInner::Scalar(s) => out.push((base, s.width as u32)),
        TypeInner::Vector { size, scalar } => out.push((base, size as u32 * scalar.width as u32)),
        TypeInner::Matrix { columns, rows, scalar } => {
            let col = rows as u32 * scalar.width as u32;
            // std140 rounds matrix column stride up to 16; WGSL uses the
            // column vector's alignment.
            let stride = if spv {
                16
            } else if rows as u32 == 2 {
                2 * scalar.width as u32
            } else {
                4 * scalar.width as u32
            };
            for c in 0..columns as u32 {
                out.push((base + c * stride, col));
            }
        }
        TypeInner::Array { base: elem, size, stride } => {
            let n = match size {
                naga::ArraySize::Constant(n) => n.get(),
                _ => 0,
            };
            for i in 0..n {
                leaves(m, elem, base + i * stride, spv, out);
            }
        }
        TypeInner::Struct { ref members, .. } => {
            for mem in members {
                leaves(m, mem.ty, base + mem.offset, spv, out);
            }
        }
        _ => {}
    }
}

fn blocks(m: &Module, spv: bool) -> Vec<(u32, Vec<(u32, u32)>)> {
    let mut v: Vec<_> = m
        .global_variables
        .iter()
        .filter(|(_, g)| g.space == AddressSpace::Uniform)
        .map(|(_, g)| {
            let mut out = Vec::new();
            leaves(m, g.ty, 0, spv, &mut out);
            (g.binding.as_ref().map_or(0, |b| b.binding), out)
        })
        .collect();
    v.sort_by_key(|b| b.0);
    v
}

fn main() {
    let dir = std::env::args().nth(1).expect("usage: uniform-layout-check <dir>");
    let (mut checked, mut bad) = (0, Vec::new());
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    for p in names.iter().filter(|p| p.extension().is_some_and(|e| e == "spv")) {
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        let spv = naga::front::spv::parse_u8_slice(&std::fs::read(p).unwrap(), &Default::default());
        let wgsl = naga::front::wgsl::parse_str(
            &std::fs::read_to_string(p.with_extension("wgsl")).unwrap(),
        );
        match (spv, wgsl) {
            (Ok(a), Ok(b)) => {
                checked += 1;
                if blocks(&a, true) != blocks(&b, false) {
                    bad.push(name);
                }
            }
            (a, b) => bad.push(format!("{name} (unparsed: spv={} wgsl={})", a.is_ok(), b.is_ok())),
        }
    }
    let list: Vec<String> = bad.iter().map(|n| format!("\"{n}\"")).collect();
    println!("{{\"checked\": {checked}, \"mismatched\": [{}]}}", list.join(", "));
}
