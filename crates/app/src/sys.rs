//! Small questions to Windows: monitors, windows, folders, programs.
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub all: RECT,
    /// Without the taskbar.
    pub work: RECT,
    pub scale: f32,
}
impl Monitor {
    pub fn at(x: i32, y: i32) -> Monitor {
        unsafe {
            let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            Monitor { all: i.rcMonitor, work: i.rcWork, scale: dx as f32 / 96.0 }
        }
    }
    pub fn size(&self) -> (f32, f32) {
        ((self.all.right - self.all.left) as f32, (self.all.bottom - self.all.top) as f32)
    }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// The visible frame of a window, without the invisible border around it.
pub fn frame(h: HWND) -> RECT {
    unsafe {
        let mut r = RECT::default();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
        r
    }
}
pub fn intersect(a: RECT, b: RECT) -> Option<RECT> {
    let r = RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

/// All windows one can see, front to back, except `not`.
pub fn windows(not: HWND) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all.retain(|h| *h != not && shown(*h));
    all
}
fn shown(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        // Layers that clicks go through are not what anybody points at.
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        cloaked == 0 && !ex.contains(WS_EX_TRANSPARENT)
    }
}

/// What the pointer is on: the title of the window and the name of its program.
#[derive(Clone, Debug, Default)]
pub struct Target {
    pub title: String,
    pub app: String,
    pub frame: RECT,
}
pub fn target(x: i32, y: i32, not: HWND) -> Target {
    let inside = |h: &HWND| intersect(frame(*h), RECT { left: x, top: y, right: x + 1, bottom: y + 1 }).is_some();
    let Some(h) = windows(not).into_iter().find(inside) else { return Target::default() };
    Target { title: title(h), app: program(h).unwrap_or_default(), frame: frame(h) }
}
pub fn title(h: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}
fn program(h: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        ok.ok()?;
        Some(Path::new(&String::from_utf16_lossy(&b[..n as usize])).file_stem()?.to_string_lossy().to_string())
    }
}

/// A game or a presentation has the screen for itself.
pub fn busy() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE)
}

pub fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
pub fn home() -> PathBuf {
    folder(&FOLDERID_Profile).unwrap_or_else(|| PathBuf::from("."))
}
/// A program of Windows itself. By its name alone, one of the same name next to Wiggle would come first,
/// and that may be a folder full of downloads.
pub fn system(program: &str) -> PathBuf {
    folder(&FOLDERID_System).unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32")).join(program)
}
/// Settings and actions; another place for trying things out.
pub fn base() -> PathBuf {
    std::env::var_os("WIGGLE_TRIAL").map_or_else(|| home().join(".wiggle"), PathBuf::from)
}

/// Open something with whatever program is meant for it.
pub fn open(what: &str) -> Result<()> {
    let r = unsafe { ShellExecuteW(None, None, &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        Err(Error::new(E_FAIL, format!("Windows cannot open “{what}”")))
    }
}
pub fn reveal(p: &Path) {
    unsafe {
        let id = ILCreateFromPathW(&HSTRING::from(p.as_os_str()));
        if !id.is_null() {
            let _ = SHOpenFolderAndSelectItems(id, None, 0);
            ILFree(Some(id));
        }
    }
}
/// Into the recycle bin.
pub fn recycle(files: &[PathBuf]) -> bool {
    let mut list: Vec<u16> = files.iter().flat_map(|f| f.to_string_lossy().encode_utf16().chain([0]).collect::<Vec<_>>()).collect();
    list.push(0);
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(list.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut op) == 0 && !op.fAnyOperationsAborted.as_bool() }
}

/// Where a program is: in `dir`, or on the path.
pub fn find(program: &str, dir: Option<&Path>) -> Option<PathBuf> {
    let p = Path::new(program);
    let ends: Vec<String> = if p.extension().is_some() { vec![String::new()] } else { [".exe", ".cmd", ".bat", ".com"].map(String::from).to_vec() };
    let look = |d: &Path| ends.iter().map(|e| d.join(format!("{program}{e}"))).find(|f| std::fs::symlink_metadata(f).is_ok_and(|m| !m.is_dir()));
    if p.is_absolute() {
        return look(Path::new(""));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    dir.and_then(look).or_else(|| std::env::split_paths(&path).filter(|d| d.is_absolute()).find_map(|d| look(&d)))
}

/// `2026-12-31`, `17:04`, `2026-12-31_17-04-59`
pub fn clock() -> (String, String, String) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let d = format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay);
    (d.clone(), format!("{:02}:{:02}", t.wHour, t.wMinute), format!("{d}_{:02}-{:02}-{:02}", t.wHour, t.wMinute, t.wSecond))
}
