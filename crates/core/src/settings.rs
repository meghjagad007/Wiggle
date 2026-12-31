//! What the user chose, and all actions there are. Lives in `~/.wiggle`, where it is easy to find:
//!
//! ```text
//! settings.toml          written by the settings panel
//! actions/note.toml      one action
//! actions/weather/       a plugin: action.toml and whatever it brings along
//! ```
use crate::action::Action;
use crate::gesture::Sensitivity;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    /// Like Windows.
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sensitivity: Sensitivity,
    pub theme: Theme,
    pub accent: String,
    /// Opens the ring without a wiggle.
    pub shortcut: String,
    /// The order on the ring. Actions that are not mentioned come last.
    pub ring: Vec<String>,
    /// Actions that are not on it.
    pub hidden: Vec<String>,
    /// Where pictures go; empty for `Pictures\Wiggle`.
    pub captures: String,
    /// No wiggling while a game or a presentation fills the screen.
    pub quiet_in_fullscreen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sensitivity: Sensitivity::Normal,
            theme: Theme::Dark,
            accent: "#7fb4ff".into(),
            shortcut: "ctrl+alt+w".into(),
            ring: ["capture", "read-text", "point", "ask-claude", "gallery", "search", "screen", "settings"].map(String::from).to_vec(),
            hidden: vec![],
            captures: String::new(),
            quiet_in_fullscreen: true,
        }
    }
}

const BUILT_IN: [(&str, &str); 6] = [
    ("capture", "name = 'Capture'\nicon = 'crop'\ndo = 'capture'"),
    ("read-text", "name = 'Copy text'\nicon = 'text'\ndo = 'read-text'"),
    ("point", "name = 'Show agent'\nicon = 'target'\ndo = 'point'"),
    ("screen", "name = 'Whole screen'\nicon = 'screen'\ndo = 'screen'"),
    ("gallery", "name = 'Gallery'\nicon = 'gallery'\ndo = 'gallery'"),
    ("settings", "name = 'Customise'\nicon = 'sliders'\ndo = 'settings'"),
];

/// Put into the folder on the first start: useful, and something to copy from.
const EXAMPLES: [(&str, &str); 2] = [("ask-claude", include_str!("../examples/ask-claude.toml")), ("search", include_str!("../examples/search.toml"))];

/// A file that could not be used, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Broken {
    pub file: PathBuf,
    pub why: String,
}

pub struct Home {
    pub dir: PathBuf,
    pub settings: Settings,
    /// In the order of the ring, hidden ones included.
    pub actions: Vec<Action>,
    pub broken: Vec<Broken>,
    /// When everything was last changed, to notice edits.
    seen: Vec<(PathBuf, SystemTime)>,
}

