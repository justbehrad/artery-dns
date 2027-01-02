//! The icon next to the clock. It is how people find Artery again after closing
//! the window, and how they see that the tunnel still runs.

use crate::app::App;
use crate::engine::Order;
use crate::win::{wide, Handle};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{Arc, OnceLock};

#[repr(C)]
struct WindowClass {
    style: u32,
    proc: extern "system" fn(Handle, u32, usize, isize) -> isize,
    extra: [i32; 2],
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    brush: Handle,
    menu: *const u16,
    name: *const u16,
}

#[repr(C)]
struct Message {
    window: Handle,
    message: u32,
    w: usize,
    l: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

#[repr(C)]
struct IconData {
    size: u32,
    window: Handle,
    id: u32,
    flags: u32,
    message: u32,
    icon: Handle,
    tip: [u16; 128],
    state: [u32; 2],
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon: Handle,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, instance: Handle, param: *const c_void) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(message: *mut Message, window: Handle, min: u32, max: u32) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn SetTimer(window: Handle, id: usize, ms: u32, proc: *const c_void) -> usize;
    fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn SetMenuDefaultItem(menu: Handle, item: u32, by_position: u32) -> i32;
    fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, reserved: i32, window: Handle, rect: *const c_void) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn GetCursorPos(point: *mut [i32; 2]) -> i32;
    fn SetForegroundWindow(window: Handle) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(what: u32, data: *const IconData) -> i32;
}

const ADD: u32 = 0;
const CHANGE: u32 = 1;
const REMOVE: u32 = 2;
const CLICKED: u32 = 0x8001;

static APP: OnceLock<Arc<App>> = OnceLock::new();
static TASKBAR_RESTARTED: OnceLock<u32> = OnceLock::new();

pub fn show(app: Arc<App>) {
    let _ = APP.set(app);
    std::thread::spawn(|| unsafe {
        let instance = GetModuleHandleW(null());
        let name = wide("ArteryTray");
        let class = WindowClass { style: 0, proc: on_message, extra: [0; 2], instance, icon: null_mut(), cursor: null_mut(), brush: null_mut(), menu: null(), name: name.as_ptr() };
        RegisterClassW(&class);
        let _ = TASKBAR_RESTARTED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        // A hidden top-level window: only those hear that the session ends.
        let window = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
        put(ADD, window);
        SetTimer(window, 1, 2000, null());
        let mut message: Message = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    });
}

/// Adds, changes or removes the icon.
unsafe fn put(what: u32, window: Handle) {
    let mut data: IconData = std::mem::zeroed();
    data.size = std::mem::size_of::<IconData>() as u32;
    data.window = window;
    data.id = 1;
    data.flags = 1 | 2 | 4; // message, icon, tip
    data.message = CLICKED;
    data.icon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
    if data.icon.is_null() {
        data.icon = LoadIconW(null_mut(), 32512 as *const u16);
    }
    let text = APP.get().map_or(String::new(), |a| a.summary());
    for (to, from) in data.tip[..127].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
    Shell_NotifyIconW(what, &data);
}

extern "system" fn on_message(window: Handle, message: u32, w: usize, l: isize) -> isize {
    let Some(app) = APP.get() else { return unsafe { DefWindowProcW(window, message, w, l) } };
    match message {
        CLICKED if l == 0x202 => app.open_window(), // left button up
        CLICKED if l == 0x205 => unsafe { menu(window, app) },
        0x113 => unsafe { put(CHANGE, window) }, // the timer
        // The session ends and we end with it: first put the proxy back.
        0x16 if w != 0 => {
            unsafe { put(REMOVE, window) };
            app.quit_now();
        }
        m if TASKBAR_RESTARTED.get() == Some(&m) => unsafe { put(ADD, window) },
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    0
}

unsafe fn menu(window: Handle, app: &App) {
    let menu = CreatePopupMenu();
    let busy = app.engine.is_busy();
    let [open, connect, disconnect, quit] = app.menu_words();
    AppendMenuW(menu, 0, 1, wide(open).as_ptr());
    AppendMenuW(menu, 0, 2, wide(if busy { disconnect } else { connect }).as_ptr());
    AppendMenuW(menu, 0x800, 0, null());
    AppendMenuW(menu, 0, 3, wide(quit).as_ptr());
    SetMenuDefaultItem(menu, 1, 0);
    let mut at = [0; 2];
    GetCursorPos(&mut at);
    SetForegroundWindow(window); // or the menu stays when one clicks elsewhere
    let chosen = TrackPopupMenu(menu, 0x100 | 0x2, at[0], at[1], 0, window, null());
    DestroyMenu(menu);
    match chosen {
        1 => app.open_window(),
        2 if busy => app.engine.order(Order::Disconnect),
        2 => app.connect_active(),
        3 => {
            put(REMOVE, window);
            app.engine.order(Order::Quit);
        }
        _ => (),
    }
}
