//! artery-gui — easy desktop GUI for artery, with an optional MasterDnsVPN
//! sidecar engine. Original code; see docs/EXTERNAL-ENGINES.md for the
//! licence boundary (WhiteDNS is proprietary and nothing of it is used here;
//! MasterDnsVPN is MIT and is only ever spawned as a user-supplied binary).
//!
//! Shape: a std-only Rust binary serving one embedded page on 127.0.0.1.
//! The page manages profiles and starts/stops the engine child process;
//! live numbers come from artery's status.json contract (read-only).
//! Closing the GUI never kills a tunnel it started unless the user pressed
//! disconnect first — engines are independent processes.
//!
//! Security (loopback is not a trust boundary):
//! - binds 127.0.0.1 only, exact Host allowlist (DNS-rebinding defence);
//! - per-launch OS-entropy token required on every /api route, compared in
//!   constant time; mutations also need a custom header + JSON content type
//!   and a loopback Origin when present (CSRF defence); no CORS headers;
//! - profile keys are write-only through the API and never logged/rendered;
//! - engines are a fixed allowlist of file names beside this binary — no
//!   PATH lookup, no shell, no API-supplied path/args; keys never in argv;
//! - profiles/configs live in the per-user data dir (0700/0600 on Unix),
//!   written atomically; profile ids are server-generated.

mod json;

use json::Json;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const UI_HTML: &str = include_str!("ui.html");
const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 64 * 1024;
const MAX_STATUS: u64 = 512 * 1024;
const LOG_TAIL: usize = 8 * 1024;

// ---------------------------------------------------------------- profiles

#[derive(Clone, Debug)]
struct Profile {
    id: String,
    name: String,
    engine: String, // "artery" | "masterdns"
    domain: String,
    key: String,
    resolvers: Vec<String>,
    socks_port: u64,
    http_port: u64, // local HTTP proxy listener (system proxy points here)
    preset: String, // "survival" | "balanced" | "speed"
    system_proxy: bool,
}

impl Profile {
    fn to_json(&self, with_key: bool) -> Json {
        let mut pairs = vec![
            ("id", Json::Str(self.id.clone())),
            ("name", Json::Str(self.name.clone())),
            ("engine", Json::Str(self.engine.clone())),
            ("domain", Json::Str(self.domain.clone())),
            ("has_key", Json::Bool(!self.key.is_empty())),
            (
                "resolvers",
                Json::Arr(self.resolvers.iter().cloned().map(Json::Str).collect()),
            ),
            ("socks_port", Json::Num(self.socks_port as f64)),
            ("http_port", Json::Num(self.http_port as f64)),
            ("preset", Json::Str(self.preset.clone())),
            ("system_proxy", Json::Bool(self.system_proxy)),
        ];
        if with_key {
            pairs.push(("key", Json::Str(self.key.clone())));
        }
        Json::obj(pairs)
    }
    fn from_json(v: &Json) -> Option<Profile> {
        Some(Profile {
            id: v.get("id")?.as_str()?.to_string(),
            name: v.get("name")?.as_str()?.to_string(),
            engine: v.get("engine")?.as_str()?.to_string(),
            domain: v.get("domain")?.as_str()?.to_string(),
            key: v
                .get("key")
                .and_then(|k| k.as_str())
                .unwrap_or("")
                .to_string(),
            resolvers: v
                .get("resolvers")?
                .as_arr()?
                .iter()
                .filter_map(|r| r.as_str().map(|s| s.to_string()))
                .collect(),
            socks_port: v.get("socks_port")?.as_u64()?,
            // Profiles saved before http_port existed keep working (8080 was
            // the only possible value back then).
            http_port: v.get("http_port").and_then(|v| v.as_u64()).unwrap_or(8080),
            preset: v.get("preset")?.as_str()?.to_string(),
            system_proxy: v.get("system_proxy").and_then(|b| b.as_bool()).unwrap_or(false),
        })
    }
}

fn valid_domain(d: &str) -> bool {
    !d.is_empty()
        && d.len() <= 253
        && d.contains('.')
        && !d.starts_with(['.', '-'])
        && !d.ends_with(['.', '-'])
        && d.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && d.split('.').all(|label| !label.is_empty() && label.len() <= 63)
}

fn valid_resolver(r: &str) -> bool {
    // ip, ip:port, [ipv6]:port, or scheme://host for artery DoH/DoT entries.
    // No whitespace/control/quotes ever: one resolver per line in files.
    !r.is_empty()
        && r.len() <= 255
        && r.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '/' | '-' | '_' | '[' | ']')
        })
        && !r.contains("..")
}

