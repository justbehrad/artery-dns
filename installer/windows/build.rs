// Embeds the freshly built artery.exe when ARTERY_EMBED_EXE points at it
// (release CI does this, producing a single-file offline installer).
// Without it the installer is a small bootstrapper: it uses an artery.exe
// placed beside it, or downloads the release asset and verifies its
// SHA-256 against the release SHA256SUMS.txt before installing anything.
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=ARTERY_EMBED_EXE");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let payload = out.join("payload.bin");
    match env::var("ARTERY_EMBED_EXE") {
        Ok(src) if !src.is_empty() => {
            fs::copy(&src, &payload).unwrap_or_else(|e| {
                panic!("ARTERY_EMBED_EXE={src}: cannot copy engine binary: {e}")
            });
            println!("cargo:rerun-if-changed={src}");
        }
        _ => {
            fs::write(&payload, []).expect("write empty payload");
        }
    }
    let rs = format!(
        "pub static EMBEDDED_ENGINE: &[u8] = include_bytes!({:?});\n",
        payload.to_string_lossy()
    );
    fs::write(out.join("payload.rs"), rs).expect("write payload.rs");
}
