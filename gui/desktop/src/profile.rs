//! Profiles: one tunnel each. Checking, storing, importing and sharing them, and
//! turning them into the config files of the engines.

use crate::json::{self, obj, quote, strings, Json};
use std::net::IpAddr;
use std::path::Path;

pub const ARTERY: &str = "artery";
/// A program by somebody else that users can put next to ours, see
/// docs/EXTERNAL-ENGINES.md.
pub const MASTERDNS: &str = "masterdns";

pub const MODES: [&str; 4] = ["failover", "roundrobin", "mirror", "aggregate"];
pub const STYLES: [&str; 3] = ["balanced", "stealth", "fast"];
const KINDS: [&str; 3] = ["domain-suffix", "domain", "ip-cidr"];

/// Something the user has to correct. `code` picks the text in the page,
/// `detail` is what it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub code: &'static str,
    pub detail: String,
}

pub fn problem(code: &'static str, detail: impl Into<String>) -> Problem {
    Problem { code, detail: detail.into() }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub kind: String,
    pub value: String,
    pub action: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub domain: String,
    pub key: String,
    pub resolvers: Vec<String>,
    /// How packets are spread over the resolvers.
    pub mode: String,
    /// The engine's preset: size, pace and shape of the packets.
    pub style: String,
    /// Local ports; 0 = off (not for SOCKS).
    pub socks_port: u16,
    pub http_port: u16,
    pub dns_port: u16,
    pub system_proxy: bool,
    pub rules_default: String,
    pub rules: Vec<Rule>,
    pub sni: String,
}

impl Default for Profile {
    fn default() -> Profile {
        Profile {
            id: String::new(),
            name: String::new(),
            engine: ARTERY.into(),
            domain: String::new(),
            key: String::new(),
            resolvers: Vec::new(),
            mode: MODES[0].into(),
            style: STYLES[0].into(),
            socks_port: 1080,
            http_port: 8080,
            dns_port: 0,
            system_proxy: false,
            rules_default: "tunnel".into(),
            rules: Vec::new(),
            sni: String::new(),
        }
    }
}

impl Profile {
    /// Takes over the members `v` has and keeps the rest, so that a page can
    /// change one thing without knowing the others. An empty key means "as it is":
    /// pages never get to see it.
    pub fn update(&mut self, v: &Json) -> Result<(), Problem> {
        let text = |name: &str, into: &mut String| {
            if let Some(s) = v.str_at(name) {
                *into = s.trim().to_string();
            }
        };
        text("name", &mut self.name);
        text("engine", &mut self.engine);
        text("domain", &mut self.domain);
        text("mode", &mut self.mode);
        text("style", &mut self.style);
        text("sni", &mut self.sni);
        text("rules_default", &mut self.rules_default);
        self.domain = self.domain.trim_end_matches('.').to_ascii_lowercase();
        self.sni = self.sni.to_ascii_lowercase();
        if let Some(key) = v.str_at("key").map(str::trim).filter(|k| !k.is_empty()) {
            self.key = tidy_key(key);
        }
        if let Some(list) = v.strs_at("resolvers") {
            self.resolvers = tidy_list(&list);
        }
        for (name, port) in [("socks_port", &mut self.socks_port), ("http_port", &mut self.http_port), ("dns_port", &mut self.dns_port)] {
            if let Some(n) = v.get(name) {
                let fits = n.as_u64().and_then(|n| u16::try_from(n).ok());
                *port = fits.ok_or_else(|| problem("port", n.to_string()))?;
            }
        }
        if let Some(on) = v.bool_at("system_proxy") {
            self.system_proxy = on;
        }
        if let Some(rules) = v.get("rules").and_then(Json::as_arr) {
            self.rules = rules.iter().map(read_rule).collect::<Result<_, _>>()?;
        }
        Ok(())
    }

