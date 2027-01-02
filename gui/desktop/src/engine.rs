//! Runs the engine: starts it with a profile, watches it, reads its log and its
//! status file, and cleans up after it.
//!
//! One thread (`run`) owns the child process. Everybody else sends it orders and
//! looks at the state. The engine lives as long as this program: closing the
//! window leaves it alone, quitting or killing us ends it.

use crate::files::{self, now_ms};
use crate::json::{obj, Json};
use crate::profile::{problem, Problem, Profile, ARTERY, MASTERDNS};
use crate::sysproxy;
use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A log file larger than this is emptied; the page keeps the last lines anyway.
const LOG_FILE_MAX: u64 = 1 << 20;
const LOG_LINES: usize = 500;

/// An engine that stops after running this long is started again.
const PROVEN: Duration = Duration::from_secs(20);

/// A status older than this is not about now.
const STALE_MS: u64 = 10_000;

pub enum Order {
    Connect(Box<Profile>),
    Disconnect,
    /// Turns the system proxy on or off while connected.
    Proxy(bool),
    /// Ends the engine and the thread.
    Quit,
}

pub struct LogLine {
    pub seq: u64,
    pub at_ms: u64,
    pub level: &'static str,
    pub text: String,
}

struct Running {
    child: Child,
    profile: Profile,
    /// What it was started with, to tell whether the profile has changed since.
    config: String,
    started: Instant,
    started_ms: u64,
    restarts: u32,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    /// Why nothing is running although it should.
    failure: Option<Problem>,
    proxied: bool,
    log: VecDeque<LogLine>,
    next_seq: u64,
    log_read: u64,
    log_rest: String,
}

pub struct Engine {
    data: PathBuf,
    exe_dir: PathBuf,
    state: Mutex<State>,
    orders: Mutex<Sender<Order>>,
    version: OnceLock<String>,
    finished: std::sync::atomic::AtomicBool,
}

impl Engine {
    pub fn new(data: &Path, exe_dir: &Path) -> (Engine, Receiver<Order>) {
        let (orders, inbox) = channel();
        let engine = Engine {
            data: data.to_path_buf(),
            exe_dir: exe_dir.to_path_buf(),
            state: Mutex::default(),
            orders: Mutex::new(orders),
            version: OnceLock::new(),
            finished: Default::default(),
        };
        (engine, inbox)
    }

    pub fn order(&self, order: Order) {
        let _ = self.orders.lock().unwrap().send(order);
    }

    /// Stops the engine and its thread.
    pub fn finish(&self) {
        self.order(Order::Quit);
    }

