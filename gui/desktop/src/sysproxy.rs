//! The system proxy: points it at the engine while connected and puts back what
//! was there before, even after a crash.
//!
//! The old values are written to disk before anything changes. Each platform is
//! a small key-value store (`Store`); the rules for saving and restoring are the
//! same everywhere.

use crate::engine::quiet;
use crate::files;
use crate::json::{obj, Json};
use std::path::Path;
use std::process::Command;

/// One setting: where it lives, its name and its value (None = not there).
type Setting = (String, String, Option<String>);

trait Store {
    fn get(&self, place: &str, key: &str) -> Option<String>;
    fn put(&self, place: &str, key: &str, value: Option<&str>) -> bool;
    /// What to set so that programs use the HTTP proxy on this port.
    fn plan(&self, port: u16) -> Vec<Setting>;
    /// Tells running programs.
    fn announce(&self) {}
}

/// Whether this system has a proxy setting we can change.
pub fn supported() -> bool {
    store().is_some()
}

pub fn set(data: &Path, port: u16) -> bool {
    store().map_or(false, |s| set_in(&*s, data, port))
}

pub fn restore(data: &Path) {
    if data.join(SAVED).is_file() {
        if let Some(s) = store() {
            restore_in(&*s, data);
        }
    }
}

const SAVED: &str = "proxy-before.json";

fn setting(place: &str, key: &str, value: &str) -> Setting {
    (place.into(), key.into(), Some(value.into()))
}

fn set_in(store: &dyn Store, data: &Path, port: u16) -> bool {
    restore_in(store, data);
    let plan = store.plan(port);
    let row = |(place, key, ours): &Setting| {
        obj([("place", place.as_str().into()), ("key", key.as_str().into()), ("ours", ours.clone().into()), ("before", store.get(place, key).into())])
    };
    let saved = Json::Arr(plan.iter().map(row).collect()).to_string();
    if plan.is_empty() || files::write_private(&data.join(SAVED), saved.as_bytes()).is_err() {
        return false;
    }
    let done = plan.iter().all(|(place, key, value)| store.put(place, key, value.as_deref()));
    if done {
        store.announce();
    } else {
        restore_in(store, data);
    }
    done
}

fn restore_in(store: &dyn Store, data: &Path) {
    let path = data.join(SAVED);
    let Some(saved) = files::read_json(&path) else { return };
    // Last set, first restored: the switch comes after what it switches.
    for row in saved.as_arr().unwrap_or(&[]).iter().rev() {
        let (Some(place), Some(key)) = (row.str_at("place"), row.str_at("key")) else { continue };
        // Somebody changed it in the meantime: theirs now.
        if store.get(place, key).as_deref() == row.str_at("ours") {
            store.put(place, key, row.str_at("before"));
        }
    }
    store.announce();
    let _ = std::fs::remove_file(path);
}

/// Addresses that are never reached through the proxy.
#[cfg_attr(not(windows), allow(dead_code))]
const LOCAL: [&str; 5] = ["localhost", "127.*", "10.*", "192.168.*", "169.254.*"];

/// Tests must not touch the proxy of the computer they run on.
fn store() -> Option<Box<dyn Store>> {
    if cfg!(test) { None } else { system() }
}

#[cfg(windows)]
fn system() -> Option<Box<dyn Store>> {
    Some(Box::new(Registry))
}

#[cfg(target_os = "macos")]
fn system() -> Option<Box<dyn Store>> {
    Some(Box::new(Mac))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system() -> Option<Box<dyn Store>> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_uppercase();
    if desktop.contains("KDE") {
        let tool = |name: &str| ["6", "5"].iter().map(|v| format!("{name}{v}")).find(|t| run(t, &["--help"]).is_some());
        return Some(Box::new(Kde { read: tool("kreadconfig")?, write: tool("kwriteconfig")? }));
    }
    run("gsettings", &["get", GNOME, "mode"])?;
    Some(Box::new(Gnome))
}

