//! The program behind the page: what the page can ask for and who may ask.
//!
//! Loopback is not a trust boundary: other users, other programs and every web
//! page in a browser can reach 127.0.0.1. So:
//! - every request needs a token. The window gets it in exchange for a code that
//!   is in the address it is opened with (after the #, which browsers do not
//!   send), works once and only for a short time;
//! - the Host header must be exact (DNS rebinding), and a request that changes
//!   something must be JSON with a header no foreign page may send (CSRF);
//! - keys go in but never come out, except in a link the user asks for.

use crate::engine::{last_error, quiet, Engine, Order};
use crate::files::{self, random_hex, same_secret};
use crate::http::{respond, Request};
use crate::json::{self, obj, strings, Json};
use crate::profile::{self, is_domain, problem, Problem, Profile, ARTERY};
use crate::scan::Scanner;
use crate::settings::{self, Settings};
use crate::{autostart, sysproxy, window};
use std::net::{IpAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const JS: &str = "text/javascript; charset=utf-8";
const PAGES: [(&str, &str, &[u8]); 8] = [
    ("/", "text/html; charset=utf-8", include_bytes!("../ui/index.html")),
    ("/app.css", "text/css; charset=utf-8", include_bytes!("../ui/app.css")),
    ("/app.js", JS, include_bytes!("../ui/app.js")),
    ("/text.js", JS, include_bytes!("../ui/text.js")),
    ("/icons.js", JS, include_bytes!("../ui/icons.js")),
    ("/icon.svg", "image/svg+xml", include_bytes!("../ui/icon.svg")),
    ("/heart.webp", "image/webp", include_bytes!("../ui/heart.webp")),
    ("/vazirmatn.woff2", "font/woff2", include_bytes!("../ui/vazirmatn.woff2")),
];

/// How long the code in the window's address works.
const CODE_LIFE: Duration = Duration::from_secs(120);

/// Browsers slow pages in the background down to one request per minute.
const PAGE_GONE: Duration = Duration::from_secs(150);

pub struct App {
    pub data: PathBuf,
    pub port: u16,
    pub engine: Engine,
    /// Lets a second start of the program reach this one.
    pub secret: String,
    scanner: Scanner,
    profiles: Mutex<Vec<Profile>>,
    settings: Mutex<Settings>,
    codes: Mutex<Vec<(String, Instant)>>,
    /// One per window that came in. Only the newest window counts.
    tokens: Mutex<Vec<String>>,
    /// When a page last asked for something.
    seen: Mutex<Instant>,
    window: Mutex<Option<Child>>,
}

type Answer = Result<Json, Problem>;

fn done() -> Answer {
    Ok(obj([]))
}

impl App {
    pub fn new(data: PathBuf, port: u16, engine: Engine, secret: String) -> App {
        let stored = files::read_json(&data.join("profiles.json"));
        let rows = stored.as_ref().and_then(|v| v.get("profiles")?.as_arr()).unwrap_or(&[]);
        App {
            profiles: Mutex::new(rows.iter().filter_map(Profile::from_json).collect()),
            settings: Mutex::new(settings::load(&data)),
            data,
            port,
            engine,
            secret,
            scanner: Scanner::default(),
            codes: Mutex::default(),
            tokens: Mutex::default(),
            seen: Mutex::new(Instant::now()),
            window: Mutex::default(),
        }
    }

    // ---- window and lifetime ----

    /// A code that lets one window in.
    pub fn new_code(&self) -> Result<String, String> {
        let code = random_hex(16)?;
        self.codes.lock().unwrap().push((code.clone(), Instant::now()));
        *self.seen.lock().unwrap() = Instant::now();
        Ok(code)
    }

    /// Opens a window that may talk to us.
    pub fn open_window(&self) {
        let Ok(code) = self.new_code() else { return };
        let url = format!("http://127.0.0.1:{}/#{code}", self.port);
        let child = window::open(&url, &self.data);
        let mut window = self.window.lock().unwrap();
        let still_open = window.as_mut().map_or(false, |w| matches!(w.try_wait(), Ok(None)));
        if still_open {
            // The browser of the first window shows this one too.
            if let Some(mut child) = child {
                std::thread::spawn(move || child.wait());
            }
        } else {
            *window = child;
        }
    }

    /// Whether nobody needs this program any more: no page, and no tunnel.
    pub fn is_idle(&self) -> bool {
        if self.engine.is_busy() {
            return false;
        }
        let quiet_for = self.seen.lock().unwrap().elapsed();
        let closed = self.window.lock().unwrap().as_mut().map_or(false, |w| matches!(w.try_wait(), Ok(Some(_))));
        quiet_for > PAGE_GONE || (closed && quiet_for > Duration::from_secs(5))
    }

    /// Ends the tunnel, puts the system back in order and closes the window.
    pub fn quit(&self) {
        self.scanner.stop();
        self.engine.finish();
        if let Some(mut w) = self.window.lock().unwrap().take() {
            let _ = w.kill();
        }
    }

    /// Everything `quit` does, finished when it returns.
    #[cfg(windows)]
    pub fn quit_now(&self) {
        self.quit();
        self.engine.wait_until_finished();
    }

    /// The state in a few words, for the tray.
    #[cfg(windows)]
    pub fn summary(&self) -> String {
        let run = self.engine.describe(|_| None);
        let word = match (run.str_at("phase").unwrap_or("off"), self.is_persian()) {
            ("on", false) => "connected",
            ("on", true) => "وصل است",
            ("starting", false) => "connecting",
            ("starting", true) => "در حال اتصال",
            ("lost", false) => "no answer",
            ("lost", true) => "پاسخی نمی‌آید",
            (_, false) => "disconnected",
            (_, true) => "قطع است",
        };
        format!("Artery: {word}")
    }

    #[cfg(windows)]
    pub fn menu_words(&self) -> [&'static str; 4] {
        if self.is_persian() {
            ["باز کردن آرتری", "اتصال", "قطع اتصال", "بستن کامل"]
        } else {
            ["Open Artery", "Connect", "Disconnect", "Quit"]
        }
    }

    #[cfg(windows)]
    fn is_persian(&self) -> bool {
        self.settings.lock().unwrap().lang == "fa"
    }

    pub fn connect_active(&self) {
        let id = self.settings.lock().unwrap().profile.clone();
        let _ = self.connect(&id);
    }

    pub fn wants_connection(&self) -> bool {
        self.settings.lock().unwrap().connect
    }

    // ---- requests ----

    pub fn serve(&self, request: &Request, stream: &mut TcpStream) {
        let refuse = |stream: &mut TcpStream, status: &str| respond(stream, status, "text/plain", b"");
        if request.header("host") != Some(&format!("127.0.0.1:{}", self.port)) {
            return refuse(stream, "403 Forbidden");
        }
        if request.method == "GET" {
            if let Some((_, kind, body)) = PAGES.iter().find(|p| p.0 == request.path) {
                return respond(stream, "200 OK", kind, body);
            }
        } else {
            let origin = format!("http://127.0.0.1:{}", self.port);
            let fair = request.header("x-artery") == Some("1")
                && request.header("content-type").map_or(false, |t| t.starts_with("application/json"))
                && request.header("origin").map_or(true, |o| o == origin);
            if request.method != "POST" || !fair {
                return refuse(stream, "403 Forbidden");
            }
        }
        let Ok(body) = json::parse(if request.body.is_empty() { "{}" } else { &request.body }) else {
            return refuse(stream, "400 Bad Request");
        };
        // Two things work without a token: getting one, and another start of this
        // program, which proves itself with a file only this user can read.
        let answer = match (&*request.method, &*request.path) {
            ("POST", "/api/enter") => match self.enter(body.str_at("code").unwrap_or("")) {
                Some(token) => Ok(obj([("token", token.into())])),
                None => return refuse(stream, "401 Unauthorized"),
            },
            ("POST", "/api/open") if same_secret(body.str_at("secret").unwrap_or(""), &self.secret) => {
                if body.bool_at("window") == Some(true) {
                    self.open_window();
                }
                done()
            }
            (method, path) => {
                let token = request.header("x-artery-token").unwrap_or("");
                let window = self.tokens.lock().unwrap().iter().rev().position(|t| same_secret(t, token));
                match window {
                    None => return refuse(stream, "401 Unauthorized"),
                    Some(0) => {}
                    Some(_) => return refuse(stream, "410 Gone"), // that page closes now
                }
                *self.seen.lock().unwrap() = Instant::now();
                match self.answer(method, path, &request.query, &body) {
                    Some(a) => a,
                    None => return refuse(stream, "404 Not Found"),
                }
            }
        };
        let (status, v) = match answer {
            Ok(v) => ("200 OK", v),
            Err(p) => ("400 Bad Request", obj([("code", p.code.into()), ("detail", p.detail.into())])),
        };
        respond(stream, status, "application/json", v.to_string().as_bytes());
    }

    /// Trades a code for a token.
    fn enter(&self, code: &str) -> Option<String> {
        let mut codes = self.codes.lock().unwrap();
        codes.retain(|c| c.1.elapsed() < CODE_LIFE);
        let at = codes.iter().position(|c| same_secret(&c.0, code))?;
        codes.remove(at);
        let token = random_hex(32).ok()?;
        self.tokens.lock().unwrap().push(token.clone());
        Some(token)
    }

    fn answer(&self, method: &str, path: &str, query: &str, v: &Json) -> Option<Answer> {
        let id = v.str_at("id").unwrap_or("");
        Some(match (method, path) {
            ("GET", "/api/state") => Ok(self.state()),
            ("GET", "/api/log") => Ok(self.engine.log_after(query.strip_prefix("after=").and_then(|n| n.parse().ok()).unwrap_or(0))),
            ("POST", "/api/profile/save") => self.save_profile(v),
            ("POST", "/api/profile/delete") => self.delete_profile(id),
            ("POST", "/api/profile/share") => self.profile(id).map(|p| obj([("link", p.share_link().into())])),
            ("POST", "/api/import") => self.import(v.str_at("text").unwrap_or(""), v.str_at("name").unwrap_or("")),
            ("POST", "/api/connect") => self.connect(id),
            ("POST", "/api/disconnect") => {
                self.engine.order(Order::Disconnect);
                done()
            }
            ("POST", "/api/proxy") => {
                self.engine.order(Order::Proxy(v.bool_at("on") == Some(true)));
                done()
            }
            ("POST", "/api/scan") => self.scan(id, "scan", v.bool_at("builtin") == Some(true)),
            ("POST", "/api/check") => self.scan(id, "check", false),
            ("POST", "/api/scan/stop") => {
                self.scanner.stop();
                done()
            }
            ("POST", "/api/server") => self.new_server(v),
            ("POST", "/api/settings") => self.save_settings(v),
            ("POST", "/api/reveal") => {
                let dir = self.data.join(if v.str_at("what") == Some("servers") { "servers" } else { "" });
                window::reveal(&dir);
                done()
            }
            ("POST", "/api/quit") => {
                self.engine.order(Order::Quit);
                done()
            }
            _ => return None,
        })
    }

    fn state(&self) -> Json {
        let profiles = self.profiles.lock().unwrap().clone();
        let settings = self.settings.lock().unwrap().clone();
        // The page is about the tunnel that runs, else about the one chosen last.
        let wanted = self.engine.profile_id().unwrap_or(settings.profile.clone());
        let active = profiles.iter().find(|p| p.id == wanted).or(profiles.first());
        let platform = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
        obj([
            ("run", self.engine.describe(|id| profiles.iter().find(|p| p.id == id).cloned())),
            ("scan", self.scanner.describe()),
            ("active", active.map(|p| p.id.as_str()).into()),
            ("profiles", profiles.iter().map(|p| p.to_json(false)).collect::<Vec<_>>().into()),
            ("settings", settings.to_json()),
            ("autostart", autostart::is_on().into()),
            ("platform", platform.into()),
            ("can_proxy", sysproxy::supported().into()),
            ("version", env!("CARGO_PKG_VERSION").into()),
            ("engine_version", self.engine.version().into()),
            ("has_engine", self.engine.binary(ARTERY).is_some().into()),
            ("has_masterdns", self.engine.binary(profile::MASTERDNS).is_some().into()),
            ("data", self.data.display().to_string().into()),
        ])
    }

    // ---- profiles ----

    fn profile(&self, id: &str) -> Result<Profile, Problem> {
        self.profiles.lock().unwrap().iter().find(|p| p.id == id).cloned().ok_or_else(|| problem("no_profile", id))
    }

    /// Stores the list; the one in memory changes only if that works.
    fn store(&self, list: Vec<Profile>) -> Result<(), Problem> {
        let all = obj([("version", 3u64.into()), ("profiles", list.iter().map(|p| p.to_json(true)).collect::<Vec<_>>().into())]);
        files::write_private(&self.data.join("profiles.json"), all.to_string().as_bytes()).map_err(|e| problem("disk", e))?;
        *self.profiles.lock().unwrap() = list;
        Ok(())
    }

    fn put(&self, mut p: Profile) -> Answer {
        p.check()?;
        let mut list = self.profiles.lock().unwrap().clone();
        if p.id.is_empty() {
            p.id = format!("p{}", random_hex(8).map_err(|e| problem("disk", e))?);
        }
        let id = p.id.clone();
        match list.iter_mut().find(|o| o.id == id) {
            Some(old) => *old = p,
            None => list.push(p),
        }
        self.store(list)?;
        Ok(obj([("id", id.into())]))
    }

    fn save_profile(&self, v: &Json) -> Answer {
        let mut p = match v.str_at("id") {
            Some(id) if !id.is_empty() => self.profile(id)?,
            _ => Profile::default(),
        };
        p.update(v)?;
        self.put(p)
    }

    fn delete_profile(&self, id: &str) -> Answer {
        if self.engine.profile_id().as_deref() == Some(id) {
            self.engine.order(Order::Disconnect);
        }
        let mut list = self.profiles.lock().unwrap().clone();
        list.retain(|p| p.id != id);
        self.store(list)?;
        let _ = std::fs::remove_file(self.data.join(format!("history-{id}.json")));
        done()
    }

    fn import(&self, text: &str, name: &str) -> Answer {
        let p = profile::import(text, name)?;
        // The same tunnel again: bring it up to date instead of adding a twin.
        let known = self.profiles.lock().unwrap().iter().find(|o| o.domain == p.domain && o.key == p.key && o.engine == p.engine).cloned();
        let answer = match known {
            Some(old) => self.put(Profile { resolvers: p.resolvers, ..old }),
            None => self.put(p),
        }?;
        if !self.engine.is_busy() {
            self.save_settings(&obj([("profile", answer.get("id").cloned().unwrap_or(Json::Null))]))?;
        }
        Ok(answer)
    }

    fn save_settings(&self, v: &Json) -> Answer {
        if let Some(on) = v.bool_at("autostart") {
            autostart::set(on).map_err(|e| problem("autostart", e))?;
        }
        let mut settings = self.settings.lock().unwrap();
        settings.update(v);
        settings::save(&self.data, &settings).map_err(|e| problem("disk", e))?;
        done()
    }

    // ---- the tunnel ----

    fn connect(&self, id: &str) -> Answer {
        let first = self.profiles.lock().unwrap().first().map_or(String::new(), |p| p.id.clone());
        let p = self.profile(id).or_else(|_| self.profile(&first))?;
        p.check()?;
        self.save_settings(&obj([("profile", p.id.as_str().into())]))?;
        self.engine.order(Order::Connect(Box::new(p)));
        done()
    }

    fn scan(&self, id: &str, kind: &'static str, builtin: bool) -> Answer {
        let p = self.profile(id)?;
        if p.engine != ARTERY {
            return Err(problem("not_artery", ""));
        }
        let engine = self.engine.binary(ARTERY).ok_or_else(|| problem("engine_missing", ARTERY))?;
        self.scanner.start(engine, &self.data, &p, kind, builtin)?;
        done()
    }

    /// The files for a server of one's own, the DNS records it needs, and the
    /// profile to use it with.
    fn new_server(&self, v: &Json) -> Answer {
        let domain = v.str_at("domain").unwrap_or("").trim().trim_end_matches('.').to_ascii_lowercase();
        let address = v.str_at("address").unwrap_or("").trim().to_string();
        if !is_domain(&domain) || domain.split('.').count() < 3 {
            return Err(problem("server_domain", domain));
        }
        let ip = address.parse::<IpAddr>().map_err(|_| problem("server_address", &*address))?;
        let engine = self.engine.binary(ARTERY).ok_or_else(|| problem("engine_missing", ARTERY))?;
        let dir = self.data.join("servers").join(&domain);
        let resolvers = v.strs_at("resolvers").unwrap_or_default().join(",");
        let mut command = Command::new(engine);
        command.args(["setup", "--yes", "--domain", &domain, "--server-ip", &address, "--out-dir"]).arg(&dir);
        command.args(["--resolvers", if resolvers.is_empty() { "1.1.1.1,8.8.8.8,9.9.9.9" } else { &resolvers }]);
        // An existing server keeps its key: the files are shown again.
        if !dir.join("server.json").is_file() {
            files::private_dir(&dir).map_err(|e| problem("disk", e))?;
            let out = quiet(&mut command).output().map_err(|e| problem("engine_start", e.to_string()))?;
            if !out.status.success() {
                return Err(problem("engine_exit", last_error(&String::from_utf8_lossy(&out.stderr))));
            }
        }
        let text = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| problem("disk", e.to_string()));
        let server = json::parse(&text("server.json")?).map_err(|e| problem("disk", e))?;
        let id = self.import(&text("client.json")?, &domain)?;
        let record = if ip.is_ipv4() { "A" } else { "AAAA" };
        let ns = server.str_at("ns_host").unwrap_or("");
        Ok(obj([
            ("id", id.get("id").cloned().unwrap_or(Json::Null)),
            ("domain", domain.as_str().into()),
            ("address", address.as_str().into()),
            ("file", dir.join("server.json").display().to_string().into()),
            ("records", vec![strings(&[ns.to_string(), record.into(), address.clone()]), strings(&[domain.clone(), "NS".into(), ns.to_string()])].into()),
        ]))
    }
}

