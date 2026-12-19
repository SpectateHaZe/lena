//! Notification-area ("system tray") icon.
//!
//! Closing the main window hides Lena into the tray (the overflow area behind the
//! taskbar's up-arrow) while recording keeps running. Left-click the icon to bring
//! the window back; right-click for Open / Quit.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::thread;
use std::time::Duration;

const WM_APP_TRAY: u32 = 0x8000 + 1; // WM_APP + 1
const WM_APP_REMOVE: u32 = 0x8000 + 2;
const WM_DESTROY: u32 = 0x0002;
const WM_COMMAND: u32 = 0x0111;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_CONTEXTMENU: u32 = 0x007B;

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x1;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;
const NIF_INFO: u32 = 0x10;
const NIIF_INFO: u32 = 0x1;
const NIIF_NOSOUND: u32 = 0x10;

const MF_STRING: u32 = 0x0;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RIGHTBUTTON: u32 = 0x2;
const TPM_NONOTIFY: u32 = 0x80;
const TPM_RETURNCMD: u32 = 0x100;

const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;

const CMD_OPEN: usize = 1;
const CMD_QUIT: usize = 2;
const TRAY_ID: u32 = 1;

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);
static HINT_SHOWN: AtomicBool = AtomicBool::new(false);
/// Set when the user picks "Quit Lena" from the tray menu; the UI loop polls it.
pub static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

#[repr(C)]
struct NotifyIconData {
    cb_size: u32,
    hwnd: isize,
    id: u32,
    flags: u32,
    callback_message: u32,
    icon: isize,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    timeout_or_version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon_icon: isize,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
    cls_extra: i32,
    wnd_extra: i32,
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: [i32; 2],
    private: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(msg: u32, data: *mut NotifyIconData) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *const std::ffi::c_void,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SendMessageTimeoutW(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: isize,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: isize,
        rect: *const std::ffi::c_void,
    ) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
    fn GetCursorPos(pt: *mut [i32; 2]) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn GetWindowTextW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
    fn LoadImageW(hinst: isize, name: usize, kind: u32, cx: i32, cy: i32, flags: u32) -> isize;
    fn GetSystemMetrics(index: i32) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_into(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(n)) {
        *d = c;
    }
}

fn base_data(hwnd: isize) -> NotifyIconData {
    NotifyIconData {
        cb_size: std::mem::size_of::<NotifyIconData>() as u32,
        hwnd,
        id: TRAY_ID,
        flags: 0,
        callback_message: WM_APP_TRAY,
        icon: 0,
        tip: [0; 128],
        state: 0,
        state_mask: 0,
        info: [0; 256],
        timeout_or_version: 0,
        info_title: [0; 64],
        info_flags: 0,
        guid: [0; 4],
        balloon_icon: 0,
    }
}

fn add_icon(hwnd: isize) {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        // Resource 1 is the app icon linked by build.rs; 49/50 = SM_CXSMICON/SM_CYSMICON.
        let icon = LoadImageW(hinst, 1, 1, GetSystemMetrics(49), GetSystemMetrics(50), 0);
        let mut d = base_data(hwnd);
        d.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.icon = icon;
        copy_into(&mut d.tip, "Lena - recording");
        Shell_NotifyIconW(NIM_ADD, &mut d);
    }
}

/// The main GPUI window: a top-level window of this process titled "lena".
fn main_window() -> isize {
    unsafe extern "system" fn cb(hwnd: isize, out: isize) -> i32 {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != std::process::id() {
                return 1;
            }
            let mut buf = [0u16; 16];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if String::from_utf16_lossy(&buf[..n.max(0) as usize]) == "lena" {
                *(out as *mut isize) = hwnd;
                return 0;
            }
        }
        1
    }
    let mut found: isize = 0;
    unsafe {
        EnumWindows(cb, &mut found as *mut isize as isize);
    }
    found
}

pub fn hidden() -> bool {
    let hwnd = main_window();
    hwnd != 0 && unsafe { IsWindowVisible(hwnd) == 0 }
}