/// The output of a command that succeeded.
#[cfg_attr(windows, allow(dead_code))]
fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = quiet(Command::new(program).args(args)).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// HKCU\...\Internet Settings. Values are "1"/"0" for ProxyEnable, text otherwise.
#[cfg(windows)]
struct Registry;

#[cfg(windows)]
impl Store for Registry {
    fn get(&self, place: &str, key: &str) -> Option<String> {
        crate::win::reg_get(place, key)
    }
    fn put(&self, place: &str, key: &str, value: Option<&str>) -> bool {
        crate::win::reg_set(place, key, value, key == "ProxyEnable")
    }
    fn plan(&self, port: u16) -> Vec<Setting> {
        let place = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        let private: Vec<String> = (16..32).map(|n| format!("172.{n}.*")).collect();
        vec![
            setting(place, "ProxyServer", &format!("127.0.0.1:{port}")),
            setting(place, "ProxyOverride", &format!("{};{};<local>", LOCAL.join(";"), private.join(";"))),
            // An automatic configuration script would win over the two above.
            (place.into(), "AutoConfigURL".into(), None),
            setting(place, "ProxyEnable", "1"),
        ]
    }
    fn announce(&self) {
        crate::win::proxy_changed();
    }
}

/// gsettings, as GNOME, Cinnamon, MATE, Budgie and the browsers on them use it.
/// Values are in the tool's own notation.
#[cfg(not(any(windows, target_os = "macos")))]
struct Gnome;

#[cfg(not(any(windows, target_os = "macos")))]
const GNOME: &str = "org.gnome.system.proxy";