    /// Waits for `finish`; not forever, the system may be shutting down.
    #[cfg(windows)]
    pub fn wait_until_finished(&self) {
        let t = Instant::now();
        while !self.finished.load(std::sync::atomic::Ordering::Acquire) && t.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn run_dir(&self) -> PathBuf {
        self.data.join("run")
    }

    /// The program of an engine: next to this one, where packages and installers
    /// put it, or in the data directory. Never from PATH.
    pub fn binary(&self, engine: &str) -> Option<PathBuf> {
        let names: &[&str] = if engine == ARTERY {
            if let Some(path) = std::env::var_os("ARTERY_ENGINE") {
                return Some(path.into());
            }
            &["artery"]
        } else {
            &["masterdns-client", "MasterDnsVPN_Client_Windows_AMD64", "MasterDnsVPN_Client_Linux_AMD64", "MasterDnsVPN_Client_MacOS_ARM64", "MasterDnsVPN_Client_MacOS_AMD64"]
        };
        let suffix = std::env::consts::EXE_SUFFIX;
        let mut places = names.iter().flat_map(|n| [&self.exe_dir, &self.data].map(|d| d.join(format!("{n}{suffix}"))));
        places.find(|p| p.is_file())
    }

    /// What `artery --version` says, asked once.
    pub fn version(&self) -> &str {
        self.version.get_or_init(|| {
            let out = self.binary(ARTERY).and_then(|b| quiet(Command::new(b).arg("--version")).output().ok());
            let text = out.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
            text.split_whitespace().nth(1).unwrap_or("").to_string()
        })
    }

    /// Whether there is a tunnel to keep alive.
    pub fn is_busy(&self) -> bool {
        self.state.lock().unwrap().running.is_some()
    }

    // ---- what the page sees ----

    /// The profile in use, if any.
    pub fn profile_id(&self) -> Option<String> {
        self.state.lock().unwrap().running.as_ref().map(|r| r.profile.id.clone())
    }

    /// The status file of the running engine; None while there is no current one.
    fn status(&self, pid: u32) -> Option<Json> {
        let s = files::read_json(&self.run_dir().join("status.json"))?;
        let fresh = s.u64_at("written_ms").map_or(true, |t| now_ms().abs_diff(t) < STALE_MS);
        (fresh && s.u64_at("pid") == Some(pid.into())).then_some(s)
    }

    /// `current` is the stored version of the profile in use.
    pub fn describe(&self, current: impl Fn(&str) -> Option<Profile>) -> Json {
        let state = self.state.lock().unwrap();
        let failure = state.failure.as_ref().map(|p| obj([("code", p.code.into()), ("detail", p.detail.as_str().into())]));
        let Some(r) = &state.running else {
            return obj([("phase", "off".into()), ("failure", failure.into())]);
        };
        let status = self.status(r.child.id());
        let phase = match status.as_ref().and_then(|s| s.str_at("state")) {
            _ if r.profile.engine == MASTERDNS => "on",
            Some("online") => "on",
            Some("offline") => "lost",
            _ => "starting",
        };
        let outdated = current(&r.profile.id).map_or(true, |p| self.render(&p) != r.config);
        obj([
            ("phase", phase.into()),
            ("profile", r.profile.id.as_str().into()),
            ("for_ms", (r.started.elapsed().as_millis() as u64).into()),
            ("started_ms", r.started_ms.into()),
            ("restarts", u64::from(r.restarts).into()),
            ("outdated", outdated.into()),
            ("proxied", state.proxied.into()),
            ("status", status.into()),
            ("failure", failure.into()),
        ])
    }

    /// Log lines after number `seq`.
    pub fn log_after(&self, seq: u64) -> Json {
        let state = self.state.lock().unwrap();
        let lines = state.log.iter().filter(|l| l.seq > seq).map(|l| {
            obj([("seq", l.seq.into()), ("at", l.at_ms.into()), ("level", l.level.into()), ("text", l.text.as_str().into())])
        });
        Json::Arr(lines.collect())
    }

    fn note(&self, state: &mut State, level: &'static str, text: String, at_ms: u64) {
        state.next_seq += 1;
        state.log.push_back(LogLine { seq: state.next_seq, at_ms, level, text });
        if state.log.len() > LOG_LINES {
            state.log.pop_front();
        }
    }

    // ---- the thread ----

    pub fn run(&self, inbox: Receiver<Order>) {
        self.clear_leftovers();
        loop {
            match inbox.recv_timeout(Duration::from_millis(300)) {
                Ok(Order::Connect(p)) => {
                    self.stop();
                    self.start(*p, 0);
                }
                Ok(Order::Disconnect) => {
                    self.stop();
                    self.state.lock().unwrap().failure = None;
                }
                Ok(Order::Proxy(on)) => self.want_proxy(on),
                Ok(Order::Quit) | Err(RecvTimeoutError::Disconnected) => {
                    self.stop();
                    self.finished.store(true, std::sync::atomic::Ordering::Release);
                    return;
                }
                Err(RecvTimeoutError::Timeout) => (),
            }
            self.look_after();
        }
    }

    /// If we were killed last time: the system proxy may still point at nothing,
    /// and where the system did not end the engine with us, it still has the ports.
    fn clear_leftovers(&self) {
        sysproxy::restore(&self.data);
        #[cfg(unix)]
        if let Ok(pid) = fs::read_to_string(self.run_dir().join("engine.pid")) {
            let config = self.run_dir().join("client.json");
            let ps = Command::new("ps").args(["-ww", "-o", "command=", "-p", pid.trim()]).output();
            let is_ours = ps.map_or(false, |o| String::from_utf8_lossy(&o.stdout).contains(&*config.to_string_lossy()));
            if is_ours {
                let _ = Command::new("kill").arg(pid.trim()).status();
                std::thread::sleep(Duration::from_millis(300));
            }
        }
        for file in ["engine.pid", "status.json"] {
            let _ = fs::remove_file(self.run_dir().join(file));
        }
    }

    /// Everything in a profile that decides how the engine behaves, as text.
    fn render(&self, p: &Profile) -> String {
        if p.engine == MASTERDNS {
            return p.masterdns_config() + &p.resolvers.join("\n");
        }
        format!("{}\n{}\n{}", p.artery_config(&self.run_dir(), None), p.rules_file(), p.style)
    }

    fn start(&self, p: Profile, restarts: u32) {
        let result = self.launch(&p);
        let mut state = self.state.lock().unwrap();
        match result {
            Ok(child) => {
                let _ = fs::write(self.run_dir().join("engine.pid"), child.id().to_string());
                state.failure = None;
                state.log_read = 0;
                state.log_rest.clear();
                let config = self.render(&p);
                state.running = Some(Running { child, profile: p, config, started: Instant::now(), started_ms: now_ms(), restarts });
            }
            Err(why) => {
                self.note(&mut state, "error", format!("{} {}", why.code, why.detail), now_ms());
                state.failure = Some(why);
            }
        }
    }

    fn launch(&self, p: &Profile) -> Result<Child, Problem> {
        p.check()?;
        let program = self.binary(&p.engine).ok_or_else(|| problem("engine_missing", &*p.engine))?;
        // The engine would say the same, but only in its log.
        for port in [p.socks_port, p.http_port].into_iter().filter(|n| *n != 0) {
            TcpListener::bind(("127.0.0.1", port)).map_err(|_| problem("port_taken", port.to_string()))?;
        }
        let dir = self.run_dir();
        let write = |name: &str, text: String| {
            let path = dir.join(name);
            files::write_private(&path, text.as_bytes()).map(|()| path).map_err(|e| problem("disk", e))
        };
        let _ = fs::remove_file(dir.join("status.json"));
        let mut command = Command::new(program);
        if p.engine == MASTERDNS {
            command.arg("-config").arg(write("client_config.toml", p.masterdns_config())?);
            command.arg("-resolvers").arg(write("client_resolvers.txt", p.resolvers.join("\n") + "\n")?);
        } else {
            write("rules.json", p.rules_file().to_string())?;
            let history = self.data.join(format!("history-{}.json", p.id));
            let config = p.artery_config(&dir, history.is_file().then_some(&history));
            // The preset sets a mode of its own; ours goes after it.
            command.args(["client", "--preset", &p.style, "--mode", &p.mode, "--config"]).arg(write("client.json", config.to_string())?);
        }
        let log = write("engine.log", String::new())?;
        let log = fs::OpenOptions::new().append(true).open(log).map_err(|e| problem("disk", e.to_string()))?;
        let copy = log.try_clone().map_err(|e| problem("disk", e.to_string()))?;
        command.current_dir(&dir).stdout(log).stderr(copy);
        spawn_bound(&mut command).map_err(|e| problem("engine_start", e.to_string()))
    }

    fn stop(&self) {
        let running = self.state.lock().unwrap().running.take();
        if let Some(mut r) = running {
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
        self.set_proxy(false);
        for file in ["engine.pid", "status.json"] {
            let _ = fs::remove_file(self.run_dir().join(file));
        }
    }

    /// The switch on the page. On takes effect as soon as the tunnel works.
    fn want_proxy(&self, on: bool) {
        if let Some(r) = &mut self.state.lock().unwrap().running {
            r.profile.system_proxy = on;
        }
        if !on {
            self.set_proxy(false);
        }
    }

    fn set_proxy(&self, on: bool) {
        let mut state = self.state.lock().unwrap();
        let port = state.running.as_ref().map_or(0, |r| r.profile.http_port);
        if on && port != 0 {
            state.proxied = sysproxy::set(&self.data, port);
            if !state.proxied {
                self.note(&mut state, "warn", "the system proxy could not be set".into(), now_ms());
                // Once is enough: the regular round would try again and again.
                if let Some(r) = &mut state.running {
                    r.profile.system_proxy = false;
                }
            }
        } else if state.proxied {
            sysproxy::restore(&self.data);
            state.proxied = false;
        }
    }

    /// The regular round: new log lines, a stopped engine, the system proxy.
    fn look_after(&self) {
        let mut state = self.state.lock().unwrap();
        self.read_log(&mut state);
        let Some(r) = &mut state.running else { return };
        if let Ok(Some(code)) = r.child.try_wait() {
            let r = state.running.take().unwrap();
            self.read_log(&mut state);
            let last = state.log.iter().rev().find(|l| l.level == "error" && l.at_ms + 5000 > r.started_ms);
            let why = last.map_or_else(|| code.to_string(), |l| l.text.clone());
            if r.started.elapsed() > PROVEN && r.restarts < 20 {
                self.note(&mut state, "warn", format!("the engine stopped ({why}); starting it again"), now_ms());
                drop(state);
                std::thread::sleep(Duration::from_secs(1));
                return self.start(r.profile, r.restarts + 1);
            }
            state.failure = Some(problem("engine_exit", why));
            drop(state);
            return self.stop();
        }
        // Only once the tunnel works: until then the browser does better without.
        let wants_proxy = r.profile.system_proxy && !state.proxied;
        let pid = state.running.as_ref().map_or(0, |r| r.child.id());
        drop(state);
        if wants_proxy && self.status(pid).map_or(false, |s| s.bool_at("est") == Some(true)) {
            self.set_proxy(true);
        }
    }

    fn read_log(&self, state: &mut State) {
        let path = self.run_dir().join("engine.log");
        let Ok(mut file) = fs::File::open(&path) else { return };
        let size = file.metadata().map_or(0, |m| m.len());
        if size < state.log_read {
            state.log_read = 0;
        }
        if size == state.log_read || file.seek(SeekFrom::Start(state.log_read)).is_err() {
            return;
        }
        let mut new = Vec::new();
        if file.take(LOG_FILE_MAX).read_to_end(&mut new).is_err() {
            return;
        }
        state.log_read += new.len() as u64;
        let key = state.running.as_ref().map_or(String::new(), |r| r.profile.key.clone());
        let text = std::mem::take(&mut state.log_rest) + &String::from_utf8_lossy(&new);
        let (whole, rest) = text.rsplit_once('\n').unwrap_or(("", &text));
        state.log_rest = rest.to_string();
        for line in whole.lines() {
            let (at, level, text) = read_line(line);
            // Our engine never prints a key. We did not write the other one.
            let text = if key.len() >= 8 { text.replace(&key, "[key]") } else { text };
            self.note(state, level, text, at.unwrap_or_else(now_ms));
        }
        if state.log_read > LOG_FILE_MAX && fs::write(&path, "").is_ok() {
            state.log_read = 0;
        }
    }
}

/// A log line of the engine: when, how important, what.
fn read_line(line: &str) -> (Option<u64>, &'static str, String) {
    let line = line.trim_end_matches('\r');
    let stamped = line.split_once(' ').and_then(|(t, rest)| Some((unix_ms(t)?, rest)));
    let (at, rest) = stamped.map_or((None, line), |(t, rest)| (Some(t), rest));
    let rest = rest.strip_prefix("artery: ").unwrap_or(rest);
    for (mark, level) in [("error: ", "error"), ("warn: ", "warn"), ("debug: ", "debug")] {
        if let Some(text) = rest.strip_prefix(mark) {
            return (at, level, text.to_string());
        }
    }
    (at, "info", rest.to_string())
}

/// "2027-01-02T14:31:05Z" as Unix milliseconds.
fn unix_ms(t: &str) -> Option<u64> {
    let t = t.strip_suffix('Z')?;
    let (date, time) = t.split_once('T')?;
    let numbers = |s: &str, by: char| s.split(by).map(|n| n.parse::<u64>().ok()).collect::<Option<Vec<_>>>();
    let (d, h) = (numbers(date, '-')?, numbers(time, ':')?);
    if d.len() != 3 || h.len() != 3 || d[0] < 1970 || !(1..=12).contains(&d[1]) {
        return None;
    }
    // Days since 1970, with the year starting in March.
    let (y, m) = if d[1] > 2 { (d[0], d[1] - 3) } else { (d[0] - 1, d[1] + 9) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d[2] - 1 - 719_468;
    Some((days * 86_400 + h[0] * 3600 + h[1] * 60 + h[2]) * 1000)
}

/// No console window (Windows) and no input.
pub fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command.stdin(Stdio::null())
}

/// Starts a process that ends when this program does, however that happens.
/// Linux ties it to the calling thread, so call it from one that stays.
fn spawn_bound(command: &mut Command) -> std::io::Result<Child> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        extern "C" {
            fn prctl(option: i32, arg: usize, ...) -> i32;
        }
        unsafe {
            command.pre_exec(|| {
                prctl(1, 9); // PR_SET_PDEATHSIG, SIGKILL
                Ok(())
            });
        }
    }
    let child = quiet(command).spawn()?;
    #[cfg(windows)]
    crate::win::end_with_us(&child);
    Ok(child)
}