// A shortcut should open the running tray instance instead of silently exiting.
pub fn open_existing() {
    let name = wide("LenaTray");
    unsafe {
        let hwnd = FindWindowW(name.as_ptr(), name.as_ptr());
        if hwnd != 0 {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != 0 {
                AllowSetForegroundWindow(pid);
                PostMessageW(hwnd, WM_APP_TRAY, 0, WM_LBUTTONUP as isize);
            }
        }
    }
}

pub fn show_main() {
    let hwnd = main_window();
    if hwnd == 0 {
        return;
    }
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}

/// Hide the main window into the tray. Shows a one-time hint per session so the
/// user knows Lena is still recording.
pub fn hide_main() {
    let hwnd = main_window();
    if hwnd != 0 {
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
    let tray = TRAY_HWND.load(Ordering::SeqCst);
    if tray != 0 && !HINT_SHOWN.swap(true, Ordering::SeqCst) {
        let mut d = base_data(tray);
        d.flags = NIF_INFO;
        copy_into(&mut d.info_title, "Lena is still recording");
        copy_into(
            &mut d.info,
            "Lena is in the tray. Click the icon to open it, right-click to quit.",
        );
        d.info_flags = NIIF_INFO | NIIF_NOSOUND;
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &mut d);
        }
    }
}

/// Remove the tray icon (call before exiting so no ghost icon is left behind).
pub fn remove() {
    let tray = TRAY_HWND.load(Ordering::SeqCst);
    if tray != 0 {
        let mut result = 0usize;
        unsafe {
            // SMTO_ABORTIFHUNG = 2
            SendMessageTimeoutW(tray, WM_APP_REMOVE, 0, 0, 2, 500, &mut result);
        }
    }
}

fn show_menu(hwnd: isize) {
    unsafe {
        let menu = CreatePopupMenu();
        let open = wide("Open Lena");
        let quit = wide("Quit Lena (stops recording)");
        AppendMenuW(menu, MF_STRING, CMD_OPEN, open.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_QUIT, quit.as_ptr());
        let mut pt = [0i32; 2];
        GetCursorPos(&mut pt);
        // Required so the menu closes when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt[0],
            pt[1],
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, 0, 0, 0);
        DestroyMenu(menu);
        match cmd as usize {
            CMD_OPEN => show_main(),
            CMD_QUIT => QUIT_REQUESTED.store(true, Ordering::SeqCst),
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_APP_TRAY => {
            match (lparam & 0xffff) as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_main(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_APP_REMOVE => {
            let mut d = base_data(hwnd);
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &mut d);
            }
            TRAY_HWND.store(0, Ordering::SeqCst);
            0
        }
        WM_COMMAND | WM_DESTROY => 0,
        m if m != 0 && m as isize == TASKBAR_CREATED.load(Ordering::SeqCst) => {
            // Explorer restarted: put the icon back.
            if TRAY_HWND.load(Ordering::SeqCst) != 0 {
                add_icon(hwnd);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Create the tray icon on its own thread. If `start_hidden`, the main window is
/// hidden into the tray as soon as it appears (used for `--background` autostart).
pub fn start(start_hidden: bool) {
    thread::spawn(|| unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("LenaTray");
        let wc = WndClassW {
            style: 0,
            wnd_proc,
            cls_extra: 0,
            wnd_extra: 0,
            instance: hinst,
            icon: 0,
            cursor: 0,
            background: 0,
            menu_name: std::ptr::null(),
            class_name: class.as_ptr(),
        };
        RegisterClassW(&wc);
        let title = wide("LenaTray");
        // A plain hidden top-level window (not message-only) so it also receives
        // the TaskbarCreated broadcast when Explorer restarts.
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            hinst,
            std::ptr::null(),
        );
        if hwnd == 0 {
            return;
        }
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) as isize,
            Ordering::SeqCst,
        );
        TRAY_HWND.store(hwnd, Ordering::SeqCst);
        add_icon(hwnd);
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    if start_hidden {
        thread::spawn(|| {
            for _ in 0..50 {
                let hwnd = main_window();
                if hwnd != 0 && unsafe { IsWindowVisible(hwnd) } != 0 {
                    unsafe {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
    }
}