    /// For the profile file (`with_key`) and for the page (never with the key).
    pub fn to_json(&self, with_key: bool) -> Json {
        let rules = self.rules.iter().map(|r| {
            obj([("kind", r.kind.as_str().into()), ("value", r.value.as_str().into()), ("action", r.action.as_str().into())])
        });
        let mut v = obj([
            ("id", self.id.as_str().into()),
            ("name", self.name.as_str().into()),
            ("engine", self.engine.as_str().into()),
            ("domain", self.domain.as_str().into()),
            ("has_key", (!self.key.is_empty()).into()),
            ("resolvers", strings(&self.resolvers)),
            ("mode", self.mode.as_str().into()),
            ("style", self.style.as_str().into()),
            ("socks_port", self.socks_port.into()),
            ("http_port", self.http_port.into()),
            ("dns_port", self.dns_port.into()),
            ("system_proxy", self.system_proxy.into()),
            ("rules_default", self.rules_default.as_str().into()),
            ("rules", Json::Arr(rules.collect())),
            ("sni", self.sni.as_str().into()),
        ]);
        if let (true, Json::Obj(pairs)) = (with_key, &mut v) {
            pairs.push(("key".into(), self.key.as_str().into()));
        }
        v
    }

    /// A profile from the profile file, also from one of version 2.1.
    pub fn from_json(v: &Json) -> Option<Profile> {
        let mut p = Profile { id: v.str_at("id")?.to_string(), ..Profile::default() };
        p.update(v).ok()?;
        // 2.1 had a "preset" that stood for a mode.
        if v.get("mode").is_none() {
            p.mode = match v.str_at("preset") {
                Some("speed") => "aggregate",
                Some("balanced") => "roundrobin",
                _ => "failover",
            }
            .into();
        }
        Some(p)
    }

    pub fn check(&self) -> Result<(), Problem> {
        if self.name.is_empty() || self.name.chars().count() > 64 || self.name.chars().any(char::is_control) {
            return Err(problem("name", ""));
        }
        if self.engine != ARTERY && self.engine != MASTERDNS {
            return Err(problem("engine", &*self.engine));
        }
        if !is_domain(&self.domain) {
            return Err(problem("domain", &*self.domain));
        }
        if self.key.is_empty() {
            return Err(problem("no_key", ""));
        }
        // The usual reason for "it does not connect": a key that lost a character.
        if self.key.len() > 512 || self.key.chars().any(char::is_control) || (self.engine == ARTERY && !is_artery_key(&self.key)) {
            return Err(problem("key", ""));
        }
        if self.resolvers.is_empty() {
            return Err(problem("no_resolvers", ""));
        }
        if self.resolvers.len() > 1000 {
            return Err(problem("too_many_resolvers", "1000"));
        }
        if let Some(bad) = self.resolvers.iter().find(|r| !is_resolver(r)) {
            return Err(problem("resolver", bad.as_str()));
        }
        let ports = [self.socks_port, self.http_port, self.dns_port];
        for (i, port) in ports.iter().enumerate() {
            let off = *port == 0 && i > 0;
            if (*port < 1024 && !off) || (!off && ports[..i].contains(port)) {
                return Err(problem("port", port.to_string()));
            }
        }
        if !MODES.contains(&&*self.mode) || !STYLES.contains(&&*self.style) || !["tunnel", "direct"].contains(&&*self.rules_default) {
            return Err(problem("setting", format!("{} {} {}", self.mode, self.style, self.rules_default)));
        }
        if !self.sni.is_empty() {
            if !is_domain(&self.sni) {
                return Err(problem("sni", &*self.sni));
            }
            if !self.resolvers.iter().any(|r| r.starts_with("tls://") || r.starts_with("https://")) {
                return Err(problem("sni_unused", ""));
            }
        }
        Ok(())
    }

    /// Whether the engine has to look at split rules at all.
    fn has_rules(&self) -> bool {
        !self.rules.is_empty() || self.rules_default == "direct"
    }