fn validate(p: &Profile) -> Result<(), String> {
    if p.name.is_empty() || p.name.chars().count() > 64 || p.name.chars().any(|c| c.is_control()) {
        return Err("name must be 1..64 visible characters".into());
    }
    if !matches!(p.engine.as_str(), "artery" | "masterdns") {
        return Err("engine must be artery or masterdns".into());
    }
    if !valid_domain(&p.domain) {
        return Err("domain is not a valid tunnel domain".into());
    }
    if p.key.len() > 512 || p.key.chars().any(|c| c.is_control()) {
        return Err("key is too long or contains control characters".into());
    }
    if p.resolvers.is_empty() || p.resolvers.len() > 512 {
        return Err("need 1..512 resolvers".into());
    }
    if let Some(bad) = p.resolvers.iter().find(|r| !valid_resolver(r)) {
        return Err(format!("invalid resolver entry: {bad}"));
    }
    if !(1024..=65535).contains(&p.socks_port) {
        return Err("socks_port must be 1024..65535".into());
    }
    if !(1024..=65535).contains(&p.http_port) {
        return Err("http_port must be 1024..65535".into());
    }
    if p.http_port == p.socks_port {
        return Err("http_port must differ from socks_port".into());
    }
    if !matches!(p.preset.as_str(), "survival" | "balanced" | "speed") {
        return Err("preset must be survival, balanced or speed".into());
    }
    // The #1 "the GUI does not work" cause: a mistyped PSK. The engine would
    // exit at startup and the GUI looked broken with no explanation. The
    // artery PSK is exactly the 43-char base64 (32 bytes) from `artery keygen`.
    if p.engine == "artery" && !p.key.is_empty() && !valid_artery_psk(&p.key) {
        return Err("artery PSK must be the 43-character base64 string printed by `artery keygen` (32 bytes) - copy it exactly, without a leading \"psk:\"".into());
    }
    Ok(())
}

/// Standard-alphabet base64, no padding, decoding to exactly 32 bytes
/// (43 chars) - the exact format of `artery keygen` output.
fn valid_artery_psk(k: &str) -> bool {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let t = k.trim();
    if t.chars().count() != 43 || !t.chars().all(|c| ALPHABET.contains(c)) {
        return false;
    }
    let mut bits = 0u32;
    let mut out = 0usize;
    for c in t.chars() {
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out += 1;
        }
    }
    out == 32
}

// ------------------------------------------------------------- config files

fn render_artery_client_json(p: &Profile, status_path: &Path) -> String {
    let resolvers = p
        .resolvers
        .iter()
        .map(|r| format!("    {}", json::escape(r)))
        .collect::<Vec<_>>()
        .join(",\n");
    let mode = match p.preset.as_str() {
        "speed" => "aggregate",
        "balanced" => "roundrobin",
        _ => "failover",
    };
    format!(
        "{{\n  \"socks_listen\": \"127.0.0.1:{}\",\n  \"http_listen\": \"127.0.0.1:{}\",\n  \"domain\": {},\n  \"psk\": {},\n  \"resolvers\": [\n{}\n  ],\n  \"mode\": \"{}\",\n  \"query_payload\": 110,\n  \"down_payload\": 1100,\n  \"pad_pow2\": true,\n  \"pacing\": true,\n  \"status_json_path\": {},\n  \"status_json_interval_ms\": 1000\n}}\n",
        p.socks_port,
        p.http_port,
        json::escape(&p.domain),
        json::escape(&p.key),
        resolvers,
        mode,
        json::escape(&status_path.to_string_lossy()),
    )
}

fn toml_string(s: &str) -> String {
    // JSON string escaping is a valid TOML basic-string subset for our inputs
    // (validation already rejects control characters).
    json::escape(s)
}

fn render_masterdns_toml(p: &Profile) -> String {
    // Minimal config in artery's own words, hardened defaults: AES-256-GCM,
    // loopback listen only, no sample SOCKS credentials, no interactive stats.
    let (dup, setup_dup) = match p.preset.as_str() {
        "speed" => (1, 2),
        "balanced" => (2, 3),
        _ => (3, 4),
    };
    format!(
        "# Generated by artery-gui for a MasterDnsVPN sidecar profile.\n\
         DOMAINS = [{}]\n\
         DATA_ENCRYPTION_METHOD = 5\n\
         ENCRYPTION_KEY = {}\n\
         PROTOCOL_TYPE = \"SOCKS5\"\n\
         LISTEN_IP = \"127.0.0.1\"\n\
         LISTEN_PORT = {}\n\
         SOCKS5_AUTH = false\n\
         RESOLVER_BALANCING_STRATEGY = 9\n\
         PACKET_DUPLICATION_COUNT = {}\n\
         SETUP_PACKET_DUPLICATION_COUNT = {}\n\
         RECHECK_INACTIVE_SERVERS_ENABLED = true\n\
         AUTO_DISABLE_TIMEOUT_SERVERS = true\n\
         INTERACTIVE_STATS_ENABLED = false\n\
         LOG_LEVEL = \"INFO\"\n",
        toml_string(&p.domain),
        toml_string(&p.key),
        p.socks_port,
        dup,
        setup_dup,
    )
}

fn render_resolvers_file(p: &Profile) -> String {
    let mut out = String::from("# Generated by artery-gui; one resolver per line.\n");
    for r in &p.resolvers {
        out.push_str(r);
        out.push('\n');
    }
    out
}


// ------------------------------------------------------------ config import

fn quoted_strings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut value = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(n) = chars.next() {
                            value.push(n);
                        }
                    }
                    '"' => break,
                    c => value.push(c),
                }
            }
            out.push(value);
        }
    }
    out
}

fn toml_value<'a>(lines: &[&'a str], key: &str) -> Option<&'a str> {
    lines.iter().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        if k.trim().eq_ignore_ascii_case(key) {
            Some(v.trim())
        } else {
            None
        }
    })
}

