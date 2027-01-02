//! artery-gui: the desktop app for the Artery DNS tunnel.
//!
//! A small web server on 127.0.0.1 and one page, shown in a window of its own.
//! The engine (`artery client`) is a child process; its status file and its log
//! are all this program knows about the tunnel (gui/STATUS-CONTRACT.md).
//!
//!   app        what the page can ask for, and who may ask
//!   engine     runs and watches the engine
//!   scan       resolver scans and the connection check
//!   profile    profiles: checks, import, links, engine configs
//!   sysproxy   the system's proxy setting
//!   window, autostart, settings, files, http, json, win   the small things
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod autostart;
mod engine;
mod files;
mod http;
mod json;
mod profile;
mod scan;
mod settings;
mod sysproxy;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod win;
mod window;

use app::App;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const HELP: &str = "\
artery-gui: the desktop app for the Artery DNS tunnel

usage: artery-gui [--background] [--port N] [--data-dir DIR] [--no-open]

  --background    start without a window (connects if the settings say so)
  --port N        listen on 127.0.0.1:N instead of a free port
  --data-dir DIR  where profiles and settings live
  --no-open       print the address instead of opening a window; it works once

The engine, `artery`, has to be next to this program.";

struct Options {
    background: bool,
    open: bool,
    port: u16,
    data: PathBuf,
}

fn main() {
    #[cfg(windows)]
    win::use_console_of_parent();
    let options = match options(std::env::args().skip(1)) {
        Ok(Some(o)) => o,
        Ok(None) => return,
        Err(why) => fail(&why),
    };
    if let Err(why) = files::private_dir(&options.data) {
        fail(&why);
    }
    // Two copies would fight over one engine and one system proxy.
    if app::poke(&options.data, options.open && !options.background) {
        if options.open {
            return; // the one that runs shows its window now, if that was asked for
        }
        fail("Artery runs already with this data directory");
    }
    if let Err(why) = run(options) {
        fail(&why);
    }
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut o = Options { background: false, open: true, port: 0, data: files::data_dir() };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match &*arg {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(None);
            }
            "--version" | "-V" => {
                println!("artery-gui {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--background" => o.background = true,
            "--no-open" => o.open = false,
            "--port" => o.port = value()?.parse().map_err(|_| "--port needs a number up to 65535")?,
            "--data-dir" => o.data = value()?.into(),
            _ => return Err(format!("unknown option: {arg} (see --help)")),
        }
    }
    Ok(Some(o))
}

/// Logging out, Ctrl+C and `kill` end the program in order: the system proxy must
/// not be left pointing at a tunnel that is gone.
#[cfg(unix)]
mod signals {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    static CAME: AtomicBool = AtomicBool::new(false);

    extern "C" {
        fn signal(number: i32, handler: extern "C" fn(i32)) -> usize;
    }
    extern "C" fn note(_: i32) {
        CAME.store(true, Relaxed);
    }
    pub fn watch() {
        for number in [1, 2, 15] {
            unsafe { signal(number, note) };
        }
    }
    pub fn came() -> bool {
        CAME.load(Relaxed)
    }
}

/// Says what went wrong where the user can see it.
fn fail(why: &str) -> ! {
    eprintln!("artery-gui: {why}");
    #[cfg(windows)]
    win::message(why);
    std::process::exit(1);
}

fn run(options: Options) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", options.port)).map_err(|e| format!("cannot listen on 127.0.0.1:{}: {e}", options.port))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let secret = files::random_hex(32)?;
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
    let (engine, inbox) = engine::Engine::new(&options.data, &here);
    let app = Arc::new(App::new(options.data, port, engine, secret));
    let instance = app.data.join("instance.json");
    let card = json::obj([("port", port.into()), ("secret", app.secret.as_str().into())]);
    files::write_private(&instance, card.to_string().as_bytes())?;

    // The engine's thread is the last one to go: it restores the system proxy.
    let keeper = {
        let app = Arc::clone(&app);
        std::thread::spawn(move || app.engine.run(inbox))
    };
    {
        let app = Arc::clone(&app);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let app = Arc::clone(&app);
                std::thread::spawn(move || {
                    let mut stream = stream;
                    if let Some(request) = http::read(&mut stream) {
                        app.serve(&request, &mut stream);
                    }
                });
            }
        });
    }
    if app.wants_connection() {
        app.connect_active();
    }
    #[cfg(windows)]
    tray::show(Arc::clone(&app));
    if !options.open {
        println!("http://127.0.0.1:{port}/#{}", app.new_code()?);
    } else if !options.background {
        app.open_window();
    }
    // Started with the computer, the icon next to the clock is there to stay.
    // Other systems have no icon: a program nobody can see has to end.
    let stays = options.background && cfg!(windows);
    #[cfg(unix)]
    signals::watch();
    while !keeper.is_finished() {
        std::thread::sleep(Duration::from_millis(300));
        if !stays && app.is_idle() {
            break;
        }
        #[cfg(unix)]
        if signals::came() {
            break;
        }
    }
    app.quit();
    let _ = keeper.join();
    let _ = std::fs::remove_file(instance);
    Ok(())
}