    /// client.json for the artery engine. `files` is the directory with its other
    /// files; the status goes there too.
    pub fn artery_config(&self, files: &Path, history: Option<&Path>) -> Json {
        let at = |port: u16| if port == 0 { String::new() } else { format!("127.0.0.1:{port}") };
        let path = |p: &Path| p.to_string_lossy().into_owned();
        obj([
            ("socks_listen", at(self.socks_port).into()),
            ("http_listen", at(self.http_port).into()),
            ("dns_listen", at(self.dns_port).into()),
            ("domain", self.domain.as_str().into()),
            ("psk", self.key.as_str().into()),
            ("resolvers", strings(&self.resolvers)),
            ("mode", self.mode.as_str().into()),
            ("rules_file", if self.has_rules() { path(&files.join("rules.json")) } else { String::new() }.into()),
            ("history_file", history.map_or(String::new(), path).into()),
            ("tls_sni_override", self.sni.as_str().into()),
            ("log_time", true.into()),
            ("status_json_path", path(&files.join("status.json")).into()),
            ("status_json_interval_ms", 1000u64.into()),
        ])
    }

    pub fn rules_file(&self) -> Json {
        let all = self.to_json(false);
        obj([("default", self.rules_default.as_str().into()), ("rules", all.get("rules").cloned().unwrap_or(Json::Null))])
    }

    /// client_config.toml for a MasterDnsVPN client: AES-256-GCM, loopback only.
    pub fn masterdns_config(&self) -> String {
        let copies = match &*self.mode {
            "aggregate" => 1,
            "roundrobin" => 2,
            _ => 3,
        };
        format!(
            "# Written by artery-gui.\n\
             DOMAINS = [{}]\n\
             DATA_ENCRYPTION_METHOD = 5\n\
             ENCRYPTION_KEY = {}\n\
             PROTOCOL_TYPE = \"SOCKS5\"\n\
             LISTEN_IP = \"127.0.0.1\"\n\
             LISTEN_PORT = {}\n\
             SOCKS5_AUTH = false\n\
             RESOLVER_BALANCING_STRATEGY = 9\n\
             PACKET_DUPLICATION_COUNT = {copies}\n\
             SETUP_PACKET_DUPLICATION_COUNT = {}\n\
             RECHECK_INACTIVE_SERVERS_ENABLED = true\n\
             AUTO_DISABLE_TIMEOUT_SERVERS = true\n\
             INTERACTIVE_STATS_ENABLED = false\n\
             LOG_LEVEL = \"INFO\"\n",
            quote(&self.domain),
            quote(&self.key),
            self.socks_port,
            copies + 1,
        )
    }

    /// The artery:// link that gives somebody else this tunnel, key included. The
    /// engine's `share` and `import` use the same format.
    pub fn share_link(&self) -> String {
        let body = obj([
            ("v", 2u64.into()),
            ("domain", self.domain.as_str().into()),
            ("psk", self.key.as_str().into()),
            ("resolvers", strings(&self.resolvers)),
            ("mode", self.mode.as_str().into()),
            ("note", self.name.as_str().into()),
            ("tls_sni_override", self.sni.as_str().into()),
        ]);
        format!("artery://{}", base64url(body.to_string().as_bytes()))
    }
}

fn read_rule(v: &Json) -> Result<Rule, Problem> {
    let field = |name: &str| v.str_at(name).unwrap_or("").trim().to_ascii_lowercase();
    let mut rule = Rule { kind: field("kind"), value: field("value"), action: field("action") };
    if rule.kind != "ip-cidr" {
        // People write it all ways: *.example.com, .example.com, https://example.com/x
        let host = rule.value.split("://").last().unwrap_or("").split('/').next().unwrap_or("");
        rule.value = host.trim_start_matches('*').trim_matches('.').to_string();
    }
    let fits = match &*rule.kind {
        "ip-cidr" => is_range(&rule.value),
        _ => is_host(&rule.value),
    };
    if fits && KINDS.contains(&&*rule.kind) && ["direct", "tunnel"].contains(&&*rule.action) {
        return Ok(rule);
    }
    Err(problem("rule", v.str_at("value").unwrap_or("")))
}

