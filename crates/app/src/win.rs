//! The window, which is hidden most of the time, and everything Windows sends to it.
use crate::app::{After, App};
use crate::sys;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use wiggle_core::keys;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TICK: usize = 1;
const WAKE: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const OPEN: i32 = 1;
const ESCAPE: i32 = 2;
const ENTER: i32 = 3;
const DIGIT: i32 = 10;
/// The panel is open, and may have the keyboard.
pub static PANEL: AtomicBool = AtomicBool::new(false);
static SENSED: AtomicU32 = AtomicU32::new(0);

/// One for trying things out does not talk to the one that is in use.
fn class() -> HSTRING {
    HSTRING::from(if std::env::var_os("WIGGLE_TRIAL").is_some() { "WiggleTrial" } else { "Wiggle" })
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}
/// Do something, and then what has to wait until it is done.
fn then(h: HWND, f: impl FnOnce(&mut App)) {
    let after = with(|a| {
        f(a);
        std::mem::take(&mut a.after)
    });
    for a in after.unwrap_or_default() {
        match a {
            After::Drag(files) => _ = drag(h, &files),
            After::Front => unsafe { _ = SetForegroundWindow(h) },
            After::Quit => unsafe { _ = DestroyWindow(h) },
        }
    }
}

pub fn wake(h: isize) {
    let _ = unsafe { PostMessageW(Some(HWND(h as _)), WAKE, WPARAM(0), LPARAM(0)) };
}
pub fn timer(h: HWND, after: Option<Duration>) {
    unsafe {
        match after {
            Some(d) => _ = SetTimer(Some(h), TICK, (d.as_millis() as u32).max(1), None),
            None => _ = KillTimer(Some(h), TICK),
        }
    }
}
/// The ring never takes the keyboard from the program below it, so its keys are borrowed while it is open.
pub fn steal(h: HWND, on: bool) {
    unsafe {
        let all = [(ESCAPE, VK_ESCAPE.0), (ENTER, VK_RETURN.0)].into_iter().chain((0..9).map(|i| (DIGIT + i, b'1' as u16 + i as u16)));
        for (id, vk) in all {
            let _ = if on { RegisterHotKey(Some(h), id, MOD_NOREPEAT, vk as u32) } else { UnregisterHotKey(Some(h), id) };
        }
    }
}
/// Returns false when the keys belong to somebody else.
pub fn shortcut(h: HWND, text: &str) -> bool {
    unsafe {
        let _ = UnregisterHotKey(Some(h), OPEN);
        let Some(chord) = keys::parse(text).ok().and_then(|k| k.into_iter().next()) else { return true };
        let (mut mods, mut key) = (MOD_NOREPEAT, 0);
        for k in chord {
            match k {
                keys::CTRL => mods |= MOD_CONTROL,
                keys::SHIFT => mods |= MOD_SHIFT,
                keys::ALT => mods |= MOD_ALT,
                keys::WIN => mods |= MOD_WIN,
                k => key = k,
            }
        }
        RegisterHotKey(Some(h), OPEN, mods, key as u32).is_ok()
    }
}

