//! Puts the name and the version of the dock in the program, which Windows shows in its properties and in the
//! Task Manager. Without them it is a file that nobody can tell anything about. Written by hand, as it is little.

use std::{env, fs, path::Path};

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn pad(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

/// A block of a version resource: its length, that of its value, whether that is text, its name, the value, and more blocks
fn block(name: &str, value: &[u8], text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let long = if text { value.len() / 2 } else { value.len() } as u16;
    let mut v = [[0, 0], long.to_le_bytes(), (text as u16).to_le_bytes()].concat();
    v.extend(wide(name));
    pad(&mut v);
    v.extend(value);
    for b in inside {
        pad(&mut v);
        v.extend(b);
    }
    let all = (v.len() as u16).to_le_bytes();
    v[..2].copy_from_slice(&all);
    v
}

/// One resource with a number for its kind and its name, as in a .res file
fn resource(kind: u16, name: u16, language: u16, data: &[u8]) -> Vec<u8> {
    let mut v = (data.len() as u32).to_le_bytes().to_vec();
    v.extend(32u32.to_le_bytes());
    v.extend([0xffff, kind, 0xffff, name].into_iter().flat_map(u16::to_le_bytes));
    v.extend(0u32.to_le_bytes());
    v.extend([if kind == 0 { 0 } else { 0x30 }, language].into_iter().flat_map(u16::to_le_bytes));
    v.extend([0; 8]);
    v.extend(data);
    pad(&mut v);
    v
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u32> = version.split(['.', '-']).take(3).map(|p| p.parse().unwrap_or(0)).collect();
    let (high, low) = (n[0] << 16 | n[1], n[2] << 16);
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let says = [
        ("CompanyName", "lowdock on GitHub (zakisserious)"),
        ("FileDescription", "lowdock"),
        ("FileVersion", &version),
        ("InternalName", "lowdock"),
        ("LegalCopyright", "MIT License, github.com/zakisserious/lowdock"),
        ("OriginalFilename", "lowdock.exe"),
        ("ProductName", "lowdock"),
        ("ProductVersion", &version),
    ];
    let strings: Vec<_> = says.iter().map(|(k, v)| block(k, &wide(v), true, &[])).collect();
    let table = block("StringFileInfo", &[], true, &[block("040904b0", &[], true, &strings)]);
    let language: Vec<u8> = [0x409u16, 0x4b0].into_iter().flat_map(u16::to_le_bytes).collect();
    let vars = block("VarFileInfo", &[], true, &[block("Translation", &language, false, &[])]);
    let mut res = resource(0, 0, 0, &[]);
    res.extend(resource(16, 1, 0x409, &block("VS_VERSION_INFO", &fixed, false, &[table, vars])));
    let to = Path::new(&env::var("OUT_DIR").unwrap()).join("lowdock.res");
    fs::write(&to, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", to.display());
}
