//! A line of text that can be typed in.
use wiggle_core::keys;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Debug, Default)]
pub struct Field {
    letters: Vec<char>,
    pub caret: usize,
    /// All of it is marked, and the next letter replaces it.
    pub all: bool,
}

impl Field {
    pub fn new(text: &str) -> Field {
        let letters: Vec<char> = text.chars().collect();
        Field { caret: letters.len(), letters, all: false }
    }
    pub fn text(&self) -> String {
        self.letters.iter().collect()
    }
    /// What is left of the caret.
    pub fn before(&self) -> String {
        self.letters[..self.caret].iter().collect()
    }
    fn clear_marked(&mut self) -> bool {
        let was = std::mem::take(&mut self.all);
        if was {
            self.letters.clear();
            self.caret = 0;
        }
        was
    }
    pub fn insert(&mut self, text: &str) {
        self.clear_marked();
        // One line is one line.
        for c in text.trim_end_matches(['\r', '\n']).chars().map(|c| if c.is_control() { ' ' } else { c }) {
            self.letters.insert(self.caret, c);
            self.caret += 1;
        }
    }
    pub fn place(&mut self, at: usize) {
        self.all = false;
        self.caret = at.min(self.letters.len());
    }
    /// The start of the word to the left, or the end of the one to the right.
    fn word(&self, back: bool) -> usize {
        let mut i = self.caret;
        let step = |i: usize| if back { i.checked_sub(1) } else { (i < self.letters.len()).then_some(i + 1) };
        let letter = |i: usize| self.letters[if back { i - 1 } else { i }].is_alphanumeric();
        while step(i).is_some() && !letter(i) {
            i = step(i).unwrap();
        }
        while step(i).is_some() && letter(i) {
            i = step(i).unwrap();
        }
        i
    }
    /// Returns whether the key meant something here.
    pub fn key(&mut self, vk: u16, ctrl: bool) -> bool {
        match VIRTUAL_KEY(vk) {
            VK_BACK | VK_DELETE if self.clear_marked() => {}
            VK_BACK if self.caret > 0 => {
                let from = if ctrl { self.word(true) } else { self.caret - 1 };
                self.letters.drain(from..self.caret);
                self.caret = from;
            }
            VK_DELETE if self.caret < self.letters.len() => {
                let to = if ctrl { self.word(false) } else { self.caret + 1 };
                self.letters.drain(self.caret..to);
            }
            VK_LEFT => self.place(if ctrl { self.word(true) } else { self.caret.saturating_sub(1) }),
            VK_RIGHT => self.place(if ctrl { self.word(false) } else { self.caret + 1 }),
            VK_HOME => self.place(0),
            VK_END => self.place(usize::MAX),
            VK_A if ctrl => self.all = !self.letters.is_empty(),
            VK_V if ctrl => self.insert(&crate::clip::read().unwrap_or_default()),
            VK_C if ctrl => _ = crate::clip::text(&self.text()),
            VK_BACK | VK_DELETE => {}
            _ => return false,
        }
        true
    }
}

/// A shortcut as it is pressed; None while only modifiers are down.
pub fn chord(vk: u16, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    let key = keys::name(vk)?;
    let mods = [(ctrl, "ctrl+"), (alt, "alt+"), (shift, "shift+")].iter().filter(|m| m.0).map(|m| m.1).collect::<String>();
    // A plain letter would be taken from everything else.
    (ctrl || alt || (0x70..=0x87).contains(&vk)).then(|| mods + &key)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing() {
        let mut f = Field::new("hello big world");
        f.key(VK_BACK.0, true);
        assert_eq!(f.text(), "hello big ");
        f.key(VK_HOME.0, false);
        f.key(VK_RIGHT.0, true);
        f.insert("!\r\n");
        assert_eq!((f.text().as_str(), f.before().as_str()), ("hello! big ", "hello!"));
        f.key(VK_A.0, true);
        f.insert("ä\tb");
        assert_eq!((f.text().as_str(), f.caret), ("ä b", 3));
        f.key(VK_DELETE.0, false);
        f.key(VK_LEFT.0, false);
        f.key(VK_DELETE.0, false);
        assert_eq!(f.text(), "ä ");
    }
    #[test]
    fn shortcuts_need_a_modifier() {
        assert_eq!(chord(b'W' as u16, true, false, true).as_deref(), Some("ctrl+alt+w"));
        assert_eq!(chord(b'W' as u16, false, true, false), None);
        assert_eq!(chord(0x75, false, false, false).as_deref(), Some("f6"));
        assert_eq!(chord(keys::CTRL, true, false, false), None);
    }
}
