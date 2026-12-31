//! What is written in a picture, and what is under the pointer.
use crate::shot::Shot;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;

/// The text in a picture, line by line. Reading happens on this computer.
pub fn text(s: &Shot) -> Result<String> {
    // Small print is read better when it is larger.
    let most = OcrEngine::MaxImageDimension().unwrap_or(2600);
    let k = if s.w.max(s.h) * 2 <= most && s.h < 900 { 2 } else { 1 };
    let (w, h) = (s.w * k, s.h * k);
    let grown: Vec<u8>;
    let px = if k == 1 {
        &s.bgra
    } else {
        grown = (0..h).flat_map(|y| (0..w).flat_map(move |x| ((y / 2 * s.w + x / 2) * 4..(y / 2 * s.w + x / 2) * 4 + 4).map(|i| s.bgra[i as usize]))).collect();
        &grown
    };
    let d = DataWriter::new()?;
    d.WriteBytes(px)?;
    let b = SoftwareBitmap::CreateCopyFromBuffer(&d.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
    let r = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&b)?.join()?;
    let lines: Vec<String> = r.Lines()?.into_iter().filter_map(|l| Some(l.Text().ok()?.to_string())).collect();
    Ok(lines.join("\n"))
}

/// What an element of another program calls itself.
#[derive(Default, Debug, Clone)]
pub struct Element {
    pub kind: String,
    pub name: String,
    pub value: String,
}
/// Asks the program there, which may take its time: not for the window's thread.
pub fn element(x: i32, y: i32) -> Option<Element> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut e = ui.ElementFromPoint(POINT { x, y }).ok()?;
        // Browsers only begin to describe their pages once somebody asks.
        if e.CurrentControlType().is_ok_and(|t| t == UIA_WindowControlTypeId || t == UIA_PaneControlTypeId || t == UIA_DocumentControlTypeId) {
            std::thread::sleep(std::time::Duration::from_millis(300));
            e = ui.ElementFromPoint(POINT { x, y }).unwrap_or(e);
        }
        let short = |s: BSTR| s.to_string().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect::<String>();
        // Passwords stay where they are.
        let secret = e.CurrentIsPassword().is_ok_and(|p| p.as_bool());
        let whole = e.CurrentControlType().is_ok_and(|t| t == UIA_WindowControlTypeId);
        let value = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|v| v.CurrentValue()).map(short).unwrap_or_default();
        Some(Element {
            kind: e.CurrentLocalizedControlType().map(short).unwrap_or_default(),
            name: e.CurrentName().map(short).unwrap_or_default(),
            value: if secret || whole { String::new() } else { value },
        })
    }
}

/// Everything an agent needs to know what “this” is.
pub fn describe(t: &crate::sys::Target, e: Option<&Element>, at: (i32, i32), file: &str) -> String {
    let mut out = vec!["I am pointing at this on my screen:".to_string()];
    if !t.app.is_empty() {
        out.push(format!("- Program: {}{}", t.app, if t.title.is_empty() { String::new() } else { format!(", window “{}”", t.title) }));
    }
    if let Some(e) = e.filter(|e| (!e.name.is_empty() || !e.value.is_empty()) && e.name != t.title) {
        out.push(format!("- Under the pointer: {} “{}”", if e.kind.is_empty() { "element" } else { &e.kind }, if e.name.is_empty() { &e.value } else { &e.name }));
        if !e.value.is_empty() && e.value != e.name && !e.name.is_empty() {
            out.push(format!("- Its value: {}", e.value));
        }
    }
    out.push(format!("- Place: {}, {} on the screen", at.0, at.1));
    out.push(format!("- Screenshot, with a blue ring around the place: {file}"));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_only_what_is_known() {
        let t = crate::sys::Target { app: "chrome".into(), title: "Docs".into(), ..Default::default() };
        let e = Element { kind: "button".into(), name: "Save".into(), value: String::new() };
        let d = describe(&t, Some(&e), (3, 4), "a.png");
        assert!(d.contains("chrome, window “Docs”") && d.contains("button “Save”") && d.ends_with("a.png") && !d.contains("value"));
        assert_eq!(describe(&Default::default(), None, (0, 0), "a.png").lines().count(), 3);
    }
}