// ---- checks ----

fn is_host(name: &str) -> bool {
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && l.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    name.len() <= 253 && name.split('.').all(label)
}

pub fn is_domain(name: &str) -> bool {
    name.contains('.') && is_host(name) && name.parse::<IpAddr>().is_err()
}

fn is_range(text: &str) -> bool {
    let (ip, bits) = match text.split_once('/') {
        Some((ip, bits)) => (ip, bits.parse::<u8>().ok()),
        None => (text, Some(0)),
    };
    match (ip.parse::<IpAddr>(), bits) {
        (Ok(ip), Some(bits)) => bits <= if ip.is_ipv4() { 32 } else { 128 },
        _ => false,
    }
}

/// What the engine accepts: an address with an optional port, "udp://" or
/// "tcp://" in front, "tls://host" or "https://host/path".
pub fn is_resolver(text: &str) -> bool {
    let named = |rest: &str| {
        let (host, port) = match rest.rsplit_once(':') {
            Some((host, port)) if !port.ends_with(']') => (host, Some(port)),
            _ => (rest, None),
        };
        let bare = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
        let host_ok = bare.map_or_else(|| is_host(&host.to_ascii_lowercase()), |h| h.parse::<std::net::Ipv6Addr>().is_ok());
        host_ok && port.map_or(true, |p| p.parse::<u16>().map_or(false, |n| n > 0))
    };
    if let Some(rest) = text.strip_prefix("https://") {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        return named(host) && path.bytes().all(|c| c.is_ascii_graphic() && !b"\"\\?#".contains(&c));
    }
    if let Some(rest) = text.strip_prefix("tls://") {
        return named(rest);
    }
    let plain = text.strip_prefix("udp://").or_else(|| text.strip_prefix("tcp://")).unwrap_or(text);
    plain.parse::<IpAddr>().is_ok()
        || plain.parse::<std::net::SocketAddr>().map_or(false, |a| a.port() > 0)
        || plain.strip_prefix('[').and_then(|p| p.strip_suffix(']')).map_or(false, |p| p.parse::<std::net::Ipv6Addr>().is_ok())
}

/// The key as `artery keygen` prints it: 32 bytes in base64.
pub fn is_artery_key(key: &str) -> bool {
    key.len() == 43 && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
}

/// Without what sticks to a key when it is copied.
fn tidy_key(text: &str) -> String {
    let t = text.trim().trim_matches(|c| c == '"' || c == '\'' || c == ',');
    t.strip_prefix("psk:").unwrap_or(t).trim().trim_end_matches('=').to_string()
}

fn tidy_list(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let item = item.trim();
        if !item.is_empty() && !out.iter().any(|o| o == item) {
            out.push(item.to_string());
        }
    }
    out
}

// ---- import ----

/// A profile from whatever the user pasted or dropped: an artery:// link, a
/// client.json, a MasterDnsVPN client_config.toml, or lines like
/// "domain = ...", "key = ..." and resolver addresses.
pub fn import(text: &str, name: &str) -> Result<Profile, Problem> {
    let text = text.trim().trim_start_matches('\u{feff}');
    let mut p = Profile::default();
    if let Some(at) = text.find("artery://") {
        let link = text[at..].split_whitespace().next().unwrap_or("");
        let body = from_base64url(&link["artery://".len()..]).and_then(|b| String::from_utf8(b).ok());
        let v = body.and_then(|b| json::parse(&b).ok()).ok_or_else(|| problem("link", ""))?;
        take_client_json(&mut p, &v)?;
        p.name = v.str_at("note").unwrap_or("").trim().to_string();
    } else if text.starts_with('{') {
        let v = json::parse(text).map_err(|e| problem("json", e))?;
        take_client_json(&mut p, &v)?;
    } else {
        take_lines(&mut p, text);
    }
    if !name.trim().is_empty() {
        p.name = name.trim().to_string();
    }
    if p.name.is_empty() {
        p.name = p.domain.chars().take(64).collect();
    }
    if p.domain.is_empty() && p.key.is_empty() {
        return Err(problem("nothing", ""));
    }
    p.resolvers.retain(|r| is_resolver(r));
    if p.resolvers.is_empty() {
        p.resolvers = ["1.1.1.1", "8.8.8.8", "9.9.9.9"].map(String::from).to_vec();
    }
    p.check()?;
    Ok(p)
}

