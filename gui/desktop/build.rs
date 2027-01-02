//! Gives the Windows program its icon, version information and manifest. Writes
//! the .res format itself, so that no resource compiler is needed: Microsoft's
//! linker takes the file as it is, GNU's wants it turned into an object first.

use std::path::{Path, PathBuf};
use std::{env, fs, process::Command};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=artery.ico");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res = out.join("artery.res");
    fs::write(&res, resources(&fs::read("artery.ico").unwrap(), &env::var("CARGO_PKG_VERSION").unwrap())).unwrap();
    let linked = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") { to_object(&res, &out) } else { res };
    println!("cargo:rustc-link-arg-bins={}", linked.display());
}

fn to_object(res: &Path, out: &Path) -> PathBuf {
    let object = out.join("artery-res.o");
    let tools = ["x86_64-w64-mingw32-windres", "windres"];
    let done = tools.iter().any(|t| Command::new(t).args(["-J", "res", "-O", "coff", "-i"]).arg(res).arg("-o").arg(&object).status().map_or(false, |s| s.success()));
    assert!(done, "windres is missing");
    object
}

fn resources(ico: &[u8], version: &str) -> Vec<u8> {
    let u16_at = |i: usize| u16::from_le_bytes([ico[i], ico[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([ico[i], ico[i + 1], ico[i + 2], ico[i + 3]]) as usize;
    let mut out = entry(0, 0, &[]); // the mark of a 32-bit .res file
    let count = u16_at(4);
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let at = 6 + 16 * i as usize;
        let (len, from) = (u32_at(at + 8), u32_at(at + 12));
        out.extend(entry(3, i + 1, &ico[from..from + len]));
        group.extend(&ico[at..at + 12]);
        group.extend((i + 1).to_le_bytes());
    }
    out.extend(entry(14, 1, &group));
    out.extend(entry(16, 1, &version_info(version)));
    out.extend(entry(24, 1, MANIFEST.as_bytes()));
    out
}

/// One resource: header with type and name as numbers, data, padding.
fn entry(kind: u16, name: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in [data.len() as u32, 32] {
        out.extend(n.to_le_bytes());
    }
    let language: u16 = if kind == 0 { 0 } else { 0x409 };
    for n in [0xffff, kind, 0xffff, name, 0, 0, if kind == 0 { 0 } else { 0x1030 }, language, 0, 0, 0, 0] {
        out.extend(n.to_le_bytes());
    }
    out.extend(data);
    pad(&mut out);
    out
}

fn pad(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

/// A node of the version tree: length, value length, type (1 = text), key, value
/// and children, each on a 4-byte boundary.
fn node(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0];
    out.extend((if text { value.len() / 2 } else { value.len() } as u16).to_le_bytes());
    out.extend(u16::from(text).to_le_bytes());
    out.extend(wide(key));
    pad(&mut out);
    out.extend(value);
    for child in children {
        pad(&mut out);
        out.extend(child);
    }
    let len = (out.len() as u16).to_le_bytes();
    out[..2].copy_from_slice(&len);
    out
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn version_info(version: &str) -> Vec<u8> {
    let parts: Vec<u32> = version.split(['.', '-']).filter_map(|p| p.parse().ok()).chain([0; 4]).take(4).collect();
    let (high, low) = (parts[0] << 16 | parts[1], parts[2] << 16 | parts[3]);
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let text = |key: &str, value: &str| node(key, true, &wide(value), &[]);
    let strings = [
        text("FileDescription", "Artery"),
        text("ProductName", "Artery"),
        text("FileVersion", version),
        text("ProductVersion", version),
        text("InternalName", "artery-gui"),
        text("OriginalFilename", "artery-gui.exe"),
        text("LegalCopyright", "MIT License"),
    ];
    let table = node("StringFileInfo", true, &[], &[node("040904b0", true, &[], &strings)]);
    let language = [0x409u16, 1200].into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let var = node("VarFileInfo", true, &[], &[node("Translation", false, &language, &[])]);
    node("VS_VERSION_INFO", false, &fixed, &[table, var])
}