/// Parse a config the user pastes into the GUI on their own machine:
/// an artery client.json, a MasterDnsVPN client_config.toml, or plain
/// key=value lines (domain / key / psk / resolver). Generic fields only;
/// no third-party proprietary format is reproduced. The imported key is
/// stored like any profile key and never returned by the API.
fn parse_import(text: &str, name: &str) -> Result<Profile, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("paste a config first".into());
    }
    let mut profile = Profile {
        id: String::new(),
        name: if name.trim().is_empty() {
            "imported".to_string()
        } else {
            name.trim().to_string()
        },
        engine: "artery".into(),
        domain: String::new(),
        key: String::new(),
        resolvers: Vec::new(),
        socks_port: 1080,
        http_port: 8080,
        preset: "survival".into(),
        system_proxy: false,
    };
    if text.starts_with('{') {
        let doc = json::parse(text).map_err(|e| format!("invalid JSON config: {e}"))?;
        profile.domain = doc
            .get("domain")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        profile.key = doc
            .get("psk")
            .or_else(|| doc.get("key"))
            .or_else(|| doc.get("encryption_key"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(items) = doc.get("resolvers").and_then(|v| v.as_arr()) {
            profile.resolvers = items
                .iter()
                .filter_map(|r| r.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect();
        }
        if let Some(listen) = doc.get("socks_listen").and_then(|v| v.as_str()) {
            if let Some(port) = listen.rsplit(':').next().and_then(|p| p.parse::<u64>().ok()) {
                profile.socks_port = port;
            }
        }
        if let Some(listen) = doc.get("http_listen").and_then(|v| v.as_str()) {
            if let Some(port) = listen.rsplit(':').next().and_then(|p| p.parse::<u64>().ok()) {
                profile.http_port = port;
            }
        }
        if let Some(engine) = doc.get("engine").and_then(|v| v.as_str()) {
            profile.engine = engine.to_string();
        }
    } else {
        let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();
        if let Some(domains) = toml_value(&lines, "DOMAINS") {
            profile.engine = "masterdns".into();
            if let Some(first) = quoted_strings(domains).into_iter().next() {
                profile.domain = first.to_ascii_lowercase();
            }
        }
        if let Some(v) = toml_value(&lines, "ENCRYPTION_KEY") {
            profile.engine = "masterdns".into();
            profile.key = quoted_strings(v).into_iter().next().unwrap_or_default();
        }
        if let Some(v) = toml_value(&lines, "LISTEN_PORT") {
            if let Ok(port) = v.trim_matches('"').parse::<u64>() {
                profile.socks_port = port;
            }
        }
        for line in &lines {
            if let Some((k, v)) = line.split_once('=') {
                let value = v.trim().trim_matches('"').trim_matches('\'');
                match k.trim().to_ascii_lowercase().as_str() {
                    "domain" => profile.domain = value.to_ascii_lowercase(),
                    "key" | "psk" => profile.key = value.to_string(),
                    "resolver" | "resolvers" => {
                        for r in value.split([',', ' ', ';']) {
                            if !r.trim().is_empty() {
                                profile.resolvers.push(r.trim().to_string());
                            }
                        }
                    }
                    "socks_port" | "port" => {
                        if let Ok(port) = value.parse::<u64>() {
                            profile.socks_port = port;
                        }
                    }
                    _ => {}
                }
            } else if valid_resolver(line) && line.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '[') {
                // Bare resolver lines, as in a resolvers file pasted together
                // with the config above them.
                profile.resolvers.push(line.to_string());
            }
        }
    }
    if profile.resolvers.is_empty() {
        profile.resolvers = vec!["1.1.1.1".into(), "8.8.8.8".into(), "9.9.9.9".into()];
    }
    profile.resolvers.dedup();
    validate(&profile)?;
    if profile.key.is_empty() {
        return Err("config has no key; add the key in the profile form after import".into());
    }
    Ok(profile)
}

// ------------------------------------------------------------------- state

struct Running {
    child: Child,
    engine: String,
    profile_id: String,
    system_proxy_set: bool,
}

struct App {
    data_dir: PathBuf,
    exe_dir: PathBuf,
    token: String,
    port: u16,
    profiles: Mutex<Vec<Profile>>,
    running: Mutex<Option<Running>>,
    scan_child: Mutex<Option<Child>>,
}

impl App {
    fn profiles_path(&self) -> PathBuf {
        self.data_dir.join("profiles.json")
    }
    fn status_path(&self) -> PathBuf {
        self.data_dir.join("status.json")
    }
    fn log_path(&self) -> PathBuf {
        self.data_dir.join("engine.log")
    }
    fn save_profiles(&self, profiles: &[Profile]) -> Result<(), String> {
        let doc = Json::obj(vec![(
            "profiles",
            Json::Arr(profiles.iter().map(|p| p.to_json(true)).collect()),
        )]);
        write_atomic_private(&self.profiles_path(), doc.to_string_compact().as_bytes())
    }
    fn load_profiles(&self) -> Vec<Profile> {
        let Ok(text) = fs::read_to_string(self.profiles_path()) else {
            return Vec::new();
        };
        let Ok(doc) = json::parse(&text) else {
            return Vec::new();
        };
        doc.get("profiles")
            .and_then(|a| a.as_arr())
            .map(|items| items.iter().filter_map(Profile::from_json).collect())
            .unwrap_or_default()
    }
    fn engine_binary(&self, engine: &str) -> Option<PathBuf> {
        // Fixed allowlist of FILE NAMES (no PATH, no API-supplied path),
        // searched in every place a real install puts them: beside this
        // binary, the working dir, the data dir, and (Windows) the
        // artery-setup install dirs. This is the fix for "the GUI opens but
        // connect always says engine not found": the release shipped
        // artery-gui.exe and artery.exe as two separate downloads.
        let names: &[&str] = match engine {
            "artery" => &["artery.exe", "artery"],
            _ => &[
                "masterdns-client.exe",
                "masterdns-client",
                "MasterDnsVPN_Client_Windows_AMD64.exe",
                "MasterDnsVPN_Client_Linux_AMD64",
                "MasterDnsVPN_Client_MacOS_ARM64",
                "MasterDnsVPN_Client_MacOS_AMD64",
            ],
        };
        let mut dirs: Vec<PathBuf> = vec![self.exe_dir.clone(), self.data_dir.clone()];
        if let Ok(cwd) = std::env::current_dir() {
            dirs.push(cwd);
        }
        #[cfg(windows)]
        if let Some(v) = std::env::var_os("LOCALAPPDATA") {
            let base = PathBuf::from(v);
            dirs.push(base.join("artery"));
            dirs.push(base.join("Programs").join("artery"));
        }
        names
            .iter()
            .flat_map(|n| dirs.iter().map(move |d| d.join(n)))
            .find(|p| p.is_file())
    }

    fn engine_not_found_msg(&self, engine: &str) -> String {
        format!(
            "{} engine binary not found - looked beside artery-gui, in the working dir, in {} and on Windows in %LOCALAPPDATA%\\artery and %LOCALAPPDATA%\\Programs\\artery. Download artery-windows-x86_64.exe (or the artery-gui bundle zip) and put artery.exe beside artery-gui.exe, then retry",
            engine,
            self.data_dir.display()
        )
    }
    fn redact(&self, text: &str) -> String {
        let mut out = text.to_string();
        if let Ok(profiles) = self.profiles.lock() {
            for p in profiles.iter() {
                if p.key.len() >= 8 {
                    out = out.replace(&p.key, "[redacted]");
                }
            }
        }
        out
    }
    fn log_tail(&self) -> String {
        let Ok(bytes) = fs::read(self.log_path()) else {
            return String::new();
        };
        let start = bytes.len().saturating_sub(LOG_TAIL);
        self.redact(&String::from_utf8_lossy(&bytes[start..]))
    }
}

// -------------------------------------------------------------- fs helpers

fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create data dir: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn write_atomic_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("path has no parent")?;
    ensure_private_dir(dir)?;
    let tmp = dir.join(format!(
        ".tmp-{}-{}",
        std::process::id(),
        random_hex(6)?
    ));
    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts
            .open(&tmp)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        f.write_all(bytes)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot replace {}: {e}", path.display())
    })
}