/// Let the user drag files into another program. Returns when they are dropped.
fn drag(h: HWND, files: &[PathBuf]) -> Result<()> {
    unsafe {
        let ids: Vec<*mut Common::ITEMIDLIST> = files.iter().map(|f| ILCreateFromPathW(&HSTRING::from(f.as_os_str()))).filter(|i| !i.is_null()).collect();
        let list: Vec<*const Common::ITEMIDLIST> = ids.iter().map(|i| *i as _).collect();
        let done = SHCreateShellItemArrayFromIDLists(&list)
            .and_then(|a| a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
            .and_then(|d| SHDoDragDrop(Some(h), &d, None, DROPEFFECT_COPY | DROPEFFECT_LINK));
        ids.iter().for_each(|i| CoTaskMemFree(Some(*i as _)));
        done.map(|_| ())
    }
}

fn tray(h: HWND, add: bool) {
    unsafe {
        let icon = LoadIconW(GetModuleHandleW(None).ok().map(Into::into), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default();
        let mut d =
            NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: TRAY, hIcon: icon, ..Default::default() };
        for (to, c) in d.szTip.iter_mut().zip("Wiggle".encode_utf16()) {
            *to = c;
        }
        let _ = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &d);
    }
}
fn menu(h: HWND) {
    let paused = with(|a| a.paused).unwrap_or(false);
    let all = [("open", "Open the ring"), ("gallery", "Gallery"), ("settings", "Customise"), ("", ""), ("pause", "Pause"), ("quit", "Quit")];
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        for (i, (id, text)) in all.iter().enumerate() {
            let flags = if id.is_empty() { MF_SEPARATOR } else { MF_STRING } | if *id == "pause" && paused { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(m, flags, i + 1, &HSTRING::from(*text));
        }
        let (x, y) = sys::cursor();
        // Without this the menu stays when one clicks elsewhere.
        let _ = SetForegroundWindow(h);
        let got = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, x, y, None, h, None);
        let _ = DestroyMenu(m);
        if let Some((id, _)) = (got.0 as usize).checked_sub(1).and_then(|i| all.get(i)) {
            then(h, |a| a.command(id));
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_INPUT => {
                // Some mice report 8000 times a second; a hand does not move that fast.
                let now = GetMessageTime() as u32;
                if now.wrapping_sub(SENSED.load(Ordering::Relaxed)) >= 4 {
                    SENSED.store(now, Ordering::Relaxed);
                    then(h, |a| a.sensed(now as u64));
                }
            }
            WM_MOUSEACTIVATE => return LRESULT(if PANEL.load(Ordering::Relaxed) { MA_ACTIVATE } else { MA_NOACTIVATE } as isize),
            WM_MOUSEMOVE => {
                then(h, |a| a.moved());
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                then(h, |a| a.press());
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                then(h, |a| a.release());
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                then(h, |a| a.escape());
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                then(h, |a| a.wheel((w.0 >> 16) as i16 as f32 / 120.0));
                return LRESULT(0);
            }
            WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => {
                SetCursor(with(|a| a.sign()).flatten());
                return LRESULT(1);
            }
            WM_HOTKEY => {
                match w.0 as i32 {
                    OPEN => then(h, |a| a.open(None)),
                    ESCAPE => then(h, |a| a.escape()),
                    ENTER => then(h, |a| a.enter()),
                    d => then(h, |a| a.digit((d - DIGIT) as usize)),
                }
                return LRESULT(0);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                then(h, |a| a.key(w.0 as u16));
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_CHAR => {
                then(h, |a| a.typed(w.0 as u16));
                return LRESULT(0);
            }
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => then(h, |a| a.lost()),
            WM_TIMER if w.0 == TICK => {
                let mut next = None;
                then(h, |a| next = a.tick());
                timer(h, next);
                return LRESULT(0);
            }
            WAKE => {
                then(h, |a| a.news());
                return LRESULT(0);
            }
            TRAY => {
                match l.0 as u32 {
                    WM_LBUTTONUP => then(h, |a| a.command("settings")),
                    WM_RBUTTONUP => menu(h),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_COPYDATA => {
                let d = &*(l.0 as *const COPYDATASTRUCT);
                if !d.lpData.is_null() && d.cbData < 1000 {
                    let c = String::from_utf8_lossy(std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize)).to_string();
                    then(h, |a| a.command(&c));
                }
                return LRESULT(1);
            }
            WM_DISPLAYCHANGE => then(h, |a| a.display()),
            WM_ERASEBKGND => return LRESULT(1),
            WM_CLOSE => {
                then(h, |a| a.escape());
                return LRESULT(0);
            }
            WM_DESTROY => {
                tray(h, false);
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ if m == RegisterWindowMessageW(w!("TaskbarCreated")) => tray(h, true),
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// Tell the one that is running. Returns false when there is none.
pub fn tell(command: &str) -> bool {
    unsafe {
        let Ok(h) = FindWindowW(&class(), None) else { return false };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        // It may take the keyboard, because we could.
        let _ = AllowSetForegroundWindow(pid);
        let d = COPYDATASTRUCT { dwData: 1, cbData: command.len() as u32, lpData: command.as_ptr() as _ };
        SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 3000, None);
        true
    }
}

pub fn run() -> std::result::Result<(), String> {
    start().map_err(|e| e.message())
}
fn start() -> Result<()> {
    unsafe {
        smooth_compose::gfx::prepare();
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        OleInitialize(None)?;
        let hi = GetModuleHandleW(None)?;
        let name = class();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hi.into(),
            lpszClassName: PCWSTR(name.as_ptr()),
            hIcon: LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, &name, w!("Wiggle"), WS_POPUP, 0, 0, 10, 10, None, None, Some(hi.into()), None)?;
        let set = |a: DWMWINDOWATTRIBUTE, v: u32| _ = DwmSetWindowAttribute(h, a, &v as *const _ as _, 4);
        set(DWMWA_USE_HOSTBACKDROPBRUSH, 1);
        set(DWMWA_TRANSITIONS_FORCEDISABLED, 1);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32);
        set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);

        match App::new(h) {
            Ok(a) => APP.set(Some(a)),
            Err(e) => return Err(Error::new(E_FAIL, e)),
        }
        RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32)?;
        tray(h, true);

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        APP.set(None);
        Ok(())
    }
}
pub fn failed(e: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(e), w!("Wiggle"), MB_ICONERROR) };
}
