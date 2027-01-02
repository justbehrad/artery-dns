//! Shows the page: in a window of its own where a Chromium browser is installed
//! (every Windows 10 and 11 has Edge), else in a tab of the default browser.

use crate::engine::quiet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

/// Opens `url`. The returned process lives as long as the window; None when a
/// browser that was running already took over.
pub fn open(url: &str, data: &Path) -> Option<Child> {
    if std::env::var_os("ARTERY_GUI_TAB").is_none() {
        if let Some(browser) = find_chromium() {
            let mut command = Command::new(browser);
            command
                .arg(format!("--app={url}"))
                // A profile of its own: its own window, and no extension of the
                // user's browser can look at the page.
                .arg(format!("--user-data-dir={}", data.join("window").display()))
                .args(["--window-size=1120,800", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--disable-extensions", "--disable-background-mode", "--no-proxy-server"]);
            if let Some(extra) = std::env::var_os("ARTERY_GUI_BROWSER_ARGS") {
                command.args(extra.to_string_lossy().split(' '));
            }
            if let Ok(child) = quiet(&mut command).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
                return Some(child);
            }
        }
    }
    show(url);
    None
}

/// Opens a folder in the file manager.
pub fn reveal(path: &Path) {
    show(&path.display().to_string());
}

fn show(what: &str) {
    #[cfg(windows)]
    crate::win::shell_open(what);
    #[cfg(not(windows))]
    {
        let tool = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        if let Ok(mut child) = quiet(Command::new(tool).arg(what)).spawn() {
            std::thread::spawn(move || child.wait());
        }
    }
}

#[cfg(windows)]
fn find_chromium() -> Option<PathBuf> {
    let apps = [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe", r"BraveSoftware\Brave-Browser\Application\brave.exe", r"Chromium\Application\chrome.exe", r"Vivaldi\Application\vivaldi.exe"];
    let roots = ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432", "LOCALAPPDATA"].into_iter().filter_map(std::env::var_os);
    let roots: Vec<PathBuf> = roots.map(PathBuf::from).collect();
    apps.iter().flat_map(|a| roots.iter().map(move |r| r.join(a))).find(|p| p.is_file())
}

#[cfg(target_os = "macos")]
fn find_chromium() -> Option<PathBuf> {
    let apps = ["Google Chrome", "Microsoft Edge", "Brave Browser", "Chromium", "Vivaldi"];
    let places = ["/Applications".into(), PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Applications")];
    apps.iter().flat_map(|a| places.iter().map(move |p| p.join(format!("{a}.app/Contents/MacOS/{a}")))).find(|p| p.is_file())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn find_chromium() -> Option<PathBuf> {
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "microsoft-edge-stable", "brave-browser", "vivaldi-stable"];
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    names.iter().flat_map(|n| dirs.iter().map(move |d| d.join(n))).find(|p| p.is_file())
}