/// Whether a copy of this program runs already. Asks it to show its window, if
/// `window`.
pub fn poke(data: &Path, window: bool) -> bool {
    use std::io::{Read, Write};
    let Some(v) = files::read_json(&data.join("instance.json")) else { return false };
    let (Some(port), Some(secret)) = (v.u64_at("port"), v.str_at("secret")) else { return false };
    let body = obj([("secret", secret.into()), ("window", window.into())]).to_string();
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port as u16)) else { return false };
    #[cfg(windows)]
    crate::win::let_others_come_to_the_front();
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let request = format!("POST /api/open HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Artery: 1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    let mut answer = String::new();
    stream.write_all(request.as_bytes()).is_ok() && stream.read_to_string(&mut answer).is_ok() && answer.starts_with("HTTP/1.1 200")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::tests::KEY;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    struct Site {
        app: App,
        listener: TcpListener,
    }

    fn site(name: &str) -> Site {
        let dir = files::test_dir(name);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (engine, _) = Engine::new(&dir, &dir);
        let app = App::new(dir, listener.local_addr().unwrap().port(), engine, "s3cret".into());
        Site { app, listener }
    }

    impl Site {
        fn raw(&self, request: &str) -> (u16, String) {
            let mut client = TcpStream::connect(("127.0.0.1", self.app.port)).unwrap();
            client.write_all(request.replace("HOST", &format!("127.0.0.1:{}", self.app.port)).as_bytes()).unwrap();
            let (mut stream, _) = self.listener.accept().unwrap();
            let request = crate::http::read(&mut stream).unwrap();
            self.app.serve(&request, &mut stream);
            drop(stream);
            let mut text = Vec::new();
            client.read_to_end(&mut text).unwrap();
            let text = String::from_utf8_lossy(&text).into_owned();
            (text[9..12].parse().unwrap(), text.split_once("\r\n\r\n").unwrap().1.to_string())
        }
        fn post(&self, token: &str, path: &str, body: &str) -> (u16, Json) {
            let (code, text) = self.raw(&format!("POST {path} HTTP/1.1\r\nHost: HOST\r\nX-Artery: 1\r\nX-Artery-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
            (code, json::parse(&text).unwrap_or(Json::Null))
        }
        fn token(&self) -> String {
            self.app.codes.lock().unwrap().push(("code".into(), Instant::now()));
            self.post("", "/api/enter", r#"{"code":"code"}"#).1.str_at("token").unwrap().to_string()
        }
    }

    #[test]
    fn nobody_gets_in_without_the_code() {
        let s = site("enter");
        // The page holds no secret, and nothing works without a token.
        let (code, page) = s.raw("GET / HTTP/1.1\r\nHost: HOST\r\n\r\n");
        assert!(code == 200 && !page.contains("s3cret"));
        assert_eq!(s.raw("GET /api/state HTTP/1.1\r\nHost: HOST\r\n\r\n").0, 401);
        assert_eq!(s.post("", "/api/enter", r#"{"code":"guess"}"#).0, 401);
        assert_eq!(s.post("", "/api/open", r#"{"secret":"guess"}"#).0, 401);
        let token = s.token();
        assert_eq!(s.post("", "/api/enter", r#"{"code":"code"}"#).0, 401); // used up
        assert_eq!(s.raw(&format!("GET /api/state HTTP/1.1\r\nHost: HOST\r\nX-Artery-Token: {token}\r\n\r\n")).0, 200);
        // Other names for this address, other pages, forms.
        assert_eq!(s.raw("GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n").0, 403);
        let form = |extra: &str| s.raw(&format!("POST /api/disconnect HTTP/1.1\r\nHost: HOST\r\nX-Artery-Token: {token}\r\n{extra}\r\n")).0;
        assert_eq!(form("Content-Type: application/json\r\n"), 403);
        assert_eq!(form("X-Artery: 1\r\nContent-Type: text/plain\r\n"), 403);
        assert_eq!(form("X-Artery: 1\r\nContent-Type: application/json\r\nOrigin: http://evil.example\r\n"), 403);
        assert_eq!(form("X-Artery: 1\r\nContent-Type: application/json\r\n"), 200);
        std::fs::remove_dir_all(&s.app.data).unwrap();
    }

    #[test]
    fn a_new_window_replaces_the_old_one() {
        let s = site("windows");
        let (old, new) = (s.token(), s.token());
        let ask = |token: &str| s.raw(&format!("GET /api/state HTTP/1.1\r\nHost: HOST\r\nX-Artery-Token: {token}\r\n\r\n")).0;
        assert_eq!((ask(&old), ask(&new), ask("nonsense")), (410, 200, 401));
        assert_eq!(s.post(&old, "/api/disconnect", "{}").0, 410);
        std::fs::remove_dir_all(&s.app.data).unwrap();
    }

    #[test]
    fn profiles_through_the_page() {
        let s = site("profiles");
        let t = s.token();
        let (code, v) = s.post(&t, "/api/profile/save", r#"{"name":"a","domain":"nonsense"}"#);
        assert_eq!((code, v.str_at("code")), (400, Some("domain")));
        let body = format!(r#"{{"name":"a","domain":"t.example.com","key":"{KEY}","resolvers":["1.1.1.1"]}}"#);
        let id = s.post(&t, "/api/profile/save", &body).1.str_at("id").unwrap().to_string();
        assert_eq!(s.post(&t, "/api/profile/save", &format!(r#"{{"id":"{id}","http_port":9090}}"#)).0, 200);
        // The same tunnel imported again is the same profile.
        let link = s.post(&t, "/api/profile/share", &format!(r#"{{"id":"{id}"}}"#)).1.str_at("link").unwrap().to_string();
        assert_eq!(s.post(&t, "/api/import", &format!(r#"{{"text":"{link}"}}"#)).1.str_at("id"), Some(&*id));
        // It is still there after a restart, and no answer but the link has the key.
        let again = App::new(s.app.data.clone(), 1, Engine::new(Path::new("."), Path::new(".")).0, String::new());
        let p = again.profile(&id).unwrap();
        assert_eq!((p.http_port, p.key.as_str()), (9090, KEY));
        assert!(!s.app.state().to_string().contains(KEY));
        assert_eq!(s.app.state().str_at("active"), Some(&*id));
        assert_eq!(s.post(&t, "/api/profile/delete", &format!(r#"{{"id":"{id}"}}"#)).0, 200);
        assert_eq!(s.post(&t, "/api/connect", "{}").1.str_at("code"), Some("no_profile"));
        assert_eq!(s.post(&t, "/api/nonsense", "{}").0, 404);
        std::fs::remove_dir_all(&s.app.data).unwrap();
    }

    #[test]
    fn a_second_start_reaches_the_first() {
        let s = site("poke");
        assert!(!poke(&s.app.data, false)); // nobody there
        for (secret, found) in [("wrong", false), ("s3cret", true)] {
            let card = format!(r#"{{"port":{},"secret":"{secret}"}}"#, s.app.port);
            files::write_private(&s.app.data.join("instance.json"), card.as_bytes()).unwrap();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let (mut stream, _) = s.listener.accept().unwrap();
                    let request = crate::http::read(&mut stream).unwrap();
                    assert_eq!((request.path.as_str(), request.header("x-artery")), ("/api/open", Some("1")));
                    s.app.serve(&request, &mut stream);
                });
                assert_eq!(poke(&s.app.data, false), found);
            });
        }
        assert!(s.app.codes.lock().unwrap().is_empty()); // no window was opened
        std::fs::remove_dir_all(&s.app.data).unwrap();
    }
}
