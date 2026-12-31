//! Names of keys, for shortcuts such as `ctrl+shift+t`.

pub const CTRL: u16 = 0x11;
pub const SHIFT: u16 = 0x10;
pub const ALT: u16 = 0x12;
pub const WIN: u16 = 0x5B;

/// Virtual key codes that are pressed together, modifiers first.
pub type Chord = Vec<u16>;

pub fn parse(text: &str) -> Result<Vec<Chord>, String> {
    let chords: Vec<Chord> = text.split_whitespace().map(chord).collect::<Result<_, _>>()?;
    if chords.is_empty() {
        return Err("no keys given".into());
    }
    Ok(chords)
}

fn chord(text: &str) -> Result<Chord, String> {
    text.split('+').map(|k| code(k).ok_or_else(|| format!("no key is called “{k}”"))).collect()
}

fn code(name: &str) -> Option<u16> {
    let n = name.to_lowercase();
    let mut letters = n.chars();
    if let (Some(c), None) = (letters.next(), letters.next()) {
        let marks = [(';', 0xBA), ('=', 0xBB), (',', 0xBC), ('-', 0xBD), ('.', 0xBE), ('/', 0xBF), ('`', 0xC0), ('[', 0xDB), ('\\', 0xDC), (']', 0xDD), ('\'', 0xDE)];
        return if c.is_ascii_alphanumeric() { Some(c.to_ascii_uppercase() as u16) } else { marks.iter().find(|m| m.0 == c).map(|m| m.1) };
    }
    if let Some(f) = n.strip_prefix('f').and_then(|f| f.parse::<u16>().ok()) {
        return (1..=24).contains(&f).then_some(0x6F + f);
    }
    Some(match n.as_str() {
        "ctrl" | "control" => CTRL,
        "shift" => SHIFT,
        "alt" => ALT,
        "win" => WIN,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "plus" => 0xBB,
        "printscreen" => 0x2C,
        "play" => 0xB3,
        "next" => 0xB0,
        "previous" => 0xB1,
        "mute" => 0xAD,
        "volumeup" => 0xAF,
        "volumedown" => 0xAE,
        _ => return None,
    })
}

/// How a key is written; None for modifiers and keys without a name here.
pub fn name(vk: u16) -> Option<String> {
    const NAMED: [&str; 27] = [
        "enter",
        "tab",
        "esc",
        "space",
        "backspace",
        "delete",
        "insert",
        "home",
        "end",
        "pageup",
        "pagedown",
        "left",
        "up",
        "right",
        "down",
        "printscreen",
        ";",
        "=",
        ",",
        "-",
        ".",
        "/",
        "`",
        "[",
        "\\",
        "]",
        "'",
    ];
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some((vk as u8 as char).to_ascii_lowercase().to_string()),
        0x70..=0x87 => Some(format!("f{}", vk - 0x6F)),
        _ => NAMED.iter().find(|n| code(n) == Some(vk)).map(|n| n.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_shortcuts() {
        assert_eq!(parse("ctrl+shift+T").unwrap(), [vec![CTRL, SHIFT, 0x54]]);
        assert_eq!(parse("Win+F4 enter").unwrap(), [vec![WIN, 0x73], vec![0x0D]]);
        assert_eq!(parse("ctrl+/").unwrap(), [vec![CTRL, 0xBF]]);
        for k in ["t", "7", "f13", "space", "[", "'"] {
            assert_eq!(name(parse(k).unwrap()[0][0]).as_deref(), Some(k));
        }
        assert_eq!(name(CTRL), None);
        for bad in ["", "ctrl+", "f25", "ctrl+foo"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