fn take_client_json(p: &mut Profile, v: &Json) -> Result<(), Problem> {
    if v.get("listen").is_some() && v.get("ns_host").is_some() {
        return Err(problem("server_json", ""));
    }
    let port = |name: &str, off: u16| match v.str_at(name) {
        Some("") => off,
        Some(text) => text.rsplit(':').next().and_then(|p| p.parse().ok()).unwrap_or(off),
        None => off,
    };
    p.socks_port = port("socks_listen", p.socks_port);
    p.http_port = port("http_listen", p.http_port);
    p.dns_port = port("dns_listen", 0);
    let key = v.str_at("psk").or_else(|| v.str_at("key")).unwrap_or("");
    p.update(&obj([
        ("domain", v.str_at("domain").unwrap_or("").into()),
        ("key", key.into()),
        ("resolvers", strings(&v.strs_at("resolvers").unwrap_or_default())),
        ("sni", v.str_at("tls_sni_override").unwrap_or("").into()),
    ]))?;
    if let Some(mode) = v.str_at("mode").filter(|m| MODES.contains(m)) {
        p.mode = mode.into();
    }
    Ok(())
}

fn take_lines(p: &mut Profile, text: &str) {
    let mut found = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let Some((name, value)) = line.split_once('=').filter(|(n, _)| !n.contains("://")) else {
            found.extend(line.split([',', ' ', ';']).map(str::to_string));
            continue;
        };
        let value = value.trim();
        let first = value.trim_matches(|c| "[]".contains(c)).split(',').next().unwrap_or("").trim();
        let bare = first.trim_matches(|c| c == '"' || c == '\'');
        match &*name.trim().to_ascii_lowercase() {
            "domain" | "domains" => p.domain = bare.trim_end_matches('.').to_ascii_lowercase(),
            "key" | "psk" => p.key = tidy_key(value),
            "encryption_key" => {
                p.engine = MASTERDNS.into();
                p.key = bare.into();
            }
            "socks_port" | "port" | "listen_port" => p.socks_port = bare.parse().unwrap_or(p.socks_port),
            "resolver" | "resolvers" => found.extend(value.split([',', ' ', ';']).map(|r| r.trim_matches(|c| "\"'[]".contains(c)).to_string())),
            _ => (),
        }
    }
    p.resolvers = tidy_list(&found);
}

// ---- base64url, without padding ----

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 4 / 3 + 3);
    for group in data.chunks(3) {
        let n = group.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - group.len()));
        for i in 0..=group.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i)) as usize & 63] as char);
        }
    }
    out
}

