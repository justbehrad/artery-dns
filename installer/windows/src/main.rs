//! artery-setup — per-user Windows installer for the artery client.
//!
//! No admin rights, no new runtime: installs into
//! `%LOCALAPPDATA%\Programs\artery`, writes `client.json` (never overwriting
//! an existing one — it holds your PSK), creates Start-Menu/Desktop
//! shortcuts, optionally autostarts on login and/or points the Windows
//! system proxy at the local HTTP listener, and leaves a copy of itself in
//! the install dir as the uninstaller.
//!
//! Engine source, in order:
//!   1. `--exe <path>` — an artery.exe you already have;
//!   2. an `artery.exe` sitting beside this installer;
//!   3. the engine embedded at build time (release builds: single-file,
//!      fully offline);
//!   4. download from GitHub Releases, verified against the release
//!      SHA256SUMS.txt — fail-closed: no checksum match, no install.
//!
//! Usage:
//!   artery-setup.exe [--domain t.example.com --psk <PSK>]
//!                    [--resolvers 1.1.1.1,8.8.8.8] [--lang fa|en]
//!                    [--silent] [--no-autostart] [--system-proxy]
//!                    [--exe artery.exe] [--install-dir DIR]
//!   artery-setup.exe --uninstall [--purge]

mod sha256;

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

include!(concat!(env!("OUT_DIR"), "/payload.rs"));

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASE_BASE: &str =
    "https://github.com/justbehrad/artery-dns/releases/latest/download";
const ENGINE_ASSET: &str = "artery-windows-x86_64.exe";
const SOCKS_ADDR: &str = "127.0.0.1:1080";
const HTTP_ADDR: &str = "127.0.0.1:8080";
const DEFAULT_RESOLVERS: &str =
    "1.1.1.1,8.8.8.8,9.9.9.9,tcp://9.9.9.9:53,https://cloudflare-dns.com/dns-query";

#[derive(Default)]
struct Opts {
    domain: String,
    psk: String,
    resolvers: String,
    lang: String,
    exe: String,
    install_dir: String,
    silent: bool,
    no_autostart: bool,
    system_proxy: bool,
    uninstall: bool,
    purge: bool,
}

fn usage() -> ! {
    println!(
        "artery-setup {VERSION} — per-user Windows installer (no admin)\n\n\
         install:   artery-setup.exe [--domain D --psk K] [--resolvers a,b]\n\
         \x20           [--lang fa|en] [--silent] [--no-autostart] [--system-proxy]\n\
         \x20           [--exe artery.exe] [--install-dir DIR]\n\
         uninstall: artery-setup.exe --uninstall [--purge]\n\n\
         Without --domain/--psk you are prompted; pressing Enter installs a\n\
         template client.json you edit later. An existing client.json is\n\
         never overwritten. --purge also deletes client.json on uninstall."
    );
    exit(0)
}

fn parse_args() -> Opts {
    let mut o = Opts {
        lang: "en".into(),
        ..Default::default()
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut take = |o: &Opts| -> String {
            let _ = o;
            i += 1;
            args.get(i).cloned().unwrap_or_else(|| {
                eprintln!("artery-setup: {a} needs a value");
                exit(2)
            })
        };
        match a {
            "--domain" => o.domain = take(&o),
            "--psk" => o.psk = take(&o),
            "--resolvers" => o.resolvers = take(&o),
            "--lang" => o.lang = take(&o),
            "--exe" => o.exe = take(&o),
            "--install-dir" => o.install_dir = take(&o),
            "--silent" => o.silent = true,
            "--no-autostart" => o.no_autostart = true,
            "--system-proxy" => o.system_proxy = true,
            "--uninstall" => o.uninstall = true,
            "--purge" => o.purge = true,
            "-h" | "--help" => usage(),
            "--version" => {
                println!("artery-setup {VERSION}");
                exit(0)
            }
            other => {
                eprintln!("artery-setup: unknown flag {other} (try --help)");
                exit(2)
            }
        }
        i += 1;
    }
    if o.lang != "fa" && o.lang != "en" {
        eprintln!("artery-setup: --lang must be fa or en");
        exit(2)
    }
    o
}