/// The last thing an engine complained about, without the decoration.
pub fn last_error(output: &str) -> String {
    let lines = output.lines().map(read_line).collect::<Vec<_>>();
    let last = lines.iter().rev().find(|l| l.1 == "error").or(lines.last());
    last.map_or(String::new(), |l| l.2.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::tests::sample;

    #[test]
    fn log_lines() {
        let (at, level, text) = read_line("2027-01-02T14:31:05Z artery: error: cannot listen");
        assert_eq!((at, level, text.as_str()), (Some(1_798_900_265_000), "error", "cannot listen"));
        assert_eq!(read_line("artery: connected through 1.1.1.1").1, "info");
        assert_eq!(read_line("artery: warn: x y\r").2, "x y");
        assert_eq!(read_line("something else").2, "something else");
        assert_eq!(unix_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_ms("2024-02-29T23:59:59Z"), Some(1_709_251_199_000));
        assert_eq!(unix_ms("2027-13-01T00:00:00Z"), None);
        assert_eq!(last_error("artery: hello\nartery: error: first\nartery: error: port is taken\n"), "port is taken");
    }

    /// Waits until `f` is true.
    fn wait(f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(10), "timed out");
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    #[cfg(unix)]
    fn with_engine(name: &str, script: &str, test: impl FnOnce(&Engine, &Path)) {
        use std::os::unix::fs::PermissionsExt;
        let dir = files::test_dir(name);
        fs::write(dir.join("artery"), format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(dir.join("artery"), fs::Permissions::from_mode(0o755)).unwrap();
        let (engine, inbox) = Engine::new(&dir, &dir);
        std::thread::scope(|s| {
            s.spawn(|| engine.run(inbox));
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| test(&engine, &dir)));
            engine.order(Order::Quit); // also when the test failed, else the scope never ends
            result.unwrap();
        });
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    fn phase(e: &Engine) -> String {
        e.describe(|_| Some(at_free_ports())).str_at("phase").unwrap().to_string()
    }

    #[cfg(unix)]
    fn at_free_ports() -> Profile {
        let free = || TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        Profile { socks_port: free(), http_port: 0, ..sample() }
    }

    #[test]
    #[cfg(unix)]
    fn a_run_from_start_to_stop() {
        let script = r#"echo "2027-01-02T14:31:05Z artery: key AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA" >&2
            echo "{\"version\":2,\"pid\":$$,\"state\":\"online\",\"est\":true,\"written_ms\":$(date +%s)000}" > status.json
            exec sleep 60"#;
        with_engine("run", script, |e, dir| {
            assert_eq!(phase(e), "off");
            e.order(Order::Connect(Box::new(at_free_ports())));
            wait(|| phase(e) == "on");
            wait(|| !e.log_after(0).as_arr().unwrap().is_empty());
            assert!(e.log_after(0).to_string().contains("key [key]"));
            assert_eq!(e.profile_id().as_deref(), Some("p1"));
            let d = e.describe(|_| Some(Profile { name: "other".into(), ..at_free_ports() }));
            assert_eq!(d.bool_at("outdated"), Some(true)); // other ports
            e.order(Order::Disconnect);
            wait(|| phase(e) == "off");
            assert!(!dir.join("run/status.json").exists());
        });
    }

    #[test]
    #[cfg(unix)]
    fn a_proxy_that_cannot_be_set_is_tried_once() {
        // In tests no system has a proxy setting (sysproxy::store).
        let script = r#"echo "{\"version\":2,\"pid\":$$,\"state\":\"online\",\"est\":true,\"written_ms\":$(date +%s)000}" > status.json
            exec sleep 60"#;
        with_engine("proxy-once", script, |e, _| {
            let tries = || e.log_after(0).to_string().matches("could not be set").count();
            e.order(Order::Connect(Box::new(Profile { system_proxy: true, http_port: at_free_ports().socks_port, ..at_free_ports() })));
            wait(|| tries() == 1);
            std::thread::sleep(Duration::from_millis(900)); // three more rounds
            assert_eq!(tries(), 1);
            e.order(Order::Proxy(true));
            wait(|| tries() == 2);
            e.order(Order::Proxy(false));
            std::thread::sleep(Duration::from_millis(700));
            assert_eq!(tries(), 2);
        });
    }

    #[test]
    #[cfg(unix)]
    fn an_engine_that_gives_up_says_why() {
        with_engine("exit", "echo 'artery: error: psk must be right' >&2; exit 1", |e, _| {
            e.order(Order::Connect(Box::new(at_free_ports())));
            wait(|| e.describe(|_| None).get("failure").and_then(|f| f.str_at("detail")) == Some("psk must be right"));
            assert_eq!(phase(e), "off");
        });
    }

    #[test]
    #[cfg(unix)]
    fn a_taken_port_is_named_before_anything_starts() {
        with_engine("port", "exec sleep 60", |e, _| {
            let held = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = held.local_addr().unwrap().port();
            e.order(Order::Connect(Box::new(Profile { socks_port: port, http_port: 0, ..sample() })));
            wait(|| e.describe(|_| None).get("failure").and_then(|f| f.str_at("detail")) == Some(&port.to_string()));
            assert!(e.profile_id().is_none());
        });
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_engine_does_not_outlive_its_keeper() {
        let (tx, rx) = channel();
        let keeper = std::thread::spawn(move || {
            let child = spawn_bound(Command::new("sleep").arg("60")).unwrap();
            tx.send(child.id()).unwrap();
        });
        let pid = rx.recv().unwrap();
        keeper.join().unwrap();
        let gone = || fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |s| s.contains(") Z "));
        wait(gone);
    }
}
