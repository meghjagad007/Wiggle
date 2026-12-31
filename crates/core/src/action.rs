//! An action: one small file that says what a place on the ring does.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What is collected before the action runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grab {
    #[default]
    None,
    /// You drag a box or click a window; the picture is `{capture}`.
    Area,
    /// The whole screen the pointer is on, at once.
    Screen,
}

/// What becomes of what a script prints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Output {
    #[default]
    Ignore,
    Copy,
    Show,
}

/// What Wiggle can do by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Own {
    Capture,
    Screen,
    /// Copy the text in a picture.
    ReadText,
    /// Describe what the pointer is on, for an agent.
    Point,
    Gallery,
    Settings,
}

/// The file as it is written. Exactly one of `do`, `open`, `run`, `script`, `keys`, `copy`, `paste` is set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Action {
    #[serde(skip)]
    pub id: String,
    /// Where it was read from. None for those that are built in.
    #[serde(skip)]
    pub file: Option<PathBuf>,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(skip_serializing_if = "is_default")]
    pub grab: Grab,
    /// Only offered where this program can be found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,

    #[serde(rename = "do", skip_serializing_if = "Option::is_none")]
    pub own: Option<Own>,
    /// An address, a file or a folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    /// A program and its arguments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<Vec<String>>,
    /// PowerShell. What was collected is in `$env:WIGGLE_…`, never pasted into the script.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// Such as `ctrl+shift+t`; several with spaces between them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    /// Text for the clipboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
    /// Text that goes right where you were typing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paste: Option<String>,

    #[serde(skip_serializing_if = "is_default")]
    pub output: Output,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl Action {
    pub fn parse(id: &str, text: &str) -> Result<Action, String> {
        let mut a: Action = toml::from_str(text).map_err(|e| e.message().to_string())?;
        a.id = id.to_string();
        a.check()?;
        Ok(a)
    }
    pub fn check(&self) -> Result<(), String> {
        let set = [self.own.is_some(), self.open.is_some(), self.run.is_some(), self.script.is_some(), self.keys.is_some(), self.copy.is_some(), self.paste.is_some()];
        match set.iter().filter(|s| **s).count() {
            _ if self.name.trim().is_empty() => Err("it has no name".into()),
            0 => Err("it does nothing: add one of open, run, script, keys, copy, paste".into()),
            1 => match (&self.run, &self.keys) {
                (Some(r), _) if r.first().is_none_or(|p| p.trim().is_empty()) => Err("run has no program".into()),
                (_, Some(k)) => crate::keys::parse(k).map(|_| ()),
                _ => Ok(()),
            },
            _ => Err("it does more than one thing: keep one of do, open, run, script, keys, copy, paste".into()),
        }
    }
    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
    /// Every text that placeholders are filled into.
    fn texts(&self) -> impl Iterator<Item = &str> {
        let run = self.run.iter().flatten().map(String::as_str);
        [&self.open, &self.copy, &self.paste].into_iter().flatten().map(String::as_str).chain(run)
    }
    /// Whether it uses this fact. The clipboard and the marked text are only looked at for actions that do.
    pub fn wants(&self, name: &str) -> bool {
        let env = format!("WIGGLE_{}", name.to_uppercase());
        self.texts().any(|t| t.contains(&format!("{{{name}}}")) || t.contains(&format!("{{{name}:url}}"))) || self.script.as_ref().is_some_and(|s| s.to_uppercase().contains(&env))
    }
    /// What it does, for a list.
    pub fn about(&self) -> String {
        let first = |t: &str| t.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string();
        match self {
            Action { own: Some(o), .. } => match o {
                Own::Capture => "Drag a box or click a window. It is kept, and ready to paste",
                Own::Screen => "The whole screen at once",
                Own::ReadText => "Drag a box, and the text in it is copied",
                Own::Point => "Copies what you point at, with a screenshot, to paste to an agent",
                Own::Gallery => "Everything you captured",
                Own::Settings => "This panel",
            }
            .into(),
            Action { open: Some(o), .. } => format!("Opens {o}"),
            Action { run: Some(r), .. } => format!("Runs {}", join(r)),
            Action { script: Some(s), .. } => format!("Script: {}", first(s)),
            Action { keys: Some(k), .. } => format!("Presses {k}"),
            Action { copy: Some(c), .. } => format!("Copies “{}”", first(c)),
            Action { paste: Some(c), .. } => format!("Pastes “{}”", first(c)),
            _ => String::new(),
        }
    }
}

/// What an action can refer to.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub values: Vec<(&'static str, String)>,
}