fn from_base64url(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        acc = acc << 6 | ALPHABET.iter().position(|a| *a == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    pub fn sample() -> Profile {
        Profile {
            id: "p1".into(),
            name: "خانه".into(),
            domain: "t.example.com".into(),
            key: KEY.into(),
            resolvers: vec!["1.1.1.1".into(), "https://dns.google/dns-query".into()],
            ..Profile::default()
        }
    }

    fn code(p: &Profile) -> &'static str {
        p.check().err().map_or("", |e| e.code)
    }

    #[test]
    fn each_mistake_is_named() {
        assert_eq!(code(&sample()), "");
        let with = |change: &dyn Fn(&mut Profile)| {
            let mut p = sample();
            change(&mut p);
            code(&p)
        };
        assert_eq!(with(&|p| p.name.clear()), "name");
        assert_eq!(with(&|p| p.domain = "t.example.com\"\nX=1".into()), "domain");
        assert_eq!(with(&|p| p.domain = "1.2.3.4".into()), "domain");
        assert_eq!(with(&|p| p.key = KEY[1..].into()), "key");
        assert_eq!(with(&|p| p.key.clear()), "no_key");
        assert_eq!(with(&|p| p.resolvers.clear()), "no_resolvers");
        assert_eq!(with(&|p| p.resolvers.push("dns.google".into())), "resolver");
        assert_eq!(with(&|p| p.http_port = 1080), "port");
        assert_eq!(with(&|p| p.socks_port = 0), "port");
        assert_eq!(with(&|p| p.dns_port = 53), "port");
        assert_eq!(with(&|p| p.http_port = 0), "");
        assert_eq!(with(&|p| p.mode = "fastest".into()), "setting");
        assert_eq!(with(&|p| p.sni = "a b".into()), "sni");
        assert_eq!(with(&|p| { p.sni = "ok.example".into(); p.resolvers.pop(); }), "sni_unused");
        assert_eq!(with(&|p| { p.engine = MASTERDNS.into(); p.key = "any text".into(); }), "");
    }

    #[test]
    fn resolvers_are_what_the_engine_takes() {
        for good in ["1.1.1.1", "1.1.1.1:5353", "udp://8.8.8.8", "tcp://9.9.9.9:53", "2001:db8::1", "[2001:db8::1]:53", "[2001:db8::1]", "tls://dns.google", "tls://9.9.9.9:853", "https://1.1.1.1", "https://dns.example:8443/q", "https://[2606:4700:4700::1111]/dns-query", "https://localhost:8443"] {
            assert!(is_resolver(good), "{good}");
        }
        for bad in ["", "dns.google", "1.1.1.1:0", "1.1.1.1:99999", "1.1.1", "ftp://1.1.1.1", "tls://", "tls://a b", "https://x/?q=1", "https://h/\"x", "1.1.1.1\n0.0.0.0"] {
            assert!(!is_resolver(bad), "{bad}");
        }
    }

    #[test]
    fn the_page_changes_single_members_and_never_sees_the_key() {
        let mut p = sample();
        p.update(&json::parse(r#"{"key":"","resolvers":[" 9.9.9.9 ","","9.9.9.9"],"http_port":0}"#).unwrap()).unwrap();
        assert_eq!((p.key.as_str(), p.http_port), (KEY, 0));
        assert_eq!(p.resolvers, ["9.9.9.9"]);
        assert_eq!(p.name, "خانه");
        assert_eq!(p.update(&json::parse(r#"{"socks_port":70000}"#).unwrap()).unwrap_err().code, "port");
        let shown = p.to_json(false).to_string();
        assert!(!shown.contains(KEY) && shown.contains("\"has_key\":true"));
        assert_eq!(Profile::from_json(&p.to_json(true)), Some(p));
    }

    #[test]
    fn profiles_of_2_1_still_load() {
        let old = r#"{"id":"p9","name":"n","engine":"artery","domain":"t.example.com","key":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","resolvers":["1.1.1.1"],"socks_port":1080,"preset":"speed"}"#;
        let p = Profile::from_json(&json::parse(old).unwrap()).unwrap();
        assert_eq!((p.mode.as_str(), p.http_port), ("aggregate", 8080));
        p.check().unwrap();
    }

    #[test]
    fn rules_are_tidied_or_refused() {
        let mut p = sample();
        let set = |p: &mut Profile, kind: &str, value: &str| {
            p.update(&json::parse(&format!(r#"{{"rules":[{{"kind":"{kind}","value":"{value}","action":"direct"}}]}}"#)).unwrap())
        };
        for (kind, value, want) in [("domain-suffix", "*.Bank.ir", "bank.ir"), ("domain-suffix", ".ir", "ir"), ("domain", "https://example.com/x", "example.com"), ("ip-cidr", "10.0.0.0/8", "10.0.0.0/8"), ("ip-cidr", "fd00::/8", "fd00::/8")] {
            set(&mut p, kind, value).unwrap();
            assert_eq!(p.rules[0].value, want);
        }
        for (kind, value) in [("domain", "a b"), ("ip-cidr", "10.0.0.0/33"), ("ip-cidr", "example.com"), ("regex", "x"), ("domain", "")] {
            assert_eq!(set(&mut p, kind, value).unwrap_err().code, "rule");
        }
        assert_eq!(p.rules_file().to_string(), r#"{"default":"tunnel","rules":[{"kind":"ip-cidr","value":"fd00::/8","action":"direct"}]}"#);
    }

    #[test]
    fn the_engine_config() {
        let mut p = sample();
        let v = p.artery_config(Path::new("/run"), None);
        assert_eq!(v.str_at("socks_listen"), Some("127.0.0.1:1080"));
        assert_eq!(v.str_at("dns_listen"), Some(""));
        assert_eq!(v.str_at("rules_file"), Some(""));
        assert_eq!(v.str_at("psk"), Some(KEY));
        p.rules_default = "direct".into();
        assert!(p.artery_config(Path::new("/run"), None).str_at("rules_file").unwrap().ends_with("rules.json"));
        p.key = "a\"\nX = 1".into();
        let toml = p.masterdns_config();
        assert!(toml.contains("LISTEN_IP = \"127.0.0.1\"") && !toml.contains("\nX = 1"));
    }

    #[test]
    fn links_go_both_ways_and_match_the_engine() {
        let p = sample();
        let back = import(&format!("here you are: {} \n", p.share_link()), "").unwrap();
        assert_eq!((back.domain, back.key, back.resolvers, back.name), (p.domain, p.key, p.resolvers, p.name));
        // Printed by `artery share`.
        let link = "artery://eyJ2IjoyLCJkb21haW4iOiJ0LmV4YW1wbGUuY29tIiwicHNrIjoiQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQSIsInJlc29sdmVycyI6WyIxLjEuMS4xIl0sIm1vZGUiOiJtaXJyb3IiLCJub3RlIjoiIiwidGxzX3NuaV9vdmVycmlkZSI6IiJ9";
        let p = import(link, "Home").unwrap();
        assert_eq!((p.domain.as_str(), p.mode.as_str(), p.name.as_str()), ("t.example.com", "mirror", "Home"));
        assert_eq!(import(&link[..60], "").unwrap_err().code, "link");
        for n in 0..70 {
            let data: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(from_base64url(&base64url(&data)).unwrap(), data);
        }
    }

    #[test]
    fn other_formats_import_too() {
        let p = import(&format!(r#"{{"domain":"T.Example.com","psk":"{KEY}=","resolvers":["1.1.1.1","nonsense"],"socks_listen":"127.0.0.1:1081","http_listen":"","mode":"mirror"}}"#), "").unwrap();
        assert_eq!((p.domain.as_str(), p.socks_port, p.http_port, p.resolvers.len()), ("t.example.com", 1081, 8080, 1));
        let p = import("DOMAINS = [\"v.example.com\"]\nENCRYPTION_KEY = \"key=value\"\nLISTEN_PORT = 18000\n1.1.1.1\n8.8.8.8\n", "").unwrap();
        assert_eq!((p.engine.as_str(), p.domain.as_str(), p.key.as_str(), p.socks_port, p.resolvers.len()), (MASTERDNS, "v.example.com", "key=value", 18000, 2));
        let p = import(&format!("domain=t.example.com\nkey = {KEY}\n"), "x").unwrap();
        assert_eq!(p.resolvers.len(), 3); // the usual ones
        assert_eq!(import("domain=t.example.com\n", "").unwrap_err().code, "no_key");
        assert_eq!(import("hello", "").unwrap_err().code, "nothing");
        assert_eq!(import(&format!(r#"{{"listen":"0.0.0.0:53","ns_host":"ns.example.com","domain":"t.example.com","psk":"{KEY}"}}"#), "").unwrap_err().code, "server_json");
    }
}
