//! The data directory: private files, written whole or not at all.

use crate::json::{self, Json};
use std::fs;
#[cfg(unix)]
use std::io::Read;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Where profiles, settings and the engine's run files live.
pub fn data_dir() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("ARTERY_GUI_DATA") {
        return dir;
    }
    if cfg!(windows) {
        if let Some(dir) = var("LOCALAPPDATA") {
            return dir.join("artery-gui");
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(home) = var("HOME") {
            return home.join("Library/Application Support/artery-gui");
        }
    }
    if let Some(dir) = var("XDG_DATA_HOME") {
        return dir.join("artery-gui");
    }
    match var("HOME") {
        Some(home) => home.join(".local/share/artery-gui"),
        None => PathBuf::from("artery-gui-data"),
    }
}

/// Creates `dir` for its owner only. On Windows the user's own profile
/// directory already keeps others out.
pub fn private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Replaces a file that only its owner can read.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("no directory")?;
    private_dir(dir)?;
    let temp = dir.join(format!(".new-{}", random_hex(8)?));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let done = options
        .open(&temp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&temp, path));
    done.map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("cannot write {}: {e}", path.display())
    })
}

/// A JSON file, or None when it is missing, huge or broken.
pub fn read_json(path: &Path) -> Option<Json> {
    if fs::metadata(path).ok()?.len() > 4 << 20 {
        return None;
    }
    json::parse(&fs::read_to_string(path).ok()?).ok()
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub fn random_hex(bytes: usize) -> Result<String, String> {
    let mut raw = vec![0u8; bytes];
    os_random(&mut raw)?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(unix)]
fn os_random(out: &mut [u8]) -> Result<(), String> {
    let got = fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(out));
    got.map_err(|e| format!("no random numbers from the system: {e}"))
}

#[cfg(windows)]
fn os_random(out: &mut [u8]) -> Result<(), String> {
    crate::win::random(out)
}

/// Compares secrets without telling by the time where they differ.
pub fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// An empty directory for one test.
#[cfg(test)]
pub fn test_dir(name: &str) -> PathBuf {
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("artery-gui-test-{}-{n}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    private_dir(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_private_and_replaced_whole() {
        let dir = test_dir("files");
        let path = dir.join("sub/p.json");
        write_private(&path, b"{\"a\":1}").unwrap();
        write_private(&path, b"{\"a\":2}").unwrap();
        assert_eq!(read_json(&path).unwrap().u64_at("a"), Some(2));
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1); // no leftovers
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        }
        assert!(read_json(&dir.join("none")).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn secrets() {
        let (a, b) = (random_hex(16).unwrap(), random_hex(16).unwrap());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(same_secret(&a, &a.clone()));
        assert!(!same_secret(&a, &b) && !same_secret(&a, &a[1..]));
    }
}