pub const PLACEHOLDERS: [&str; 11] = ["capture", "selection", "clipboard", "title", "app", "x", "y", "date", "time", "home", "captures"];

impl Facts {
    pub fn set(&mut self, name: &'static str, v: impl Into<String>) {
        debug_assert!(PLACEHOLDERS.contains(&name));
        self.values.retain(|x| x.0 != name);
        self.values.push((name, v.into()));
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.iter().find(|v| v.0 == name).map(|v| v.1.as_str())
    }
    /// Put the facts in place of `{name}`, or `{name:url}` for use inside an address. What was put in is
    /// not looked at again, so a window title cannot smuggle in placeholders of its own.
    pub fn fill(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(i) = rest.find('{') {
            out.push_str(&rest[..i]);
            rest = &rest[i..];
            let known = rest.find('}').and_then(|end| {
                let inner = &rest[1..end];
                let (name, url) = inner.strip_suffix(":url").map_or((inner, false), |n| (n, true));
                PLACEHOLDERS.contains(&name).then(|| {
                    let v = self.get(name).unwrap_or_default();
                    (if url { encode(v) } else { v.to_string() }, end + 1)
                })
            });
            let (put, used) = known.unwrap_or(("{".into(), 1));
            out.push_str(&put);
            rest = &rest[used..];
        }
        out + rest
    }
}

pub fn encode(s: &str) -> String {
    s.bytes().fold(String::new(), |mut o, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
        o
    })
}

/// Take a command apart at its spaces, minding quotes.
pub fn split(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(word);
    }
    out
}
/// The other way round.
pub fn join(parts: &[String]) -> String {
    let quote = |p: &String| if p.is_empty() || p.contains(char::is_whitespace) { format!("\"{p}\"") } else { p.clone() };
    parts.iter().map(quote).collect::<Vec<_>>().join(" ")
}

/// A file name for an action with this name that is not in `taken`.
pub fn id_for(name: &str, taken: &[String]) -> String {
    let words: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    let base = words.split_whitespace().collect::<Vec<_>>().join("-");
    let base = if base.is_empty() { "action".to_string() } else { base };
    (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|id| !taken.contains(id)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes() {
        let a = Action::parse("ask", "name='Ask'\ngrab='area'\nrun=['wt','claude','{capture}']").unwrap();
        assert_eq!((a.grab, a.id.as_str()), (Grab::Area, "ask"));
        assert_eq!(Action::parse("ask", &a.to_toml()).unwrap(), a);
    }
    #[test]
    fn says_what_is_wrong() {
        for (text, why) in [
            ("name='x'", "does nothing"),
            ("open='x'", "no name"),
            ("name='x'\nopen='a'\nkeys='a'", "more than one"),
            ("name='x'\nopne='a'", "unknown field"),
            ("name='x'\nrun=[]", "no program"),
            ("name='x'\nkeys='ctrl+banana'", "banana"),
        ] {
            let e = Action::parse("x", text).unwrap_err();
            assert!(e.contains(why), "{text}: {e}");
        }
    }
    #[test]
    fn fills_in_facts_once() {
        let mut f = Facts::default();
        f.set("title", "a {clipboard} & b");
        f.set("clipboard", "secret");
        assert_eq!(f.fill("{title}!"), "a {clipboard} & b!");
        assert_eq!(f.fill("q={title:url}"), "q=a%20%7Bclipboard%7D%20%26%20b");
        assert_eq!(f.fill("{ {unknown} {selection}{"), "{ {unknown} {");
    }
    #[test]
    fn commands_come_apart_and_together() {
        let parts = split(r#"wt.exe  -d "C:\My Files" "" x"#);
        assert_eq!(parts, ["wt.exe", "-d", r"C:\My Files", "", "x"]);
        assert_eq!(split(&join(&parts)), parts);
    }
    #[test]
    fn only_asks_for_what_it_uses() {
        let a = Action::parse("x", "name='x'\nopen='https://a.b/?q={selection:url}'").unwrap();
        assert!(a.wants("selection") && !a.wants("clipboard"));
        let s = Action::parse("x", "name='x'\nscript='echo $env:wiggle_clipboard'").unwrap();
        assert!(s.wants("clipboard") && !s.wants("selection"));
    }
    #[test]
    fn ids_are_new() {
        assert_eq!(id_for("Ask Claude!", &[]), "ask-claude");
        assert_eq!(id_for("Ask Claude", &["ask-claude".into()]), "ask-claude-2");
        assert_eq!(id_for("日本", &[]), "action");
    }
}