#[cfg(not(any(windows, target_os = "macos")))]
impl Store for Gnome {
    fn get(&self, place: &str, key: &str) -> Option<String> {
        run("gsettings", &["get", place, key])
    }
    fn put(&self, place: &str, key: &str, value: Option<&str>) -> bool {
        match value {
            Some(v) => run("gsettings", &["set", place, key, v]).is_some(),
            None => run("gsettings", &["reset", place, key]).is_some(),
        }
    }
    fn plan(&self, port: u16) -> Vec<Setting> {
        let mut all = vec![setting(GNOME, "ignore-hosts", "['localhost', '127.0.0.0/8', '::1', '10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16']")];
        for kind in ["http", "https"] {
            all.push(setting(&format!("{GNOME}.{kind}"), "host", "'127.0.0.1'"));
            all.push(setting(&format!("{GNOME}.{kind}"), "port", &port.to_string()));
        }
        all.push(setting(GNOME, "mode", "'manual'"));
        all
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
struct Kde {
    read: String,
    write: String,
}

#[cfg(not(any(windows, target_os = "macos")))]
impl Store for Kde {
    fn get(&self, place: &str, key: &str) -> Option<String> {
        run(&self.read, &["--file", "kioslaverc", "--group", place, "--key", key]).filter(|v| !v.is_empty())
    }
    fn put(&self, place: &str, key: &str, value: Option<&str>) -> bool {
        let mut args = vec!["--file", "kioslaverc", "--group", place, "--key", key];
        args.push(value.unwrap_or("--delete"));
        run(&self.write, &args).is_some()
    }
    fn plan(&self, port: u16) -> Vec<Setting> {
        let at = format!("http://127.0.0.1 {port}");
        let place = "Proxy Settings";
        vec![setting(place, "httpProxy", &at), setting(place, "httpsProxy", &at), setting(place, "NoProxyFor", "localhost,127.0.0.1,10.0.0.0/8,192.168.0.0/16"), setting(place, "ProxyType", "1")]
    }
    fn announce(&self) {
        run("dbus-send", &["--type=signal", "/KIO/Scheduler", "org.kde.KIO.Scheduler.reparseSlaveConfiguration", "string:"]);
    }
}

/// networksetup, per network service. Values are "on|off HOST PORT".
#[cfg(target_os = "macos")]
struct Mac;

#[cfg(target_os = "macos")]
impl Store for Mac {
    fn get(&self, place: &str, key: &str) -> Option<String> {
        read_networksetup(&run("networksetup", &[&format!("-get{key}"), place])?)
    }
    fn put(&self, place: &str, key: &str, value: Option<&str>) -> bool {
        let parts: Vec<&str> = value.unwrap_or("off").split(' ').collect();
        if let [_, host, port] = parts[..] {
            if !host.is_empty() && run("networksetup", &[&format!("-set{key}"), place, host, port]).is_none() {
                return false;
            }
        }
        run("networksetup", &[&format!("-set{key}state"), place, parts[0]]).is_some()
    }
    fn plan(&self, port: u16) -> Vec<Setting> {
        let list = run("networksetup", &["-listallnetworkservices"]).unwrap_or_default();
        // The first line is an explanation, "*" marks services that are off.
        let services = list.lines().skip(1).filter(|l| !l.starts_with('*'));
        let value = format!("on 127.0.0.1 {port}");
        services.flat_map(|s| ["webproxy", "securewebproxy"].map(|key| setting(s, key, &value))).collect()
    }
}

/// "Enabled: Yes / Server: h / Port: 1 / ..." as "on h 1".
#[cfg(any(test, target_os = "macos"))]
fn read_networksetup(text: &str) -> Option<String> {
    let field = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)).map(str::trim);
    let on = if field("Enabled:")? == "Yes" { "on" } else { "off" };
    Some(format!("{on} {} {}", field("Server:").unwrap_or(""), field("Port:").unwrap_or("0")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake(RefCell<HashMap<String, String>>, Option<&'static str>);

    impl Store for Fake {
        fn get(&self, _: &str, key: &str) -> Option<String> {
            self.0.borrow().get(key).cloned()
        }
        fn put(&self, _: &str, key: &str, value: Option<&str>) -> bool {
            if self.1 == Some(key) {
                return false;
            }
            match value {
                Some(v) => self.0.borrow_mut().insert(key.into(), v.into()),
                None => self.0.borrow_mut().remove(key),
            };
            true
        }
        fn plan(&self, port: u16) -> Vec<Setting> {
            vec![setting("", "server", &format!("127.0.0.1:{port}")), ("".into(), "script".into(), None), setting("", "enabled", "1")]
        }
    }

    fn with(values: &[(&str, &str)]) -> Fake {
        Fake(RefCell::new(values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()), None)
    }

    #[test]
    fn what_was_there_comes_back() {
        let dir = files::test_dir("proxy");
        for before in [&[("server", "corp:3128"), ("enabled", "1"), ("script", "http://corp/pac")][..], &[("enabled", "0")], &[]] {
            let s = with(before);
            assert!(set_in(&s, &dir, 8080));
            assert_eq!(s.get("", "server").as_deref(), Some("127.0.0.1:8080"));
            assert_eq!(s.get("", "script"), None);
            assert!(set_in(&s, &dir, 9090)); // twice: the first state still counts
            restore_in(&s, &dir);
            assert_eq!(*s.0.borrow(), *with(before).0.borrow());
            assert!(!dir.join(SAVED).exists());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_change_by_somebody_else_is_kept() {
        let dir = files::test_dir("proxy2");
        let s = with(&[("server", "corp:3128"), ("enabled", "1")]);
        assert!(set_in(&s, &dir, 8080));
        s.put("", "server", Some("other:1"));
        restore_in(&s, &dir);
        assert_eq!(s.get("", "server").as_deref(), Some("other:1"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_half_set_proxy_is_undone() {
        let dir = files::test_dir("proxy3");
        let mut s = with(&[("server", "corp:3128")]);
        s.1 = Some("enabled");
        assert!(!set_in(&s, &dir, 8080));
        assert_eq!(s.get("", "server").as_deref(), Some("corp:3128"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn networksetup_output() {
        let on = "Enabled: Yes\nServer: 10.0.0.1\nPort: 3128\nAuthenticated Proxy Enabled: 0\n";
        assert_eq!(read_networksetup(on).as_deref(), Some("on 10.0.0.1 3128"));
        assert_eq!(read_networksetup("Enabled: No\nServer: \nPort: 0\n").as_deref(), Some("off  0"));
        assert_eq!(read_networksetup("** Error"), None);
    }
}