fn die(msg: &str) -> ! {
    eprintln!("artery-setup: {msg}");
    exit(1)
}

fn prompt(label: &str) -> String {
    print!("{label}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() {
        return String::new();
    }
    line.trim().to_string()
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Renders client.json. Pure; unit-tested. `status_json_path` is relative:
/// the launchers run the client with the install dir as working directory,
/// which is also where the HUD looks.
pub fn render_client_json(domain: &str, psk: &str, resolvers_csv: &str, lang: &str) -> String {
    let resolvers: Vec<String> = resolvers_csv
        .split(',')
        .map(|r| r.trim())
        .filter(|r| !r.is_empty())
        .map(|r| format!("    \"{}\"", json_escape(r)))
        .collect();
    format!(
        "{{\n  \"socks_listen\": \"{SOCKS_ADDR}\",\n  \"http_listen\": \"{HTTP_ADDR}\",\n  \"domain\": \"{}\",\n  \"psk\": \"{}\",\n  \"resolvers\": [\n{}\n  ],\n  \"mode\": \"failover\",\n  \"query_payload\": 110,\n  \"down_payload\": 1100,\n  \"pad_pow2\": true,\n  \"pacing\": true,\n  \"lang\": \"{}\",\n  \"status_json_path\": \"status.json\",\n  \"status_json_interval_ms\": 1000\n}}\n",
        json_escape(domain),
        json_escape(psk),
        resolvers.join(",\n"),
        json_escape(lang),
    )
}

/// Finds the expected hash for `asset` in a SHA256SUMS.txt body.
/// Pure; unit-tested. Accepts both `hash  name` and `hash *name`.
pub fn expected_hash(sums: &str, asset: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        if name.trim_start_matches('*') == asset
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn install_dir(o: &Opts) -> PathBuf {
    if !o.install_dir.is_empty() {
        return PathBuf::from(&o.install_dir);
    }
    match env::var_os("LOCALAPPDATA") {
        Some(base) => PathBuf::from(base).join("Programs").join("artery"),
        None => die("LOCALAPPDATA is not set — pass --install-dir"),
    }
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    // curl.exe ships with Windows 10 1803+; using it keeps this binary
    // dependency-free (std has no TLS). -f: HTTP errors fail, no HTML saved.
    let status = Command::new("curl.exe")
        .args(["-fsSL", "--max-time", "300", "-o"])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("cannot run curl.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("download failed: {url}"))
    }
}

/// Obtains the engine binary into `dest`. Fail-closed on checksums.
fn obtain_engine(o: &Opts, dest: &Path) -> Result<&'static str, String> {
    if !o.exe.is_empty() {
        fs::copy(&o.exe, dest).map_err(|e| format!("--exe {}: {e}", o.exe))?;
        return Ok("--exe");
    }
    if let Ok(self_exe) = env::current_exe() {
        if let Some(dir) = self_exe.parent() {
            let beside = dir.join("artery.exe");
            if beside.is_file() && beside != dest {
                fs::copy(&beside, dest).map_err(|e| format!("{}: {e}", beside.display()))?;
                return Ok("artery.exe beside the installer");
            }
        }
    }
    if !EMBEDDED_ENGINE.is_empty() {
        fs::write(dest, EMBEDDED_ENGINE).map_err(|e| format!("write embedded engine: {e}"))?;
        return Ok("embedded in this installer (offline)");
    }
    // Bootstrapper path: download + verify, or install nothing.
    let tmp = dest.with_extension("download");
    let sums_path = dest.with_extension("sums");
    let cleanup = |msg: String| -> String {
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_file(&sums_path);
        msg
    };
    download(&format!("{RELEASE_BASE}/SHA256SUMS.txt"), &sums_path).map_err(cleanup)?;
    let sums = fs::read_to_string(&sums_path).map_err(|e| cleanup(e.to_string()))?;
    let want = expected_hash(&sums, ENGINE_ASSET)
        .ok_or_else(|| cleanup(format!("SHA256SUMS.txt has no entry for {ENGINE_ASSET} — refusing to install unverified")))?;
    download(&format!("{RELEASE_BASE}/{ENGINE_ASSET}"), &tmp).map_err(cleanup)?;
    let bytes = fs::read(&tmp).map_err(|e| cleanup(e.to_string()))?;
    let got = sha256::sha256_hex(&bytes);
    if got != want {
        return Err(cleanup(format!(
            "SHA256 MISMATCH for {ENGINE_ASSET} (got {got}, want {want}) — refusing to install"
        )));
    }
    fs::rename(&tmp, dest).map_err(|e| cleanup(e.to_string()))?;
    let _ = fs::remove_file(&sums_path);
    Ok("downloaded from GitHub Releases, SHA-256 verified")
}

fn write_launcher(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    if let Err(e) = fs::write(&path, body) {
        eprintln!("artery-setup: warning: cannot write {}: {e}", path.display());
    }
}

/// Creates a .lnk via WScript.Shell. Paths come from our own install dir;
/// single quotes are doubled for PowerShell string safety.
fn make_shortcut(link: &Path, target: &Path, workdir: &Path, desc: &str) {
    let q = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$sh = New-Object -ComObject WScript.Shell; \
         $l = $sh.CreateShortcut('{}'); \
         $l.TargetPath = '{}'; \
         $l.WorkingDirectory = '{}'; \
         $l.Description = '{}'; \
         $l.Save()",
        q(link),
        q(target),
        q(workdir),
        desc.replace('\'', "''"),
    );
    if let Some(parent) = link.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ok = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        eprintln!(
            "artery-setup: warning: shortcut {} not created (launchers in the install dir still work)",
            link.display()
        );
    }
}

