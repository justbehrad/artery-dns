//! The few Windows functions this program needs.

use std::ffi::c_void;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

pub type Handle = *mut c_void;

#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(process: u32) -> i32;
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(key: Handle, place: *const u16, name: *const u16, accept: u32, kind: *mut u32, data: *mut c_void, len: *mut u32) -> i32;
    fn RegSetKeyValueW(key: Handle, place: *const u16, name: *const u16, kind: u32, data: *const c_void, len: u32) -> i32;
    fn RegDeleteKeyValueW(key: Handle, place: *const u16, name: *const u16) -> i32;
}
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(algorithm: Handle, out: *mut u8, len: u32, flags: u32) -> i32;
}
#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(internet: Handle, option: u32, data: *const c_void, len: u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(window: Handle, verb: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> Handle;
}
#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
    fn MessageBoxW(window: Handle, text: *const u16, title: *const u16, kind: u32) -> i32;
}

pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn random(out: &mut [u8]) -> Result<(), String> {
    // 2 = the system's preferred generator.
    let status = unsafe { BCryptGenRandom(null_mut(), out.as_mut_ptr(), out.len() as u32, 2) };
    if status == 0 { Ok(()) } else { Err(format!("no random numbers from the system ({status:#x})")) }
}

/// A windowed program has no console; started from one, --help should still show.
pub fn use_console_of_parent() {
    unsafe { AttachConsole(u32::MAX) };
}

pub fn message(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Artery").as_ptr(), 0x10) };
}

/// The program that the user starts may take the front; it passes that right on,
/// else the window of the copy that runs already would open behind the others.
pub fn let_others_come_to_the_front() {
    unsafe { AllowSetForegroundWindow(u32::MAX) };
}

/// Opens an address or a folder with the program in charge of it.
pub fn shell_open(what: &str) {
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(what).as_ptr(), null(), null(), 1) };
}

// ---- the registry, below HKEY_CURRENT_USER ----

const USER: Handle = 0x8000_0001u32 as i32 as isize as Handle;
const TEXT: u32 = 1;
const NUMBER: u32 = 4;

/// A text or a number, as text.
pub fn reg_get(place: &str, name: &str) -> Option<String> {
    let (place, name) = (wide(place), wide(name));
    let (mut kind, mut len) = (0u32, 0u32);
    let accept = 0x2 | 0x10; // texts and 32-bit numbers
    let ask = |data: *mut c_void, kind: &mut u32, len: &mut u32| unsafe { RegGetValueW(USER, place.as_ptr(), name.as_ptr(), accept, kind, data, len) };
    if ask(null_mut(), &mut kind, &mut len) != 0 {
        return None;
    }
    let mut data = vec![0u16; len as usize / 2 + 2];
    len = (data.len() * 2) as u32;
    if ask(data.as_mut_ptr().cast(), &mut kind, &mut len) != 0 {
        return None;
    }
    if kind == NUMBER {
        return Some((u32::from(data[0]) | u32::from(data[1]) << 16).to_string());
    }
    let end = data.iter().position(|c| *c == 0).unwrap_or(data.len());
    Some(std::ffi::OsString::from_wide(&data[..end]).to_string_lossy().into_owned())
}

/// Writes a value, or removes it (None).
pub fn reg_set(place: &str, name: &str, value: Option<&str>, number: bool) -> bool {
    let (place, name) = (wide(place), wide(name));
    let status = match value {
        None => unsafe { RegDeleteKeyValueW(USER, place.as_ptr(), name.as_ptr()) },
        Some(v) if number => {
            let n: u32 = v.parse().unwrap_or(0);
            unsafe { RegSetKeyValueW(USER, place.as_ptr(), name.as_ptr(), NUMBER, (&n as *const u32).cast(), 4) }
        }
        Some(v) => {
            let v = wide(v);
            unsafe { RegSetKeyValueW(USER, place.as_ptr(), name.as_ptr(), TEXT, v.as_ptr().cast(), (v.len() * 2) as u32) }
        }
    };
    status == 0 || (value.is_none() && status == 2) // 2 = was not there
}

/// Makes running programs read the proxy settings again.
pub fn proxy_changed() {
    for option in [39, 37] {
        // SETTINGS_CHANGED, REFRESH
        unsafe { InternetSetOptionW(null_mut(), option, null(), 0) };
    }
}

// ---- child processes ----

#[repr(C)]
#[derive(Default)]
struct JobLimits {
    times: [i64; 2],
    flags: u32,
    working_set: [usize; 2],
    processes: u32,
    affinity: usize,
    classes: [u32; 2],
    io: [u64; 6],
    memory: [usize; 4],
}

/// Ends `child` when this process ends, however that happens: the job is closed
/// with our last handle to it.
pub fn end_with_us(child: &Child) {
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(null(), null());
        let limits = JobLimits { flags: 0x2000, ..JobLimits::default() }; // KILL_ON_JOB_CLOSE
        SetInformationJobObject(job, 9, (&limits as *const JobLimits).cast(), std::mem::size_of::<JobLimits>() as u32);
        job as usize
    });
    unsafe { AssignProcessToJobObject(job as Handle, child.as_raw_handle() as Handle) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_values_go_both_ways() {
        let place = format!(r"Software\artery-gui-test-{}", std::process::id());
        assert_eq!(reg_get(&place, "x"), None);
        assert!(reg_set(&place, "x", Some("127.0.0.1:8080"), false));
        assert_eq!(reg_get(&place, "x").as_deref(), Some("127.0.0.1:8080"));
        assert!(reg_set(&place, "n", Some("1"), true));
        assert_eq!(reg_get(&place, "n").as_deref(), Some("1"));
        for name in ["x", "n", "was never there"] {
            assert!(reg_set(&place, name, None, false));
            assert_eq!(reg_get(&place, name), None);
        }
    }

    #[test]
    fn job_limits_have_the_layout_windows_expects() {
        assert_eq!(std::mem::size_of::<JobLimits>(), if cfg!(target_pointer_width = "64") { 144 } else { 112 });
    }

    #[test]
    fn randomness() {
        let mut a = [0u8; 16];
        random(&mut a).unwrap();
        assert_ne!(a, [0; 16]);
    }
}
