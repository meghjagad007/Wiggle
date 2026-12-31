//! Putting Wiggle where programs live, and taking it away again.
use crate::sys;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Wiggle");

pub fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
fn place() -> PathBuf {
    sys::folder(&FOLDERID_LocalAppData).unwrap_or_default().join(r"Programs\Wiggle\wiggle.exe")
}
fn shortcut() -> PathBuf {
    sys::folder(&FOLDERID_Programs).unwrap_or_default().join("Wiggle.lnk")
}

pub fn starts() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}
pub fn start_with_windows(on: bool) -> Result<()> {
    set(on, &exe())
}
fn set(on: bool, exe: &std::path::Path) -> Result<()> {
    unsafe {
        if on {
            let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2).ok()
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) {
                ERROR_FILE_NOT_FOUND => Ok(()),
                e => e.ok(),
            }
        }
    }
}

pub fn install() -> std::result::Result<String, String> {
    let (from, to) = (exe(), place());
    let bad = |e: std::io::Error| format!("{}: {e}", to.display());
    if from != to {
        std::fs::create_dir_all(to.parent().unwrap()).map_err(bad)?;
        // The old one may need a moment to end.
        let mut last = Ok(0);
        for _ in 0..30 {
            last = std::fs::copy(&from, &to);
            if last.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        last.map_err(bad)?;
    }
    let link = || -> Result<()> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(to.as_os_str()))?;
            l.SetDescription(w!("Wiggle the mouse, and your own actions appear around it"))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut().as_os_str()), true)
        }
    };
    link().and_then(|_| set(true, &to)).map_err(|e| e.message())?;
    std::process::Command::new(&to).spawn().map_err(|e| e.to_string())?;
    Ok(format!("Wiggle is in {} and starts with Windows.", to.display()))
}
/// Actions, settings and pictures stay.
pub fn uninstall() -> std::result::Result<String, String> {
    set(false, &exe()).map_err(|e| e.message())?;
    let _ = std::fs::remove_file(shortcut());
    let to = place();
    if exe() == to {
        return Ok(format!("Wiggle no longer starts with Windows. Delete {} to finish.", to.display()));
    }
    std::thread::sleep(std::time::Duration::from_millis(600));
    if to.exists() {
        std::fs::remove_file(&to).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir(to.parent().unwrap());
    }
    Ok("Wiggle is gone. Your actions are still in .wiggle, and your pictures where they were.".into())
}
