//! Small hand-made DLLs for tests: the original ones are not in the repository. Other crates
//! get this module with the feature `test-dll`.

/// Image base of the DLLs.
pub const BASE: u32 = 0x1000_0000;
/// Where their code starts, relative to [`BASE`].
pub const CODE_RVA: u32 = 0x1000;

/// Builds a minimal DLL: one RWX section with the code at RVA 0x1000, the given imports
/// and exports (offsets into the code).
pub struct TestDll {
    pub imports: Vec<(&'static str, Vec<&'static str>)>,
}

impl TestDll {
    /// Import address table slots start at RVA 0x2200, one null-terminated table per DLL.
    pub fn iat(&self, name: &str) -> u32 {
        let mut slot = 0x2200;
        for (_, funcs) in &self.imports {
            for f in funcs {
                if *f == name {
                    return BASE + slot;
                }
                slot += 4;
            }
            slot += 4;
        }
        panic!("no import {name}")
    }

    pub fn build(&self, code: &[u8], exports: &[(&str, u32)]) -> Vec<u8> {
        let mut d = vec![0u8; 0x2200];
        let put = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let file = |rva: u32| (rva - CODE_RVA + 0x200) as usize;
        d[0..2].copy_from_slice(b"MZ");
        put(&mut d, 0x3C, 0x40);
        d[0x40..0x44].copy_from_slice(b"PE\0\0");
        d[0x44..0x46].copy_from_slice(&0x14Cu16.to_le_bytes());
        d[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
        d[0x54..0x56].copy_from_slice(&224u16.to_le_bytes());
        let opt = 0x58;
        d[opt..opt + 2].copy_from_slice(&0x10Bu16.to_le_bytes());
        put(&mut d, opt + 16, CODE_RVA);
        put(&mut d, opt + 28, BASE);
        put(&mut d, opt + 56, 0x3000);
        put(&mut d, opt + 60, 0x200);
        put(&mut d, opt + 92, 16);
        put(&mut d, opt + 96, 0x2800); // exports
        put(&mut d, opt + 104, 0x2000); // imports
        let s = opt + 224;
        d[s..s + 5].copy_from_slice(b".text");
        for (off, v) in [(8, 0x2000), (12, CODE_RVA), (16, 0x2000), (20, 0x200), (36, 0xE000_0020)] {
            put(&mut d, s + off, v);
        }
        d[file(CODE_RVA)..file(CODE_RVA) + code.len()].copy_from_slice(code);
        // Imports: descriptors at 0x2000, lookup tables at 0x2100, IATs at 0x2200,
        // names from 0x2400.
        let (mut desc, mut slot, mut name_at) = (0x2000, 0x2100, 0x2400);
        for (dll, funcs) in &self.imports {
            put(&mut d, file(desc), slot);
            put(&mut d, file(desc + 12), name_at);
            put(&mut d, file(desc + 16), slot + 0x100);
            d[file(name_at)..file(name_at) + dll.len()].copy_from_slice(dll.as_bytes());
            name_at += 0x20;
            for f in funcs {
                put(&mut d, file(slot), name_at);
                put(&mut d, file(slot + 0x100), name_at);
                d[file(name_at) + 2..file(name_at) + 2 + f.len()].copy_from_slice(f.as_bytes());
                name_at += 0x20;
                slot += 4;
            }
            slot += 4;
            desc += 20;
        }
        // Exports: directory at 0x2800, then functions, names, ordinals and strings.
        let n = exports.len() as u32;
        for (off, v) in [(16, 1), (20, n), (24, n), (28, 0x2840), (32, 0x2880), (36, 0x28C0)] {
            put(&mut d, file(0x2800 + off), v);
        }
        for (i, (name, off)) in exports.iter().enumerate() {
            let i = i as u32;
            put(&mut d, file(0x2840 + 4 * i), CODE_RVA + off);
            put(&mut d, file(0x2880 + 4 * i), 0x2900 + 0x20 * i);
            d[file(0x28C0 + 2 * i)..file(0x28C0 + 2 * i) + 2].copy_from_slice(&(i as u16).to_le_bytes());
            let at = file(0x2900 + 0x20 * i);
            d[at..at + name.len()].copy_from_slice(name.as_bytes());
        }
        d
    }
}

/// Appends `call [iat]`, the call of an import.
pub fn call_iat(code: &mut Vec<u8>, iat: u32) {
    code.extend_from_slice(&[0xFF, 0x15]);
    code.extend_from_slice(&iat.to_le_bytes());
}
