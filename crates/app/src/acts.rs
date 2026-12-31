//! Doing what an action says.
use crate::{clip, sys};
use std::io::Write as _;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wiggle_core::{keys, Action, Facts, Output};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const NO_WINDOW: u32 = 0x0800_0000;

/// Runs away from the window's thread. What comes back is shown for a moment.
pub fn run(a: &Action, f: &Facts) -> Result<Option<String>, String> {
    let said = |e: windows::core::Error| e.message();
    if let Some(o) = &a.open {
        sys::open(&f.fill(o)).map_err(said)?;
    } else if let Some(r) = &a.run {
        program(a, &r.iter().map(|p| f.fill(p)).collect::<Vec<_>>(), f)?;
    } else if let Some(s) = &a.script {
        return script(a, s, f);
    } else if let Some(k) = &a.keys {
        press(&keys::parse(k)?);
    } else if let Some(c) = &a.copy {
        clip::text(&f.fill(c)).map_err(said)?;
        return Ok(Some("Copied".into()));
    } else if let Some(p) = &a.paste {
        clip::text(&f.fill(p)).map_err(said)?;
        press(&[vec![keys::CTRL, b'V' as u16]]);
    }
    Ok(None)
}

/// A plugin has a folder of its own and works in it.
fn folder(a: &Action) -> Option<&Path> {
    a.file.as_deref().filter(|f| f.ends_with("action.toml")).and_then(Path::parent)
}
fn prepare(c: &mut Command, a: &Action, f: &Facts) {
    c.current_dir(folder(a).map(Path::to_path_buf).unwrap_or_else(sys::home));
    for (name, v) in &f.values {
        // A zero would end it, and there is not room for a novel.
        c.env(format!("WIGGLE_{}", name.to_uppercase()), v.chars().filter(|c| *c != '\0').take(8000).collect::<String>());
    }
}

fn program(a: &Action, parts: &[String], f: &Facts) -> Result<(), String> {
    let (name, args) = parts.split_first().ok_or("no program")?;
    let exe = sys::find(name, folder(a)).ok_or_else(|| format!("“{name}” was not found"))?;
    let mut c = Command::new(exe);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    prepare(&mut c, a, f);
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn script(a: &Action, text: &str, f: &Facts) -> Result<Option<String>, String> {
    let full = format!("$ProgressPreference='SilentlyContinue'\n[Console]::OutputEncoding=[Text.Encoding]::UTF8\n{text}");
    let coded = crate::mcp::base64(&full.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
    let mut c = Command::new(sys::system(r"WindowsPowerShell\v1.0\powershell.exe"));
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &coded]).stdin(Stdio::null()).creation_flags(NO_WINDOW);
    prepare(&mut c, a, f);
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("the script ended with {}", out.status.code().unwrap_or(-1)));
    }
    let printed = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(match a.output {
        Output::Ignore => None,
        Output::Show => Some(printed).filter(|p| !p.is_empty()),
        Output::Copy => {
            clip::text(&printed).map_err(|e| e.message())?;
            Some("Copied".into())
        }
    })
}

pub fn press(chords: &[keys::Chord]) {
    let key = |vk: u16, up: bool| {
        // Arrows and their neighbours exist twice; these are the ones that are not on the number pad.
        let far = matches!(vk, 0x21..=0x28 | 0x2C..=0x2E | 0x5B | 0xAD..=0xB3);
        let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) } | if far { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: flags, ..Default::default() } } }
    };
    for c in chords {
        let all: Vec<INPUT> = c.iter().map(|k| key(*k, false)).chain(c.iter().rev().map(|k| key(*k, true))).collect();
        unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// The marked text of the program in front. Ctrl+Insert copies like Ctrl+C, but does not stop what is
/// running in a terminal. The clipboard gets its text back, unless a password manager put it there:
/// its owner wants to clear it soon, and would not find it again.
pub fn selection() -> String {
    let (old, before) = (if clip::secret() { None } else { clip::read() }, clip::number());
    press(&[vec![keys::CTRL, 0x2D]]);
    let end = Instant::now() + Duration::from_millis(350);
    while clip::number() == before {
        if Instant::now() > end {
            return String::new();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(20));
    let got = clip::read().unwrap_or_default();
    if let Some(o) = old {
        let _ = clip::text_again(&o);
    }
    got.trim().to_string()
}

pub fn write(file: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::File::create(file)?.write_all(data)
}