fn reg(args: &[&str]) -> bool {
    Command::new("reg.exe")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const INET_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

fn set_autostart(dir: &Path, on: bool) {
    if on {
        let cmd = format!("\"{}\"", dir.join("artery-client.cmd").display());
        if !reg(&["add", RUN_KEY, "/v", "artery", "/t", "REG_SZ", "/d", &cmd, "/f"]) {
            eprintln!("artery-setup: warning: autostart registry entry failed");
        }
    } else {
        reg(&["delete", RUN_KEY, "/v", "artery", "/f"]);
    }
}

fn set_system_proxy(on: bool) {
    if on {
        reg(&["add", INET_KEY, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"]);
        reg(&["add", INET_KEY, "/v", "ProxyServer", "/t", "REG_SZ", "/d", HTTP_ADDR, "/f"]);
        reg(&[
            "add", INET_KEY, "/v", "ProxyOverride", "/t", "REG_SZ", "/d",
            "<local>;localhost;127.0.0.1", "/f",
        ]);
    } else {
        reg(&["add", INET_KEY, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "0", "/f"]);
    }
}

fn appdata_join(parts: &[&str]) -> Option<PathBuf> {
    let mut p = PathBuf::from(env::var_os("APPDATA")?);
    for part in parts {
        p.push(part);
    }
    Some(p)
}

fn install(o: &Opts) {
    let dir = install_dir(o);
    println!("== artery-setup {VERSION} ==");
    println!("install dir: {}", dir.display());
    fs::create_dir_all(&dir).unwrap_or_else(|e| die(&format!("cannot create {}: {e}", dir.display())));

    let engine = dir.join("artery.exe");
    match obtain_engine(o, &engine) {
        Ok(src) => println!("engine: artery.exe ({src})"),
        Err(e) => die(&e),
    }

    // GUI: if artery-gui.exe was downloaded beside this installer, install it
    // beside the engine too - the GUI looks for the engine next to itself,
    // so one download folder = one working install.
    if let Ok(self_exe) = env::current_exe() {
        if let Some(beside_dir) = self_exe.parent() {
            let gui_src = beside_dir.join("artery-gui.exe");
            let gui_dst = dir.join("artery-gui.exe");
            if gui_src.is_file() && gui_src != gui_dst {
                match fs::copy(&gui_src, &gui_dst) {
                    Ok(_) => println!("gui: artery-gui.exe installed beside the engine"),
                    Err(e) => {
                        eprintln!("artery-setup: warning: cannot copy {}: {e}", gui_src.display())
                    }
                }
            }
        }
    }
    write_launcher(
        &dir,
        "artery-gui.cmd",
        "@echo off\r\ncd /d \"%~dp0\"\r\n\"%~dp0artery-gui.exe\" %*\r\n",
    );

    // Config: prompt when interactive and not supplied; never overwrite.
    let cfg = dir.join("client.json");
    if cfg.is_file() {
        println!("client.json already exists — keeping it (it holds your PSK)");
    } else {
        let mut domain = o.domain.clone();
        let mut psk = o.psk.clone();
        if !o.silent && domain.is_empty() {
            domain = prompt("Tunnel domain (e.g. t.yourdomain.com), Enter to edit later: ");
        }
        if !o.silent && psk.is_empty() && !domain.is_empty() {
            psk = prompt("PSK (from `artery keygen` on the server): ");
        }
        let template = domain.is_empty() || psk.is_empty();
        if domain.is_empty() {
            domain = "t.yourdomain.com".into();
        }
        if psk.is_empty() {
            psk = "REPLACE_WITH_output_of_artery_keygen".into();
        }
        let resolvers = if o.resolvers.is_empty() {
            DEFAULT_RESOLVERS
        } else {
            &o.resolvers
        };
        fs::write(&cfg, render_client_json(&domain, &psk, resolvers, &o.lang))
            .unwrap_or_else(|e| die(&format!("cannot write {}: {e}", cfg.display())));
        if template {
            println!(
                "client.json is a TEMPLATE — edit {} (domain + psk) before starting",
                cfg.display()
            );
        } else {
            println!("client.json written for {domain}");
        }
    }

    write_launcher(
        &dir,
        "artery-client.cmd",
        "@echo off\r\ncd /d \"%~dp0\"\r\n\"%~dp0artery.exe\" client --config \"%~dp0client.json\" %*\r\n",
    );
    write_launcher(
        &dir,
        "artery-hud.cmd",
        "@echo off\r\ncd /d \"%~dp0\"\r\n\"%~dp0artery.exe\" hud --config \"%~dp0client.json\" %*\r\n",
    );
    write_launcher(
        &dir,
        "artery-scan.cmd",
        "@echo off\r\ncd /d \"%~dp0\"\r\n\"%~dp0artery.exe\" scan --config \"%~dp0client.json\" %*\r\npause\r\n",
    );
    write_launcher(
        &dir,
        "artery-uninstall.cmd",
        "@echo off\r\n\"%~dp0artery-setup.exe\" --uninstall %*\r\npause\r\n",
    );

    // Leave a copy of ourselves as the uninstaller (unless we already are it).
    if let Ok(self_exe) = env::current_exe() {
        let copy = dir.join("artery-setup.exe");
        if self_exe != copy {
            if let Err(e) = fs::copy(&self_exe, &copy) {
                eprintln!("artery-setup: warning: uninstaller copy failed: {e}");
            }
        }
    }

    if let Some(programs) = appdata_join(&["Microsoft", "Windows", "Start Menu", "Programs"]) {
        make_shortcut(
            &programs.join("Artery Client.lnk"),
            &dir.join("artery-client.cmd"),
            &dir,
            "artery DNS-tunnel client",
        );
        make_shortcut(
            &programs.join("Artery HUD.lnk"),
            &dir.join("artery-hud.cmd"),
            &dir,
            "artery dashboard",
        );
        make_shortcut(
            &programs.join("Artery Uninstall.lnk"),
            &dir.join("artery-uninstall.cmd"),
            &dir,
            "uninstall artery",
        );
    }
    if let Some(desktop) = env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Desktop")) {
        if desktop.is_dir() {
            make_shortcut(
                &desktop.join("Artery HUD.lnk"),
                &dir.join("artery-hud.cmd"),
                &dir,
                "artery dashboard",
            );
        }
    }

    set_autostart(&dir, !o.no_autostart);
    if o.system_proxy {
        set_system_proxy(true);
        println!("system proxy -> {HTTP_ADDR} (undo: artery-setup.exe --uninstall, or Windows proxy settings)");
    }

    println!("\nDone. Next steps:");
    println!("  1. Start \"Artery Client\" from the Start Menu");
    println!("  2. Open \"Artery HUD\" to watch resolver health");
    println!("  3. Point apps at SOCKS5 {SOCKS_ADDR} or HTTP proxy {HTTP_ADDR}");
    if !o.no_autostart {
        println!("  Autostart on login is ON (--no-autostart to skip next time).");
    }
    println!("  Unsigned binary: if SmartScreen warns, verify the SHA-256 on the");
    println!("  GitHub release page, then More info -> Run anyway.");
}

fn uninstall(o: &Opts) {
    let dir = install_dir(o);
    println!("== artery uninstall ==");
    set_autostart(&dir, false);
    set_system_proxy(false);
    if let Some(programs) = appdata_join(&["Microsoft", "Windows", "Start Menu", "Programs"]) {
        for name in ["Artery Client.lnk", "Artery HUD.lnk", "Artery Uninstall.lnk"] {
            let _ = fs::remove_file(programs.join(name));
        }
    }
    if let Some(desktop) = env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Desktop")) {
        let _ = fs::remove_file(desktop.join("Artery HUD.lnk"));
    }
    if !dir.is_dir() {
        println!("nothing installed at {}", dir.display());
        return;
    }
    // A running artery.exe locks its file; tell the user instead of failing
    // silently halfway.
    let engine = dir.join("artery.exe");
    if engine.is_file() && fs::remove_file(&engine).is_err() {
        die("artery.exe is still running — close the client/HUD windows and re-run uninstall");
    }
    for name in [
        "artery-client.cmd",
        "artery-hud.cmd",
        "artery-scan.cmd",
        "artery-uninstall.cmd",
        "status.json",
    ] {
        let _ = fs::remove_file(dir.join(name));
    }
    if o.purge {
        let _ = fs::remove_file(dir.join("client.json"));
    } else if dir.join("client.json").is_file() {
        println!("kept {} (your PSK) — --purge deletes it", dir.join("client.json").display());
    }
    // Remove our own copy last; if we are running from the install dir the
    // file is locked, so schedule a delayed delete via a temp batch file.
    let setup_copy = dir.join("artery-setup.exe");
    let running_from_install = env::current_exe().map(|p| p == setup_copy).unwrap_or(false);
    if running_from_install {
        let bat = env::temp_dir().join("artery-uninstall-cleanup.bat");
        let body = format!(
            "@echo off\r\nping 127.0.0.1 -n 3 >nul\r\ndel /q \"{}\" 2>nul\r\nrmdir \"{}\" 2>nul\r\ndel /q \"%~f0\"\r\n",
            setup_copy.display(),
            dir.display()
        );
        if fs::write(&bat, body).is_ok() {
            let _ = Command::new("cmd.exe").args(["/c", "start", "", "/min"]).arg(&bat).spawn();
        }
    } else {
        let _ = fs::remove_file(&setup_copy);
        let _ = fs::remove_dir(&dir);
    }
    println!("uninstalled. System proxy disabled, autostart removed.");
}

fn main() {
    let o = parse_args();
    if o.uninstall {
        uninstall(&o);
    } else {
        install(&o);
    }
}

#[cfg(test)]
mod tests {
    use super::{expected_hash, json_escape, render_client_json};

    #[test]
    fn config_rendering_escapes_and_sets_status_path() {
        let cfg = render_client_json("t.example.com", "ab\"c\\d", "1.1.1.1, 8.8.8.8", "fa");
        assert!(cfg.contains("\"domain\": \"t.example.com\""));
        assert!(cfg.contains("ab\\\"c\\\\d"));
        assert!(cfg.contains("\"status_json_path\": \"status.json\""));
        assert!(cfg.contains("\"lang\": \"fa\""));
        assert!(cfg.contains("\"1.1.1.1\""));
        assert!(cfg.contains("\"8.8.8.8\""));
    }

    #[test]
    fn json_escape_control_chars() {
        assert_eq!(json_escape("a\nb\tc"), "a\\nb\\tc");
        assert_eq!(json_escape("\u{1}"), "\\u0001");
    }

    #[test]
    fn checksum_line_parsing() {
        let sums = "abc123  other.bin\n\
                    BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD *artery-windows-x86_64.exe\n";
        assert_eq!(
            expected_hash(sums, "artery-windows-x86_64.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(expected_hash(sums, "missing.exe"), None);
        assert_eq!(expected_hash("not-a-hash  artery-windows-x86_64.exe", "artery-windows-x86_64.exe"), None);
    }
}