fn default_data_dir() -> PathBuf {
    if let Ok(v) = std::env::var("ARTERY_GUI_DATA") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(v) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(v).join("artery-gui");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(v) = std::env::var("HOME") {
            return PathBuf::from(v)
                .join("Library/Application Support/artery-gui");
        }
    }
    if let Ok(v) = std::env::var("XDG_DATA_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v).join("artery-gui");
        }
    }
    if let Ok(v) = std::env::var("HOME") {
        return PathBuf::from(v).join(".local/share/artery-gui");
    }
    PathBuf::from("artery-gui-data")
}

// ------------------------------------------------------------------ random

fn random_bytes(n: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; n];
    #[cfg(unix)]
    {
        let mut f = fs::File::open("/dev/urandom")
            .map_err(|e| format!("OS entropy unavailable: {e}"))?;
        f.read_exact(&mut buf)
            .map_err(|e| format!("OS entropy unavailable: {e}"))?;
        return Ok(buf);
    }
    #[cfg(windows)]
    {
        // BCryptGenRandom with BCRYPT_USE_SYSTEM_PREFERRED_RNG (0x2).
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                alg: *mut std::ffi::c_void,
                buf: *mut u8,
                len: u32,
                flags: u32,
            ) -> i32;
        }
        let status = unsafe {
            BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), n as u32, 0x2)
        };
        if status != 0 {
            return Err("OS entropy unavailable".into());
        }
        return Ok(buf);
    }
    #[allow(unreachable_code)]
    Err("OS entropy unavailable on this platform".into())
}

