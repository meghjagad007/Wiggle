//! Pictures of the screen: taking, keeping, reading them again.
use crate::sys;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{FOLDERID_Pictures, SHCreateMemStream};

/// Part of the screen, and where on it.
#[derive(Clone)]
pub struct Shot {
    pub at: RECT,
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl Shot {
    pub fn take(r: RECT) -> Result<Shot> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let out = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bmp| {
                let old = SelectObject(dc, bmp.into());
                let done = BitBlt(dc, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY | CAPTUREBLT);
                let _ = GdiFlush();
                let mut bgra = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
                bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
                SelectObject(dc, old);
                let _ = DeleteObject(bmp.into());
                done.map(|_| Shot { at: r, w: w as u32, h: h as u32, bgra })
            });
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            out
        }
    }
    /// A part, in places on the screen.
    pub fn crop(&self, r: RECT) -> Option<Shot> {
        let r = sys::intersect(self.at, r)?;
        let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        let (x, y) = ((r.left - self.at.left) as usize, (r.top - self.at.top) as usize);
        let row = self.w as usize * 4;
        let bgra = (y..y + h).flat_map(|l| &self.bgra[l * row + x * 4..l * row + (x + w) * 4]).copied().collect();
        Some(Shot { at: r, w: w as u32, h: h as u32, bgra })
    }
    pub fn png(&self) -> Result<Vec<u8>> {
        encode(self.w, self.h, &self.bgra)
    }
    pub fn small(&self, max: u32) -> Result<Picture> {
        unsafe {
            let wic = wic()?;
            let b = wic.CreateBitmapFromMemory(self.w, self.h, &GUID_WICPixelFormat32bppPBGRA, self.w * 4, &self.bgra)?;
            pixels(&wic, &b.cast()?, max)
        }
    }
}

/// An image in memory, premultiplied BGRA.
#[derive(Clone)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
fn pixels(wic: &IWICImagingFactory, src: &IWICBitmapSource, max: u32) -> Result<Picture> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        let k = (max as f32 / w.max(h).max(1) as f32).min(1.0);
        let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(src, tw, th, WICBitmapInterpolationModeFant)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut bgra = vec![0u8; (tw * th * 4) as usize];
        conv.CopyPixels(std::ptr::null(), tw * 4, &mut bgra)?;
        Ok(Picture { w: tw, h: th, bgra })
    }
}
/// Read an image file, no larger than `max` on its longer side.
pub fn read(file: &Path, max: u32) -> Result<Picture> {
    unsafe {
        let wic = wic()?;
        let d = wic.CreateDecoderFromFilename(&HSTRING::from(file.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        pixels(&wic, &d.GetFrame(0)?.cast()?, max)
    }
}
pub fn encode(w: u32, h: u32, bgra: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let wic = wic()?;
        let to = SHCreateMemStream(None).ok_or(E_OUTOFMEMORY)?;
        let e = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&to, WICBitmapEncoderNoCache)?;
        let mut f = None;
        e.CreateNewFrame(&mut f, std::ptr::null_mut())?;
        let f = f.ok_or(E_FAIL)?;
        f.Initialize(None)?;
        f.SetSize(w, h)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        f.SetPixelFormat(&mut format)?;
        f.WritePixels(h, w * 4, bgra)?;
        f.Commit()?;
        e.Commit()?;
        let mut st = STATSTG::default();
        to.Stat(&mut st, STATFLAG_NONAME)?;
        let mut out = vec![0u8; st.cbSize as usize];
        to.Seek(0, STREAM_SEEK_SET, None)?;
        to.Read(out.as_mut_ptr() as _, out.len() as u32, None).ok()?;
        Ok(out)
    }
}

/// Where pictures are kept.
pub fn dir(chosen: &str) -> PathBuf {
    if chosen.is_empty() {
        std::env::var_os("WIGGLE_TRIAL").map(|h| PathBuf::from(h).join("captures")).unwrap_or_else(|| sys::folder(&FOLDERID_Pictures).unwrap_or_else(sys::home).join("Wiggle"))
    } else {
        PathBuf::from(chosen)
    }
}
/// A name nobody has yet, after the time.
pub fn place(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let name = sys::clock().2;
    Ok((1..).map(|n| dir.join(if n == 1 { format!("{name}.png") } else { format!("{name}-{n}.png") })).find(|p| !p.exists()).unwrap())
}
/// The newest first.
pub fn recent(dir: &Path, most: usize) -> Vec<PathBuf> {
    let mut all: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().take(most).map(|a| a.1).collect()
}
/// `just now`, `12 min ago`, `yesterday`
pub fn age(file: &Path) -> String {
    let secs = std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(0, |d| d.as_secs());
    match secs {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86400 => format!("{} h ago", secs / 3600),
        86400..172800 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crops_where_it_is_on_the_screen() {
        // 3×2 pixels at (10, 20); the first byte of every pixel is its number.
        let s = Shot { at: RECT { left: 10, top: 20, right: 13, bottom: 22 }, w: 3, h: 2, bgra: (0..6).flat_map(|n| [n, 0, 0, 255]).collect() };
        let c = s.crop(RECT { left: 11, top: 21, right: 50, bottom: 50 }).unwrap();
        assert_eq!((c.w, c.h, c.bgra[0], c.bgra[4], c.at.left), (2, 1, 4, 5, 11));
        assert!(s.crop(RECT { left: 0, top: 0, right: 5, bottom: 5 }).is_none());
    }
}
