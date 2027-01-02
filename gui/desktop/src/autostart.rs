//! Starting with the computer, for this user only.

#[cfg(not(windows))]
use std::path::{Path, PathBuf};

#[cfg(windows)]
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The file that makes the desktop start us.
#[cfg(not(windows))]
fn entry() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/LaunchAgents/io.github.justbehrad.artery.plist"));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map_or(home.join(".config"), PathBuf::from);
    Some(config.join("autostart/artery.desktop"))
}

pub fn is_on() -> bool {
    #[cfg(windows)]
    return crate::win::reg_get(RUN, "Artery").is_some();
    #[cfg(not(windows))]
    entry().map_or(false, |p| p.is_file())
}

pub fn set(on: bool) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let line = format!("\"{}\" --background", me.display());
        if crate::win::reg_set(RUN, "Artery", on.then_some(&line), false) {
            return Ok(());
        }
        Err("the registry refused it".into())
    }
    #[cfg(not(windows))]
    {
        let path = entry().ok_or("no home directory")?;
        if !on {
            let gone = std::fs::remove_file(&path);
            return gone.or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) });
        }
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, entry_text(&me)).map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
fn entry_text(me: &Path) -> String {
    if cfg!(target_os = "macos") {
        let path = me.display().to_string().replace('&', "&amp;").replace('<', "&lt;");
        return format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\"><dict><key>Label</key><string>io.github.justbehrad.artery</string>\
             <key>ProgramArguments</key><array><string>{path}</string><string>--background</string></array>\
             <key>RunAtLoad</key><true/></dict></plist>\n"
        );
    }
    // Quoting rules of the Desktop Entry Specification.
    let path = me.display().to_string().replace('\\', "\\\\\\\\").replace('"', "\\\\\"").replace('$', "\\\\$").replace('`', "\\\\`").replace('%', "%%");
    format!("[Desktop Entry]\nType=Application\nName=Artery\nExec=\"{path}\" --background\nX-GNOME-Autostart-enabled=true\n")
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_entry_quotes_the_path() {
        let text = entry_text(Path::new("/opt/my apps/100% \"art\"/artery-gui"));
        assert!(text.contains("Exec=\"/opt/my apps/100%% \\\\\"art\\\\\"/artery-gui\" --background\n"), "{text}");
    }
}