fn random_hex(bytes: usize) -> Result<String, String> {
    Ok(random_bytes(bytes)?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

// ------------------------------------------------------------ system proxy

#[cfg(windows)]
fn reg(args: &[&str]) -> Option<String> {
    let out = Command::new("reg.exe").args(args).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(windows)]
const INET_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

/// Set the Windows system proxy to artery's HTTP listener, remembering the
/// previous values in the data dir so disconnect restores them exactly.
fn system_proxy_on(app: &App, http_port: u64) -> bool {
    #[cfg(windows)]
    {
        let prev_enable = reg(&["query", INET_KEY, "/v", "ProxyEnable"])
            .and_then(|s| s.split_whitespace().last().map(|v| v.to_string()))
            .unwrap_or_else(|| "0x0".into());
        let prev_server = reg(&["query", INET_KEY, "/v", "ProxyServer"])
            .and_then(|s| {
                s.lines()
                    .find(|l| l.contains("ProxyServer"))
                    .and_then(|l| l.split("REG_SZ").nth(1))
                    .map(|v| v.trim().to_string())
            })
            .unwrap_or_default();
        let saved = Json::obj(vec![
            ("enable", Json::Str(prev_enable)),
            ("server", Json::Str(prev_server)),
        ]);
        let _ = write_atomic_private(
            &app.data_dir.join("system-proxy-prev.json"),
            saved.to_string_compact().as_bytes(),
        );
        reg(&["add", INET_KEY, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"]);
        reg(&[
            "add",
            INET_KEY,
            "/v",
            "ProxyServer",
            "/t",
            "REG_SZ",
            "/d",
            &format!("127.0.0.1:{http_port}"),
            "/f",
        ]);
        reg(&["add", INET_KEY, "/v", "ProxyOverride", "/t", "REG_SZ", "/d", "<local>;localhost;127.0.0.1", "/f"]);
        return true;
    }
    #[allow(unreachable_code)]
    {
        let _ = app;
        let _ = http_port;
        false
    }
}

fn system_proxy_restore(app: &App) {
    #[cfg(windows)]
    {
        let path = app.data_dir.join("system-proxy-prev.json");
        let prev = fs::read_to_string(&path)
            .ok()
            .and_then(|t| json::parse(&t).ok());
        let enable = prev
            .as_ref()
            .and_then(|v| v.get("enable"))
            .and_then(|v| v.as_str())
            .unwrap_or("0x0");
        let was_on = enable.ends_with('1');
        if was_on {
            if let Some(server) = prev
                .as_ref()
                .and_then(|v| v.get("server"))
                .and_then(|v| v.as_str())
            {
                if !server.is_empty() {
                    reg(&["add", INET_KEY, "/v", "ProxyServer", "/t", "REG_SZ", "/d", server, "/f"]);
                }
            }
            reg(&["add", INET_KEY, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"]);
        } else {
            reg(&["add", INET_KEY, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "0", "/f"]);
        }
        let _ = fs::remove_file(&path);
    }
    #[cfg(not(windows))]
    let _ = app;
}

// --------------------------------------------------------------- HTTP core

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEAD {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
    };
    let head = std::str::from_utf8(&buf[..head_end]).ok()?;
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_path = parts.next()?.to_string();
    if !matches!(method.as_str(), "GET" | "POST") || !raw_path.starts_with('/') {
        return None;
    }
    let path = raw_path.split('?').next().unwrap_or("/").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (k, v) = line.split_once(':')?;
        let key = k.trim().to_ascii_lowercase();
        if headers.insert(key, v.trim().to_string()).is_some() {
            return None; // duplicate header: reject, do not guess
        }
    }
    if headers.contains_key("transfer-encoding") {
        return None;
    }
    let len: usize = headers
        .get("content-length")
        .map(|v| v.parse().ok())
        .unwrap_or(Some(0))?;
    if len > MAX_BODY {
        return None;
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
    }
    body.truncate(len);
    Some(Request {
        method,
        path,
        headers,
        body: String::from_utf8(body).ok()?,
    })
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn respond(stream: &mut TcpStream, status: u16, ctype: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Content-Security-Policy: default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

fn respond_json(stream: &mut TcpStream, status: u16, value: Json) {
    respond(stream, status, "application/json", &value.to_string_compact())
}

fn error_json(stream: &mut TcpStream, status: u16, message: &str) {
    respond_json(
        stream,
        status,
        Json::obj(vec![("error", Json::Str(message.to_string()))]),
    );
}

// ---------------------------------------------------------------- handlers

fn state_json(app: &App) -> Json {
    let profiles = app.profiles.lock().unwrap();
    let mut running_guard = app.running.lock().unwrap();
    // Reap a child that exited on its own so the UI tells the truth.
    if let Some(r) = running_guard.as_mut() {
        if let Ok(Some(_)) = r.child.try_wait() {
            let done = running_guard.take().unwrap();
            if done.system_proxy_set {
                drop(running_guard);
                system_proxy_restore(app);
                return state_json(app);
            }
        }
    }
    let running = running_guard.as_ref().map(|r| {
        Json::obj(vec![
            ("engine", Json::Str(r.engine.clone())),
            ("profile_id", Json::Str(r.profile_id.clone())),
        ])
    });
    drop(running_guard);
    let status = fs::metadata(app.status_path())
        .ok()
        .filter(|m| m.len() <= MAX_STATUS)
        .and_then(|_| fs::read_to_string(app.status_path()).ok())
        .and_then(|t| json::parse(&t).ok())
        .unwrap_or(Json::Null);
    Json::obj(vec![
        (
            "profiles",
            Json::Arr(profiles.iter().map(|p| p.to_json(false)).collect()),
        ),
        ("running", running.unwrap_or(Json::Null)),
        ("status", status),
        ("log_tail", Json::Str(app.log_tail())),
        (
            "engines_found",
            Json::obj(vec![
                ("artery", Json::Bool(app.engine_binary("artery").is_some())),
                (
                    "masterdns",
                    Json::Bool(app.engine_binary("masterdns").is_some()),
                ),
            ]),
        ),
    ])
}

fn spawn_engine(app: &App, profile: &Profile) -> Result<(), (u16, String)> {
    if profile.key.is_empty() {
        return Err((400, "profile has no key stored".into()));
    }
    let bin = app
        .engine_binary(&profile.engine)
        .ok_or_else(|| (409, app.engine_not_found_msg(&profile.engine)))?;
    // Preflight: both listeners must be free BEFORE we write configs, set
    // the system proxy or spawn. The engine exits at startup otherwise, and
    // the GUI looked like "connect does nothing". 8080/1080 are the classic
    // collisions for people running other proxy tools.
    for (port, what) in [(profile.socks_port, "SOCKS"), (profile.http_port, "HTTP")] {
        match std::net::TcpListener::bind(("127.0.0.1", port as u16)) {
            Ok(l) => drop(l),
            Err(_) => {
                return Err((
                    409,
                    format!(
                        "port {} (local {} proxy) is already used by another program - close that program or change the port in the profile, then connect again",
                        port, what
                    ),
                ))
            }
        }
    }
    ensure_private_dir(&app.data_dir).map_err(|e| (500, e))?;
    // Bound the log: start each run with a fresh, private log file.
    let log = fs::File::create(app.log_path()).map_err(|e| (500, e.to_string()))?;
    let log_err = log.try_clone().map_err(|e| (500, e.to_string()))?;

    let mut cmd = Command::new(&bin);
    cmd.current_dir(&app.data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    match profile.engine.as_str() {
        "artery" => {
            let cfg = app.data_dir.join("client.json");
            let rendered = render_artery_client_json(profile, &app.status_path());
            write_atomic_private(&cfg, rendered.as_bytes()).map_err(|e| (500, e))?;
            cmd.args(["client", "--config"]).arg(&cfg);
        }
        _ => {
            let cfg = app.data_dir.join("client_config.toml");
            let resolvers = app.data_dir.join("client_resolvers.txt");
            write_atomic_private(&cfg, render_masterdns_toml(profile).as_bytes())
                .map_err(|e| (500, e))?;
            write_atomic_private(&resolvers, render_resolvers_file(profile).as_bytes())
                .map_err(|e| (500, e))?;
            // Key travels in the config file only, never in argv.
            cmd.arg("-config").arg(&cfg).arg("-resolvers").arg(&resolvers);
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| (500, format!("cannot start engine: {e}")))?;
    // Early-exit surfacing: an engine that dies within ~1.5 s of launch
    // (wrong PSK, port grabbed between the check and the engine's bind,
    // malformed config) used to look like "connect did nothing" - the spawn
    // succeeded, the first refresh showed disconnected again. Wait briefly,
    // and if it died, show WHY (last redacted log lines) instead of a
    // meaningless success.
    std::thread::sleep(Duration::from_millis(1500));
    let exited = match child.try_wait() {
        Ok(Some(code)) => Some(
            code.code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signaled".into()),
        ),
        _ => None,
    };
    if let Some(code) = exited {
        let tail = app.log_tail();
        let last: Vec<&str> = tail.lines().rev().take(6).collect();
        let mut last_lines = last;
        last_lines.reverse();
        return Err((
            500,
            format!(
                "the engine exited immediately (code {}) - last log lines: {}",
                code,
                last_lines.join(" | ")
            ),
        ));
    }
    let system_proxy_set =
        profile.system_proxy && profile.engine == "artery" && system_proxy_on(app, profile.http_port);
    *app.running.lock().unwrap() = Some(Running {
        child,
        engine: profile.engine.clone(),
        profile_id: profile.id.clone(),
        system_proxy_set,
    });
    Ok(())
}

fn handle(app: &App, req: &Request, stream: &mut TcpStream) {
    // Exact Host allowlist: DNS-rebinding defence.
    let expected_host = format!("127.0.0.1:{}", app.port);
    match req.headers.get("host") {
        Some(h) if h == &expected_host => {}
        _ => return error_json(stream, 403, "bad host"),
    }
    if req.method == "GET" && req.path == "/" {
        let html = UI_HTML.replace("__ARTERY_TOKEN__", &app.token);
        return respond(stream, 200, "text/html; charset=utf-8", &html);
    }
    if !req.path.starts_with("/api/") {
        return error_json(stream, 404, "not found");
    }
    // Every API route needs the per-launch token.
    match req.headers.get("x-artery-token") {
        Some(t) if constant_time_eq(t, &app.token) => {}
        _ => return error_json(stream, 401, "bad token"),
    }
    if req.method == "POST" {
        // CSRF: custom header (forces preflight we never approve) + JSON
        // content type + loopback Origin when the browser sends one.
        if req.headers.get("x-artery-gui").map(|v| v.as_str()) != Some("1") {
            return error_json(stream, 403, "missing gui header");
        }
        match req.headers.get("content-type") {
            Some(ct) if ct.starts_with("application/json") => {}
            _ => return error_json(stream, 403, "content-type must be application/json"),
        }
        if let Some(origin) = req.headers.get("origin") {
            if origin != &format!("http://127.0.0.1:{}", app.port) {
                return error_json(stream, 403, "bad origin");
            }
        }
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/state") => respond_json(stream, 200, state_json(app)),
        ("POST", "/api/profiles") => {
            let Ok(body) = json::parse(&req.body) else {
                return error_json(stream, 400, "invalid JSON body");
            };
            let mut profiles = app.profiles.lock().unwrap();
            let requested_id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let existing = profiles.iter().position(|p| p.id == requested_id);
            let mut profile = Profile {
                id: match existing {
                    Some(i) => profiles[i].id.clone(),
                    None => match random_hex(8) {
                        Ok(h) => format!("p{h}"),
                        Err(e) => return error_json(stream, 500, &e),
                    },
                },
                name: body.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string(),
                engine: body.get("engine").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                domain: body.get("domain").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase(),
                key: body.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                resolvers: body
                    .get("resolvers")
                    .and_then(|v| v.as_arr())
                    .map(|a| {
                        a.iter()
                            .filter_map(|r| r.as_str().map(|s| s.trim().to_string()))
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                socks_port: body.get("socks_port").and_then(|v| v.as_u64()).unwrap_or(0),
                http_port: body.get("http_port").and_then(|v| v.as_u64()).unwrap_or(8080),
                preset: body.get("preset").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                system_proxy: body
                    .get("system_proxy")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            if profile.key.is_empty() {
                if let Some(i) = existing {
                    profile.key = profiles[i].key.clone();
                }
            }
            if let Err(e) = validate(&profile) {
                return error_json(stream, 400, &e);
            }
            let id = profile.id.clone();
            match existing {
                Some(i) => profiles[i] = profile,
                None => profiles.push(profile),
            }
            if let Err(e) = app.save_profiles(&profiles) {
                return error_json(stream, 500, &e);
            }
            respond_json(stream, 200, Json::obj(vec![("id", Json::Str(id))]));
        }
        ("POST", "/api/profiles/delete") => {
            let Ok(body) = json::parse(&req.body) else {
                return error_json(stream, 400, "invalid JSON body");
            };
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut profiles = app.profiles.lock().unwrap();
            let before = profiles.len();
            profiles.retain(|p| p.id != id);
            if profiles.len() == before {
                return error_json(stream, 404, "profile not found");
            }
            if let Err(e) = app.save_profiles(&profiles) {
                return error_json(stream, 500, &e);
            }
            respond_json(stream, 200, Json::obj(vec![("ok", Json::Bool(true))]));
        }
        ("POST", "/api/import") => {
            let Ok(body) = json::parse(&req.body) else {
                return error_json(stream, 400, "invalid JSON body");
            };
            let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
            match parse_import(text, name) {
                Err(e) => error_json(stream, 400, &e),
                Ok(mut profile) => {
                    match random_hex(8) {
                        Ok(h) => profile.id = format!("p{h}"),
                        Err(e) => return error_json(stream, 500, &e),
                    }
                    let id = profile.id.clone();
                    let mut profiles = app.profiles.lock().unwrap();
                    profiles.push(profile);
                    if let Err(e) = app.save_profiles(&profiles) {
                        return error_json(stream, 500, &e);
                    }
                    respond_json(stream, 200, Json::obj(vec![("id", Json::Str(id))]));
                }
            }
        }
        ("POST", "/api/connect") => {
            if app.running.lock().unwrap().is_some() {
                return error_json(stream, 409, "an engine is already running; disconnect first");
            }
            let Ok(body) = json::parse(&req.body) else {
                return error_json(stream, 400, "invalid JSON body");
            };
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let profile = app
                .profiles
                .lock()
                .unwrap()
                .iter()
                .find(|p| p.id == id)
                .cloned();
            match profile {
                None => error_json(stream, 404, "profile not found"),
                Some(p) => match spawn_engine(app, &p) {
                    Ok(()) => respond_json(stream, 200, Json::obj(vec![("ok", Json::Bool(true))])),
                    Err((status, e)) => error_json(stream, status, &e),
                },
            }
        }
        ("POST", "/api/disconnect") => {
            let running = app.running.lock().unwrap().take();
            match running {
                None => error_json(stream, 409, "nothing is running"),
                Some(mut r) => {
                    // Kill only the handle we spawned; never a pid from a file.
                    let _ = r.child.kill();
                    let _ = r.child.wait();
                    if r.system_proxy_set {
                        system_proxy_restore(app);
                    }
                    respond_json(stream, 200, Json::obj(vec![("ok", Json::Bool(true))]));
                }
            }
        }
        ("POST", "/api/scan") => {
            let Ok(body) = json::parse(&req.body) else {
                return error_json(stream, 400, "invalid JSON body");
            };
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let profile = app
                .profiles
                .lock()
                .unwrap()
                .iter()
                .find(|p| p.id == id)
                .cloned();
            let Some(p) = profile else {
                return error_json(stream, 404, "profile not found");
            };
            if p.engine != "artery" {
                return error_json(
                    stream,
                    400,
                    "resolver scan is an artery feature; MasterDnsVPN scans on connect",
                );
            }
            if p.key.is_empty() {
                return error_json(stream, 400, "profile has no key stored");
            }
            let Some(bin) = app.engine_binary("artery") else {
                return error_json(stream, 409, &app.engine_not_found_msg("artery"));
            };
            let cfg = app.data_dir.join("client.json");
            let rendered = render_artery_client_json(&p, &app.status_path());
            if let Err(e) = write_atomic_private(&cfg, rendered.as_bytes()) {
                return error_json(stream, 500, &e);
            }
            let log = match fs::File::create(app.log_path()) {
                Ok(f) => f,
                Err(e) => return error_json(stream, 500, &e.to_string()),
            };
            let log_err = match log.try_clone() {
                Ok(f) => f,
                Err(e) => return error_json(stream, 500, &e.to_string()),
            };
            match Command::new(&bin)
                .args(["scan", "--config"])
                .arg(&cfg)
                .current_dir(&app.data_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::from(log))
                .stderr(Stdio::from(log_err))
                .spawn()
            {
                Ok(child) => {
                    *app.scan_child.lock().unwrap() = Some(child);
                    respond_json(stream, 200, Json::obj(vec![("ok", Json::Bool(true))]));
                }
                Err(e) => error_json(stream, 500, &format!("cannot start scan: {e}")),
            }
        }
        _ => error_json(stream, 404, "not found"),
    }
}

// --------------------------------------------------------------------- main

fn print_help() {
    println!(
        "artery-gui — easy desktop GUI for artery (+ optional MasterDnsVPN sidecar)\n\n\
         Usage: artery-gui [--port 8765] [--data-dir DIR] [--no-open]\n\n\
         Serves the GUI on http://127.0.0.1:<port> (loopback only) and opens\n\
         it in your browser. Place the artery engine (artery / artery.exe)\n\
         and optionally a MasterDnsVPN client beside this binary.\n\
         Profiles and generated configs live in the per-user data directory."
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut port: u16 = 8765;
    let mut data_dir = default_data_dir();
    let mut open_browser = true;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print_help();
                return;
            }
            "--version" | "-V" => {
                println!("artery-gui {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--no-open" => open_browser = false,
            "--port" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u16>().ok()) {
                    Some(p) if p >= 1024 => port = p,
                    _ => {
                        eprintln!("--port needs a value 1024..65535");
                        std::process::exit(2);
                    }
                }
            }
            "--data-dir" => {
                i += 1;
                match args.get(i) {
                    Some(v) => data_dir = PathBuf::from(v),
                    None => {
                        eprintln!("--data-dir needs a path");
                        std::process::exit(2);
                    }
                }
            }
            other => {
                eprintln!("unknown argument: {other} (try --help)");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let token = match random_hex(32) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("artery-gui: {e}; refusing to start without a session token");
            std::process::exit(1);
        }
    };
    if let Err(e) = ensure_private_dir(&data_dir) {
        eprintln!("artery-gui: {e}");
        std::process::exit(1);
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let app = Arc::new(App {
        data_dir,
        exe_dir,
        token,
        port,
        profiles: Mutex::new(Vec::new()),
        running: Mutex::new(None),
        scan_child: Mutex::new(None),
    });
    *app.profiles.lock().unwrap() = app.load_profiles();

    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("artery-gui: cannot bind 127.0.0.1:{port}: {e}");
            std::process::exit(1);
        }
    };
    let url = format!("http://127.0.0.1:{port}/");
    println!("artery-gui: {url}  (loopback only; Ctrl+C stops the GUI, not a running tunnel)");
    if open_browser {
        open_url(&url);
    }
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let app = Arc::clone(&app);
        std::thread::spawn(move || {
            if let Some(req) = read_request(&mut stream) {
                handle(&app, &req, &mut stream);
            }
        });
    }
}

fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(engine: &str) -> Profile {
        Profile {
            id: "ptest".into(),
            name: "خانه".into(),
            engine: engine.into(),
            domain: "t.example.com".into(),
            // The exact artery keygen shape (43 base64 chars = 32 bytes);
            // validate() rejects anything else for the artery engine.
            key: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into(),
            resolvers: vec!["1.1.1.1".into(), "8.8.8.8:53".into()],
            socks_port: 1080,
            http_port: 8080,
            preset: "survival".into(),
            system_proxy: false,
        }
    }

    #[test]
    fn artery_psk_shape_is_enforced() {
        let mut p = sample("artery");
        p.key = "short".into();
        assert!(validate(&p).is_err());
        // 43 chars of the standard alphabet: the exact keygen shape.
        let ok = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"; // 43 chars
        p.key = ok.into();
        assert!(validate(&p).is_ok());
        let mut p2 = sample("masterdns");
        p2.key = "whatever-masterdns-key".into();
        assert!(validate(&p2).is_ok()); // non-artery engines are not b64-checked
    }

    #[test]
    fn ports_must_differ() {
        let mut p = sample("artery");
        p.http_port = 1080;
        assert!(validate(&p).is_err());
    }

    #[test]
    fn validation_rejects_injection() {
        let mut p = sample("artery");
        assert!(validate(&p).is_ok());
        p.domain = "t.example.com\"\nLISTEN_IP=\"0.0.0.0".into();
        assert!(validate(&p).is_err());
        let mut p = sample("artery");
        p.resolvers = vec!["1.1.1.1\n0.0.0.0".into()];
        assert!(validate(&p).is_err());
        let mut p = sample("artery");
        p.socks_port = 80;
        assert!(validate(&p).is_err());
    }

    #[test]
    fn api_profile_never_carries_key() {
        let p = sample("masterdns");
        let text = p.to_json(false).to_string_compact();
        assert!(!text.contains("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"));
        assert!(text.contains("\"has_key\":true"));
    }

    #[test]
    fn masterdns_config_is_hardened() {
        let toml = render_masterdns_toml(&sample("masterdns"));
        assert!(toml.contains("DATA_ENCRYPTION_METHOD = 5"));
        assert!(toml.contains("LISTEN_IP = \"127.0.0.1\""));
        assert!(!toml.contains("master_dns_vpn")); // no sample credentials
        assert!(toml.contains("INTERACTIVE_STATS_ENABLED = false"));
    }

    #[test]
    fn artery_config_escapes_key() {
        let mut p = sample("artery");
        p.key = "a\"b\\c".into();
        let text = render_artery_client_json(&p, Path::new("/tmp/status.json"));
        let parsed = json::parse(&text).unwrap();
        assert_eq!(parsed.get("psk").unwrap().as_str(), Some("a\"b\\c"));
    }


    #[test]
    fn import_artery_json_and_masterdns_toml() {
        let p = parse_import(
            r#"{"domain":"T.Example.com","psk":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","resolvers":["1.1.1.1"],"socks_listen":"127.0.0.1:1081","http_listen":"127.0.0.1:8090"}"#,
            "home",
        )
        .unwrap();
        assert_eq!(p.http_port, 8090);
        assert_eq!(p.engine, "artery");
        assert_eq!(p.domain, "t.example.com");
        assert_eq!(p.socks_port, 1081);
        let p = parse_import(
            "DOMAINS = [\"v.example.com\"]\nENCRYPTION_KEY = \"keyvalue\"\nLISTEN_PORT = 18000\n1.1.1.1\n8.8.8.8\n",
            "",
        )
        .unwrap();
        assert_eq!(p.engine, "masterdns");
        assert_eq!(p.domain, "v.example.com");
        assert_eq!(p.resolvers.len(), 2);
        assert!(parse_import("domain=t.example.com\n", "").is_err()); // no key
    }

    #[test]
    fn token_compare() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "abcd"));
    }
}
