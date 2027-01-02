//! Runs `artery scan` and `artery check` and keeps their results for the page.

use crate::engine::{last_error, quiet};
use crate::files;
use crate::json::{self, obj, Json};
use crate::profile::{problem, Problem, Profile};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Job {
    number: u64,
    profile: String,
    /// "scan" looks for better resolvers, "check" explains the tunnel.
    kind: &'static str,
    child: Option<Child>,
    done: u64,
    of: u64,
    rows: Vec<Json>,
    verdict: String,
    failure: Option<Problem>,
    running: bool,
}

#[derive(Clone, Default)]
pub struct Scanner(Arc<Mutex<Job>>);

impl Scanner {
    /// Starts a scan of the profile's resolvers, and of the engine's own list if
    /// `builtin`. It replaces a scan that is still running.
    pub fn start(&self, engine: PathBuf, data: &Path, p: &Profile, kind: &'static str, builtin: bool) -> Result<(), Problem> {
        p.check()?;
        self.stop();
        let config = data.join("run").join("scan.json");
        let text = p.artery_config(&data.join("run"), None).to_string();
        files::write_private(&config, text.as_bytes()).map_err(|e| problem("disk", e))?;
        let mut command = Command::new(engine);
        command.args([kind, "--json", "--config"]).arg(&config);
        if kind == "scan" {
            command.arg("--save").arg(data.join(format!("history-{}.json", p.id)));
            if builtin {
                command.arg("--builtin");
            }
        }
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = quiet(&mut command).spawn().map_err(|e| problem("engine_start", e.to_string()))?;
        let (out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let number = {
            let mut job = self.0.lock().unwrap();
            let number = job.number + 1;
            *job = Job { number, profile: p.id.clone(), kind, child: Some(child), running: true, ..Job::default() };
            number
        };
        let me = self.clone();
        std::thread::spawn(move || {
            let complaints = std::thread::spawn(move || {
                let mut text = String::new();
                let _ = err.read_to_string(&mut text);
                text
            });
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(row) = json::parse(&line) {
                    me.take(number, row);
                }
            }
            me.finish(number, &complaints.join().unwrap_or_default());
        });
        Ok(())
    }

    fn take(&self, number: u64, row: Json) {
        let mut job = self.0.lock().unwrap();
        if job.number != number {
            return;
        }
        job.of = row.u64_at("of").unwrap_or(job.of);
        if row.bool_at("finished") == Some(true) {
            job.verdict = row.str_at("verdict").unwrap_or("").into();
        } else {
            job.done = row.u64_at("done").unwrap_or(job.done);
            job.rows.push(row);
        }
    }

    fn finish(&self, number: u64, complaints: &str) {
        let mut job = self.0.lock().unwrap();
        if job.number != number {
            return;
        }
        if let Some(mut child) = job.child.take() {
            let _ = child.wait();
        }
        if job.verdict.is_empty() && job.running {
            job.failure = Some(problem("engine_exit", last_error(complaints)));
        }
        job.running = false;
    }

    /// Ends a running scan; what it has found so far stays.
    pub fn stop(&self) {
        let mut job = self.0.lock().unwrap();
        job.running = false;
        if let Some(mut child) = job.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// The page shows what works; of the rest it only needs the count.
    pub fn describe(&self) -> Json {
        let job = self.0.lock().unwrap();
        if job.kind.is_empty() {
            return Json::Null;
        }
        let works = |r: &&Json| r.bool_at("tunnel_ok") == Some(true);
        let mut rows: Vec<Json> = if job.kind == "check" { job.rows.clone() } else { job.rows.iter().filter(works).cloned().collect() };
        rows.sort_by_key(|r| (!works(&r), r.u64_at("rtt_ms").unwrap_or(0)));
        rows.truncate(60);
        obj([
            ("number", job.number.into()),
            ("kind", job.kind.into()),
            ("profile", job.profile.as_str().into()),
            ("running", job.running.into()),
            ("done", job.done.into()),
            ("of", job.of.into()),
            ("usable", (job.rows.iter().filter(works).count() as u64).into()),
            ("rows", rows.into()),
            ("verdict", job.verdict.as_str().into()),
            ("failure", job.failure.as_ref().map(|p| obj([("code", p.code.into()), ("detail", p.detail.as_str().into())])).into()),
        ])
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::profile::tests::sample;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    fn scan(name: &str, script: &str) -> (Scanner, PathBuf) {
        let dir = files::test_dir(name);
        let engine = dir.join("artery");
        std::fs::write(&engine, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o755)).unwrap();
        let s = Scanner::default();
        s.start(engine, &dir, &sample(), "scan", true).unwrap();
        (s, dir)
    }

    fn wait(s: &Scanner) -> Json {
        let t = Instant::now();
        while s.describe().bool_at("running") == Some(true) {
            assert!(t.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
        }
        s.describe()
    }

    #[test]
    fn results_best_first() {
        let (s, dir) = scan("scan", r#"case "$*" in "scan --json --config "*" --builtin") ;; *) exit 1 ;; esac
            echo '{"done":1,"of":3,"addr":"1.1.1.1:53","rtt_ms":90,"tunnel_ok":true,"verdict":"works"}'
            echo '{"done":2,"of":3,"addr":"9.9.9.9:53","rtt_ms":0,"tunnel_ok":false,"verdict":"silent"}'
            echo '{"done":3,"of":3,"addr":"8.8.8.8:53","rtt_ms":30,"tunnel_ok":true,"verdict":"works"}'
            echo '{"finished":true,"of":3,"usable":2,"verdict":"works"}'"#);
        let d = wait(&s);
        let rows: Vec<_> = d.get("rows").unwrap().as_arr().unwrap().iter().map(|r| r.str_at("addr").unwrap()).collect();
        assert_eq!(rows, ["8.8.8.8:53", "1.1.1.1:53"]);
        assert_eq!((d.u64_at("done"), d.u64_at("usable"), d.str_at("verdict")), (Some(3), Some(2), Some("works")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_scan_that_cannot_start_says_why() {
        let (s, dir) = scan("scan2", "echo 'artery: error: psk must be right' >&2; exit 1");
        assert_eq!(wait(&s).get("failure").unwrap().str_at("detail"), Some("psk must be right"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_stopped_scan_keeps_its_results() {
        let (s, dir) = scan("scan3", r#"echo '{"done":1,"of":9,"addr":"1.1.1.1:53","tunnel_ok":true,"rtt_ms":5}'; exec sleep 60"#);
        let t = Instant::now();
        while s.describe().u64_at("done") != Some(1) {
            assert!(t.elapsed() < Duration::from_secs(10));
        }
        s.stop();
        let d = wait(&s);
        assert_eq!((d.u64_at("usable"), d.get("failure")), (Some(1), Some(&Json::Null)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