impl Home {
    /// Read everything. The first time, the folder is made and gets the examples.
    pub fn open(dir: PathBuf) -> io::Result<Home> {
        let actions = dir.join("actions");
        if !actions.exists() {
            fs::create_dir_all(&actions)?;
            for (id, text) in EXAMPLES {
                fs::write(actions.join(format!("{id}.toml")), text)?;
            }
        }
        let mut h = Home { dir, settings: Settings::default(), actions: vec![], broken: vec![], seen: vec![] };
        h.load();
        Ok(h)
    }
    fn files(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = fs::read_dir(self.dir.join("actions"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter_map(|p| if p.is_dir() { Some(p.join("action.toml")).filter(|p| p.exists()) } else { (p.extension()? == "toml").then_some(p) })
            .collect();
        out.sort();
        out
    }
    fn state(&self) -> Vec<(PathBuf, SystemTime)> {
        let all = std::iter::once(self.dir.join("settings.toml")).chain(self.files());
        all.filter_map(|f| Some((f.clone(), fs::metadata(f).ok()?.modified().ok()?))).collect()
    }
    fn load(&mut self) {
        self.seen = self.state();
        self.broken.clear();
        let file = self.dir.join("settings.toml");
        match fs::read_to_string(&file).map(|t| toml::from_str(&t)) {
            Ok(Ok(s)) => self.settings = s,
            Ok(Err(e)) => self.broken.push(Broken { file, why: e.message().to_string() }),
            Err(_) => self.settings = Settings::default(),
        }
        let mut all: Vec<Action> = BUILT_IN.iter().map(|(id, t)| Action::parse(id, t).expect("built in")).collect();
        for file in self.files() {
            let named = if file.ends_with("action.toml") { file.parent().and_then(Path::file_name) } else { file.file_stem() };
            let id = named.unwrap_or_default().to_string_lossy().to_string();
            let read = fs::read_to_string(&file).map_err(|e| e.to_string());
            match read.and_then(|t| Action::parse(&id, t.trim_start_matches('\u{feff}'))) {
                // A file may replace what is built in.
                Ok(mut a) => {
                    a.file = Some(file);
                    all.retain(|b| b.id != id);
                    all.push(a);
                }
                Err(why) => self.broken.push(Broken { file, why }),
            }
        }
        let place = |a: &Action| self.settings.ring.iter().position(|r| *r == a.id).unwrap_or(usize::MAX);
        all.sort_by_key(place);
        self.actions = all;
    }
    /// Look again if a file was changed. Returns whether that was so.
    pub fn refresh(&mut self) -> bool {
        let changed = self.state() != self.seen;
        if changed {
            self.load();
        }
        changed
    }
    pub fn hidden(&self, id: &str) -> bool {
        self.settings.hidden.iter().any(|h| h == id)
    }
    pub fn save(&mut self) -> io::Result<()> {
        let text = toml::to_string_pretty(&self.settings).map_err(io::Error::other)?;
        let file = self.dir.join("settings.toml");
        // One with a mistake in it is worth keeping: somebody wrote it by hand.
        if self.broken.iter().any(|b| b.file == file) {
            fs::rename(&file, self.dir.join("settings.broken.toml"))?;
        }
        write(&file, &text)?;
        self.load();
        Ok(())
    }
    pub fn toggle(&mut self, id: &str) -> io::Result<()> {
        if self.hidden(id) {
            self.settings.hidden.retain(|h| h != id);
        } else {
            self.settings.hidden.push(id.to_string());
        }
        self.save()
    }
    /// Move an action to another place in the order.
    pub fn shift(&mut self, id: &str, to: usize) -> io::Result<()> {
        let mut order: Vec<String> = self.actions.iter().map(|a| a.id.clone()).collect();
        let Some(from) = order.iter().position(|o| o == id) else { return Ok(()) };
        let it = order.remove(from);
        order.insert(to.min(order.len()), it);
        self.settings.ring = order;
        self.save()
    }
    /// Write an action to its file, or to a new one.
    pub fn put(&mut self, a: &Action) -> io::Result<String> {
        let taken: Vec<String> = self.actions.iter().map(|a| a.id.clone()).collect();
        let id = if a.id.is_empty() { crate::action::id_for(&a.name, &taken) } else { a.id.clone() };
        let file = a.file.clone().unwrap_or_else(|| self.dir.join("actions").join(format!("{id}.toml")));
        write(&file, &a.to_toml())?;
        self.load();
        Ok(id)
    }
}

/// Never leaves half a file behind.
fn write(file: &Path, text: &str) -> io::Result<()> {
    let new = file.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("wiggle-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Home::open(dir).unwrap()
    }
    fn ids(h: &Home) -> Vec<&str> {
        h.actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[test]
    fn starts_with_everything_in_order() {
        let h = home("start");
        assert_eq!(ids(&h), Settings::default().ring);
        assert!(h.broken.is_empty(), "{:?}", h.broken);
        fs::remove_dir_all(h.dir).unwrap();
    }
    #[test]
    fn new_files_are_noticed_and_bad_ones_explained() {
        let mut h = home("files");
        assert!(!h.refresh());
        let dir = h.dir.join("actions");
        fs::write(dir.join("a.toml"), "name='A'\ncopy='x'").unwrap();
        fs::create_dir(dir.join("plug")).unwrap();
        fs::write(dir.join("plug/action.toml"), "name='P'\nkeys='f5'").unwrap();
        fs::write(dir.join("bad.toml"), "name='B'").unwrap();
        assert!(h.refresh());
        assert!(ids(&h).ends_with(&["a", "plug"]));
        assert_eq!(h.broken.len(), 1);
        fs::remove_dir_all(h.dir).unwrap();
    }
    #[test]
    fn order_and_visibility_are_kept() {
        let mut h = home("order");
        h.shift("settings", 0).unwrap();
        h.toggle("screen").unwrap();
        let id = h.put(&Action { name: "My Note".into(), copy: Some("hi".into()), ..Default::default() }).unwrap();
        let h2 = Home::open(h.dir.clone()).unwrap();
        assert_eq!((ids(&h2)[0], id.as_str()), ("settings", "my-note"));
        assert!(h2.hidden("screen") && ids(&h2).contains(&"my-note"));
        fs::remove_dir_all(h.dir).unwrap();
    }
    #[test]
    fn a_broken_settings_file_is_set_aside() {
        let mut h = home("broken");
        fs::write(h.dir.join("settings.toml"), "sensitivity = 'huge'").unwrap();
        assert!(h.refresh());
        assert_eq!(h.broken.len(), 1);
        assert_eq!(h.settings, Settings::default());
        h.save().unwrap();
        assert!(h.broken.is_empty() && h.dir.join("settings.broken.toml").exists());
        fs::remove_dir_all(h.dir).unwrap();
    }
}
