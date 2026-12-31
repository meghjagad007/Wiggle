//! The clipboard.
use crate::shot::Shot;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::DROPFILES;

/// Holds the clipboard open.
struct Open;
impl Open {
    fn new() -> Result<Open> {
        // Another program may be busy with it for a moment.
        let mut last = Ok(());
        for _ in 0..20 {
            last = unsafe { OpenClipboard(None) };
            if last.is_ok() {
                return Ok(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        last.map(|_| Open)
    }
    fn put(&self, format: u32, data: &[u8]) -> Result<()> {
        unsafe {
            let m = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
            let p = GlobalLock(m) as *mut u8;
            if p.is_null() {
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(m);
            // From here on it belongs to the system.
            SetClipboardData(format, Some(HANDLE(m.0))).map(|_| ())
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn bytes<T>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, size_of::<T>()) }
}

pub fn text(s: &str) -> Result<()> {
    put_text(s, false)
}
/// Text that was there before. It is not new, so the clipboard history does not hear of it again.
pub fn text_again(s: &str) -> Result<()> {
    put_text(s, true)
}
/// How password managers say that a text is nobody else's business.
fn private() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) }
}
pub fn secret() -> bool {
    unsafe { IsClipboardFormatAvailable(private()) }.is_ok()
}
fn put_text(s: &str, quietly: bool) -> Result<()> {
    let c = Open::new()?;
    unsafe { EmptyClipboard()? };
    if quietly {
        c.put(private(), &[0; 4])?;
    }
    let wide: Vec<u8> = s.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    c.put(CF_UNICODETEXT.0 as u32, &wide)
}
/// As a bitmap for old programs, and as PNG for the others.
pub fn image(s: &Shot, png: &[u8]) -> Result<()> {
    let head =
        BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: s.w as i32, biHeight: s.h as i32, biPlanes: 1, biBitCount: 32, biSizeImage: s.w * s.h * 4, ..Default::default() };
    let mut dib = bytes(&head).to_vec();
    s.bgra.chunks_exact(s.w as usize * 4).rev().for_each(|r| dib.extend_from_slice(r));
    let c = Open::new()?;
    unsafe { EmptyClipboard()? };
    c.put(unsafe { RegisterClipboardFormatW(w!("PNG")) }, png)?;
    c.put(CF_DIB.0 as u32, &dib)
}
pub fn files(f: &[PathBuf]) -> Result<()> {
    let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut data = bytes(&head).to_vec();
    for p in f {
        data.extend(p.to_string_lossy().encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    }
    data.extend([0, 0]);
    let c = Open::new()?;
    unsafe { EmptyClipboard()? };
    c.put(CF_HDROP.0 as u32, &data)
}
pub fn read() -> Option<String> {
    let _c = Open::new().ok()?;
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let m = HGLOBAL(h.0);
        let p = GlobalLock(m) as *const u16;
        if p.is_null() {
            return None;
        }
        let most = GlobalSize(m) / 2;
        let all = std::slice::from_raw_parts(p, most);
        let s = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(most)]);
        let _ = GlobalUnlock(m);
        Some(s)
    }
}
pub fn number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
