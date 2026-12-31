//! The large piece of glass: captures, actions, and how Wiggle behaves.
use crate::field::Field;
use crate::ui::*;
use smooth_compose::glass::fade;
use smooth_compose::parts::{glide, Frame};
use smooth_compose::{Glass, Layer, Painter, Shape};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;
use wiggle_core::action::{join, split};
use wiggle_core::{Action, Grab, Home, Output, Sensitivity, Theme};
use windows::core::*;
use windows::UI::Composition::*;

const W: f32 = 880.0;
const H: f32 = 612.0;
const PAD: f32 = 24.0;
const HEAD: f32 = 68.0;
const FOOT: f32 = 62.0;
const TILE: f32 = 122.0;
const GAP: f32 = 12.0;
const ROW: f32 = 58.0;
pub const COLUMNS: usize = 4;
pub const ACCENTS: [&str; 7] = ["#7fb4ff", "#a78bfa", "#f472b6", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Gallery,
    Actions,
    Edit,
    Settings,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Open,
    Run,
    Script,
    Keys,
    Copy,
    Paste,
}
const KINDS: [(Kind, &str, &str, &str); 6] = [
    (Kind::Open, "Open", "Link, file or folder", "{selection:url} becomes the text you marked, for example https://github.com/search?q={selection:url}"),
    (Kind::Run, "Run", "Program and its arguments", "For example  wt.exe -d {home} claude \"{capture}\"   Also: {selection} {clipboard} {title} {app} {date}"),
    (Kind::Script, "Script", "PowerShell", "What was collected is in $env:WIGGLE_SELECTION, $env:WIGGLE_CAPTURE, $env:WIGGLE_TITLE and so on"),
    (Kind::Keys, "Press keys", "Shortcut", "For example  ctrl+shift+t   or one after the other:  ctrl+k ctrl+c"),
    (Kind::Copy, "Copy text", "Text for the clipboard", "It can contain {date} {time} {selection} {title} {app}"),
    (Kind::Paste, "Paste text", "Text that goes where you are typing", "It can contain {date} {time} {clipboard} {title} {app}"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Tab(Page),
    Close,
    Shot(usize),
    CopyShots,
    CopyPaths,
    OpenShot,
    ShowShot,
    DeleteShots,
    Toggle(String),
    Up(usize),
    Down(usize),
    Edit(String),
    New,
    Name,
    Value,
    Kind(Kind),
    Grab(Grab),
    Output(Output),
    Icon(&'static str),
    Save,
    Cancel,
    Remove,
    EditFile,
    Sensitivity(Sensitivity),
    Theme(Theme),
    Accent(&'static str),
    Shortcut,
    Autostart,
    Quiet,
    Folder,
    Pictures,
    Connect,
}

/// An action while it is being written.
pub struct Draft {
    base: Action,
    pub kind: Kind,
    pub name: Field,
    pub value: Field,
    /// Typing goes to the value, not to the name.
    pub second: bool,
    /// It has more than one line, so it is edited in its file.
    long: bool,
    pub error: Option<String>,
    /// A second click deletes it.
    pub sure: bool,
}
impl Draft {
    pub fn new(a: Option<&Action>) -> Draft {
        let base = a.cloned().unwrap_or(Action { icon: "spark".into(), ..Default::default() });
        let (kind, value) = match &base {
            Action { run: Some(r), .. } => (Kind::Run, join(r)),
            Action { script: Some(s), .. } => (Kind::Script, s.trim().to_string()),
            Action { keys: Some(s), .. } => (Kind::Keys, s.clone()),
            Action { copy: Some(s), .. } => (Kind::Copy, s.clone()),
            Action { paste: Some(s), .. } => (Kind::Paste, s.clone()),
            a => (Kind::Open, a.open.clone().unwrap_or_default()),
        };
        // What cannot be shown on one line must not lose anything here either.
        let long = value.contains('\n') || kind == Kind::Run && base.run.as_ref().is_some_and(|r| split(&value) != *r);
        Draft { kind, name: Field::new(&base.name), value: Field::new(&value), second: false, long, error: None, sure: false, base }
    }
    pub fn file(&self) -> Option<&PathBuf> {
        self.base.file.as_ref()
    }
    pub fn focus(&mut self) -> Option<&mut Field> {
        match (self.second, self.long) {
            (true, true) => None,
            (true, false) => Some(&mut self.value),
            _ => Some(&mut self.name),
        }
    }
    pub fn set(&mut self, h: &Hit) {
        match h {
            Hit::Kind(k) if !self.long => self.kind = *k,
            Hit::Grab(g) => self.base.grab = *g,
            Hit::Output(o) => self.base.output = *o,
            Hit::Icon(i) => self.base.icon = i.to_string(),
            _ => {}
        }
    }
    pub fn finish(&self) -> std::result::Result<Action, String> {
        let mut a = Action { name: self.name.text().trim().to_string(), ..self.base.clone() };
        if !self.long {
            let v = self.value.text().trim().to_string();
            if v.is_empty() {
                return Err("Say what it should do".into());
            }
            (a.open, a.run, a.script, a.keys, a.copy, a.paste) = Default::default();
            match self.kind {
                Kind::Open => a.open = Some(v),
                Kind::Run => a.run = Some(split(&v)),
                Kind::Script => a.script = Some(v),
                Kind::Keys => a.keys = Some(v),
                Kind::Copy => a.copy = Some(v),
                Kind::Paste => a.paste = Some(v),
            }
        }
        if a.name.is_empty() {
            return Err("Give it a name".into());
        }
        a.check()?;
        Ok(a)
    }
}

type Hits = Vec<(Rect, f32, Hit)>;

pub struct Panel {
    pub view: ContainerVisual,
    glass: Glass,
    /// Where it lies on the monitor, in physical pixels.
    area: Rect,
    size: (f32, f32),
    chrome: Layer,
    chrome_hits: Hits,
    chrome_frame: Frame,
    window: ContainerVisual,
    scroller: ContainerVisual,
    body: Layer,
    body_hits: Hits,
    body_frame: Frame,
    scroll: f32,
    tall: f32,
    pub page: Page,
    pub chosen: BTreeSet<PathBuf>,
    pub draft: Option<Draft>,
    pub listening: bool,
    pub hover: Option<Hit>,
    /// Said at the bottom until something else happens.
    pub word: Option<String>,
}

/// Things that are the same on every page.
struct Draw<'a, 'b> {
    p: &'a mut Painter<'b>,
    pal: Palette,
    strong: Color,
    hits: &'a mut Hits,
}
impl Draw<'_, '_> {
    fn button(&mut self, x: f32, y: f32, sign: &str, text: &str, main: bool, hit: Hit) -> f32 {
        let w = self.p.measure(text, 13.0, 600).ceil() + if sign.is_empty() { 28.0 } else { 50.0 };
        let r = rect(x, y, w, 36.0);
        let col = if main { Color::WHITE } else { self.pal.text };
        self.p.fill(r, 18.0, if main { self.strong } else { self.pal.track });
        let mut at = x + 14.0;
        if !sign.is_empty() {
            icon(self.p, sign, rect(at, y, 16.0, 36.0), 14.0, col);
            at += 22.0;
        }
        self.p.text(text, rect(at, y, w, 36.0), style(13.0, 600, col));
        self.hits.push((r, 18.0, hit));
        w + 8.0
    }
    fn chip(&mut self, x: f32, y: f32, text: &str, on: bool, hit: Hit) -> f32 {
        let w = self.p.measure(text, 13.0, 600).ceil() + 28.0;
        let r = rect(x, y, w, 34.0);
        if on {
            self.p.fill(r, 17.0, self.pal.accent.alpha(0.16));
            self.p.stroke(r, 17.0, 1.5, self.pal.accent);
        } else {
            self.p.stroke(r, 17.0, 1.0, self.pal.line);
        }
        self.p.text(text, r, centred(13.0, 600, if on { self.pal.accent } else { self.pal.dim }));
        self.hits.push((r, 17.0, hit));
        w + 8.0
    }
    fn switch(&mut self, x: f32, y: f32, on: bool, hit: Hit) {
        let r = rect(x, y, 42.0, 24.0);
        self.p.fill(r, 12.0, if on { self.strong } else { self.pal.track });
        self.p.circle(if on { r.right() - 12.0 } else { r.x + 12.0 }, r.cy(), 8.5, Color::WHITE);
        self.hits.push((r.inset(-5.0, -5.0), 17.0, hit));
    }
    fn tool(&mut self, x: f32, y: f32, sign: &str, on: bool, hit: Hit) {
        let r = rect(x, y, 32.0, 32.0);
        icon(self.p, sign, r, 14.0, if on { self.pal.dim } else { self.pal.faint.alpha(0.18) });
        if on {
            self.hits.push((r, 10.0, hit));
        }
    }
    fn label(&self, y: f32, text: &str) {
        self.p.text(text, rect(PAD, y, W - 2.0 * PAD, 18.0), style(12.5, 600, self.pal.dim));
    }
    fn field(&mut self, r: Rect, f: &Field, active: bool, empty: &str, hit: Hit) {
        let pal = self.pal;
        self.p.fill(r, 12.0, pal.well);
        self.p.stroke(r, 12.0, if active { 1.5 } else { 1.0 }, if active { pal.accent } else { pal.line });
        let inner = r.inset(14.0, 0.0);
        let text = f.text();
        let at = self.p.measure(&f.before(), 14.0, 400);
        let shift = shift(at, inner.w);
        self.p.clip(inner);
        if text.is_empty() {
            self.p.text(empty, inner, style(14.0, 400, pal.faint));
        }
        let wide = self.p.measure(&text, 14.0, 400);
        if f.all && active {
            self.p.fill(rect(inner.x - shift, r.cy() - 10.0, wide, 20.0), 3.0, pal.accent.alpha(0.35));
        }
        self.p.text(&text, rect(inner.x - shift, r.y, wide + 4.0, r.h), style(14.0, 400, pal.text));
        self.p.unclip();
        if active && !f.all {
            self.p.fill(rect(inner.x + at - shift, r.cy() - 9.0, 1.5, 18.0), 0.5, pal.accent);
        }
        self.hits.push((r, 12.0, hit));
    }
}
/// How far a text is moved to the left so that the caret can be seen.
fn shift(caret: f32, wide: f32) -> f32 {
    (caret - wide + 4.0).max(0.0)
}

fn rows(home: &Home) -> impl Iterator<Item = &Action> {
    home.actions.iter()
}

impl Panel {
    pub fn new(s: &Stage, from: (f32, f32), page: Page) -> Result<Panel> {
        let k = s.k();
        let c = &s.gfx.compositor;
        let view = s.container()?;
        s.root.Children()?.InsertAtTop(&view)?;
        let work = (s.mon.work, s.mon.all);
        let room = ((work.0.right - work.0.left) as f32 / k, (work.0.bottom - work.0.top) as f32 / k);
        let size = (W, H.min(room.1 - 40.0));
        let mid = ((work.0.left + work.0.right) as f32 / 2.0 - work.1.left as f32, (work.0.top + work.0.bottom) as f32 / 2.0 - work.1.top as f32);
        let area = rect((mid.0 - size.0 * k / 2.0).round(), (mid.1 - size.1 * k / 2.0).round(), size.0 * k, size.1 * k);

        let glass = s.glass(&view)?;
        let inner = s.container()?;
        glass.content.Children()?.InsertAtTop(&inner)?;
        glass.pin(&inner, area.w, area.h)?;
        let (chrome, body) = (s.gfx.layer()?, s.gfx.layer()?);
        let window = s.container()?;
        window.SetOffset(v3(0.0, HEAD * k))?;
        window.SetClip(&c.CreateInsetClip()?)?;
        let scroller = s.container()?;
        window.Children()?.InsertAtTop(&scroller)?;
        let body_frame = Frame::new(&s.gfx, (area.w, 6000.0 * k), 0.0, s.pal.track)?;
        scroller.Children()?.InsertAtTop(&body_frame.visual)?;
        scroller.Children()?.InsertAtTop(&body.visual)?;
        let chrome_frame = Frame::new(&s.gfx, (area.w, area.h), 0.0, s.pal.track)?;
        inner.Children()?.InsertAtTop(&window)?;
        inner.Children()?.InsertAtTop(&chrome_frame.visual)?;
        inner.Children()?.InsertAtTop(&chrome.visual)?;

        glass.move_to(Shape { rect: rect(from.0, from.1, 0.0, 0.0).inset(-20.0 * k, -20.0 * k).center(40.0 * k, 40.0 * k), radius: 20.0 * k }, None)?;
        glass.show()?;
        glass.move_to(Shape { rect: area, radius: 28.0 * k }, s.motion.panel())?;
        fade(&glass.root, Some(0.0), 1.0, s.motion.content_in(), Duration::ZERO)?;
        fade(&inner, Some(0.0), 1.0, s.motion.content_in(), s.motion.content_out())?;
        Ok(Panel {
            view,
            glass,
            area,
            size,
            chrome,
            chrome_hits: vec![],
            chrome_frame,
            window,
            scroller,
            body,
            body_hits: vec![],
            body_frame,
            scroll: 0.0,
            tall: 0.0,
            page,
            chosen: BTreeSet::new(),
            draft: None,
            listening: false,
            hover: None,
            word: None,
        })
    }
    /// The colours were changed while it is open.
    pub fn restyle(&self, s: &Stage) -> Result<()> {
        self.glass.style(&s.style, &s.pal)?;
        self.chrome_frame.color(&s.gfx, s.pal.track)
    }
    pub fn leave(&self, s: &Stage) -> Result<()> {
        let r = self.area;
        self.glass.move_to(Shape { rect: r.center(r.w * 0.94, r.h * 0.94), radius: 28.0 * s.k() }, s.motion.retreat())?;
        fade(&self.view, None, 0.0, s.motion.popover(), Duration::ZERO)
    }
    pub fn go(&mut self, s: &Stage, page: Page) -> Result<()> {
        self.page = page;
        self.word = None;
        self.listening = false;
        self.scroll = 0.0;
        self.body_frame.hide(Duration::ZERO)?;
        glide(&self.scroller, 0.0, 0.0, None)?;
        fade(&self.body.visual, Some(0.0), 1.0, s.motion.content_in(), Duration::ZERO)
    }
    fn foot(&self) -> f32 {
        if matches!(self.page, Page::Gallery | Page::Edit) || self.word.is_some() {
            FOOT
        } else {
            16.0
        }
    }
    fn seen(&self) -> f32 {
        self.size.1 - HEAD - self.foot()
    }

    pub fn paint(&mut self, s: &Stage, home: &Home, shots: &[Thumb], autostart: bool) -> Result<()> {
        let k = s.k();
        let seen = self.seen();
        let n = home.actions.len();
        self.tall = match self.page {
            Page::Gallery => shots.len().div_ceil(COLUMNS) as f32 * (TILE + GAP) + 4.0,
            Page::Actions => n as f32 * ROW + 60.0 + home.broken.len() as f32 * 50.0,
            Page::Edit => 470.0,
            Page::Settings => 520.0,
        }
        .max(seen);
        self.window.SetSize(v2(self.area.w, seen * k))?;
        self.body_hits.clear();
        self.chrome_hits.clear();
        self.body_frame.color(&s.gfx, if self.page == Page::Gallery { s.pal.accent.alpha(0.55) } else { s.pal.track })?;
        let (page, tall) = (self.page, self.tall);
        let mut hits = std::mem::take(&mut self.body_hits);
        self.body.paint(W, tall, k, |p| {
            let d = &mut Draw { p, pal: s.pal, strong: s.strong, hits: &mut hits };
            match page {
                Page::Gallery => self.gallery(d, shots, seen),
                Page::Actions => self.actions(d, home),
                Page::Edit => self.edit(d),
                Page::Settings => self.settings(d, home, autostart),
            }
        })?;
        self.body_hits = hits;
        let mut hits = std::mem::take(&mut self.chrome_hits);
        self.chrome.paint(W, self.size.1, k, |p| self.around(&mut Draw { p, pal: s.pal, strong: s.strong, hits: &mut hits }, shots.len()))?;
        self.chrome_hits = hits;
        self.scroll(s, 0.0)
    }

    fn around(&self, d: &mut Draw, shots: usize) {
        let mut x = PAD - 6.0;
        for (page, name) in [(Page::Gallery, "Gallery"), (Page::Actions, "Actions"), (Page::Settings, "Settings")] {
            let on = page == self.page || (page, self.page) == (Page::Actions, Page::Edit);
            let w = d.p.measure(name, 16.0, 600).ceil() + 28.0;
            let r = rect(x, 16.0, w, 38.0);
            if on {
                d.p.fill(r, 19.0, d.pal.track);
            }
            d.p.text(name, r, centred(16.0, 600, if on { d.pal.text } else { d.pal.dim }));
            d.hits.push((r, 19.0, Hit::Tab(page)));
            x += w + 4.0;
        }
        d.tool(W - PAD - 28.0, 19.0, "E711", true, Hit::Close);
        let y = self.size.1 - FOOT + 10.0;
        match self.page {
            Page::Gallery if !self.chosen.is_empty() => {
                let n = self.chosen.len();
                let mut x = PAD;
                x += d.button(x, y, "copy", if n == 1 { "Copy" } else { "Copy files" }, true, Hit::CopyShots);
                x += d.button(x, y, "link", if n == 1 { "Copy path" } else { "Copy paths" }, false, Hit::CopyPaths);
                if n == 1 {
                    x += d.button(x, y, "gallery", "Open", false, Hit::OpenShot);
                    x += d.button(x, y, "folder", "Show in folder", false, Hit::ShowShot);
                }
                x += d.button(x, y, "E74D", "Delete", false, Hit::DeleteShots);
                let said = self.word.clone().unwrap_or(format!("{n} chosen"));
                d.p.text(&said, rect(x + 8.0, y, W - PAD - x - 8.0, 36.0), smooth_compose::TextStyle { align: smooth_compose::Align::Right, ..style(13.0, 500, d.pal.dim) });
            }
            Page::Edit => {
                let Some(e) = &self.draft else { return };
                let mut x = PAD;
                x += d.button(x, y, "E73E", "Save", true, Hit::Save);
                x += d.button(x, y, "", "Cancel", false, Hit::Cancel);
                if e.file().is_some() {
                    x += d.button(x, y, "edit", "Edit the file", false, Hit::EditFile);
                    x += d.button(x, y, "E74D", if e.sure { "Really delete?" } else { "Delete" }, false, Hit::Remove);
                }
                if let Some(w) = &e.error {
                    d.p.text(w, rect(x + 6.0, y, W - PAD - x - 6.0, 36.0), style(13.0, 500, d.pal.bad));
                }
            }
            _ => {
                let usual = if self.page == Page::Gallery && shots > 0 { "Click to choose, several if you like. Double-click opens, and you can drag them anywhere." } else { "" };
                d.p.text(self.word.as_deref().unwrap_or(usual), rect(PAD, y, W - 2.0 * PAD, 36.0), style(13.0, 500, d.pal.dim));
            }
        }
    }

    fn gallery(&self, d: &mut Draw, shots: &[Thumb], seen: f32) {
        if shots.is_empty() {
            let r = rect(0.0, seen / 2.0 - 60.0, W, 40.0);
            icon(d.p, "crop", r, 34.0, d.pal.faint);
            d.p.text("Nothing captured yet", r.offset(0.0, 48.0), centred(17.0, 600, d.pal.text));
            d.p.text("Wiggle, choose Capture, and it will be here.", r.offset(0.0, 74.0), centred(13.5, 400, d.pal.dim));
            return;
        }
        let w = (W - 2.0 * PAD - GAP * (COLUMNS as f32 - 1.0)) / COLUMNS as f32;
        for (i, t) in shots.iter().enumerate() {
            let r = rect(PAD + (i % COLUMNS) as f32 * (w + GAP), 4.0 + (i / COLUMNS) as f32 * (TILE + GAP), w, TILE);
            d.p.image(&t.pic, r, 12.0, 1.0);
            d.p.stroke(r, 12.0, 1.0, d.pal.line);
            if self.chosen.contains(&t.file) {
                d.p.fill(r, 12.0, d.pal.accent.alpha(0.14));
                d.p.stroke(r, 12.0, 3.0, d.pal.accent);
                d.p.circle(r.right() - 18.0, r.y + 18.0, 10.0, d.strong);
                icon(d.p, "E73E", rect(r.right() - 28.0, r.y + 8.0, 20.0, 20.0), 11.0, Color::WHITE);
            }
            let age = crate::shot::age(&t.file);
            let wide = d.p.measure(&age, 11.0, 600) + 16.0;
            let tag = rect(r.x + 7.0, r.bottom() - 27.0, wide, 20.0);
            d.p.fill(tag, 10.0, Color::BLACK.alpha(0.62));
            d.p.text(&age, tag, centred(11.0, 600, Color::WHITE));
            d.hits.push((r, 12.0, Hit::Shot(i)));
        }
    }

    fn actions(&self, d: &mut Draw, home: &Home) {
        let mut y = 2.0;
        let shown = home.actions.iter().filter(|a| !home.hidden(&a.id)).count();
        let text = if shown > crate::ring::MOST {
            format!("{shown} are switched on, but only the first {} fit on the ring.", crate::ring::MOST)
        } else {
            "Clockwise from the top. Every action is a small file you can share.".to_string()
        };
        d.p.text(&text, rect(PAD, y, 560.0, 36.0), style(13.5, 400, d.pal.dim));
        let w = d.p.measure("New action", 13.0, 600).ceil() + 50.0;
        d.button(W - PAD - w, y, "E710", "New action", true, Hit::New);
        y += 48.0;
        let last = home.actions.len() - 1;
        for (i, a) in rows(home).enumerate() {
            let on = !home.hidden(&a.id);
            let r = rect(PAD, y, W - 2.0 * PAD, ROW - 6.0);
            d.p.fill(r, 14.0, d.pal.card);
            let (text, dim) = if on { (d.pal.text, d.pal.dim) } else { (d.pal.faint, d.pal.faint) };
            let disc = rect(r.x + 9.0, r.y + 8.0, 36.0, 36.0);
            d.p.fill(disc, 18.0, if on { d.pal.accent.alpha(0.16) } else { d.pal.track });
            icon(d.p, &a.icon, disc, 16.0, if on { d.pal.accent } else { d.pal.faint });
            let missing = a.needs.as_ref().filter(|n| crate::sys::find(n, None).is_none());
            let about = missing.map_or_else(|| a.about(), |n| format!("Waits for “{n}”, which is not installed"));
            d.p.text(&a.name, rect(r.x + 58.0, r.y + 7.0, 480.0, 20.0), style(14.5, 600, text));
            d.p.text(&about, rect(r.x + 58.0, r.y + 27.0, 540.0, 17.0), style(12.5, 400, dim));
            let mid = r.cy() - 16.0;
            if a.own.is_none() {
                d.tool(r.right() - 172.0, mid, "edit", true, Hit::Edit(a.id.clone()));
            }
            d.tool(r.right() - 134.0, mid, "E70E", i > 0, Hit::Up(i));
            d.tool(r.right() - 102.0, mid, "E70D", i < last, Hit::Down(i));
            d.switch(r.right() - 54.0, r.cy() - 12.0, on, Hit::Toggle(a.id.clone()));
            y += ROW;
        }
        for b in &home.broken {
            let name = b.file.strip_prefix(&home.dir).unwrap_or(&b.file).display().to_string();
            d.p.text(&format!("{name} cannot be used"), rect(PAD + 4.0, y + 4.0, W - 2.0 * PAD, 18.0), style(13.0, 600, d.pal.bad));
            d.p.text(&b.why, rect(PAD + 4.0, y + 23.0, W - 2.0 * PAD, 18.0), style(12.5, 400, d.pal.dim));
            y += 50.0;
        }
    }

    fn edit(&self, d: &mut Draw) {
        let Some(e) = &self.draft else { return };
        let wide = W - 2.0 * PAD;
        d.label(0.0, "Name");
        d.field(rect(PAD, 24.0, wide, 42.0), &e.name, !e.second, "What it is called on the ring", Hit::Name);
        d.label(82.0, "What it does");
        let mut x = PAD;
        for (kind, name, ..) in KINDS {
            x += d.chip(x, 106.0, name, e.kind == kind, Hit::Kind(kind));
        }
        let (.., what, help) = KINDS.iter().find(|k| k.0 == e.kind).unwrap();
        let place = rect(PAD, 150.0, wide, 42.0);
        if e.long {
            d.p.fill(place, 12.0, d.pal.well);
            d.p.text("It has several lines. Use “Edit the file” below.", place.inset(14.0, 0.0), style(14.0, 400, d.pal.dim));
        } else {
            d.field(place, &e.value, e.second, what, Hit::Value);
        }
        d.p.text(help, rect(PAD + 2.0, 196.0, wide, 20.0), style(12.5, 400, d.pal.faint));
        d.label(230.0, "Before it starts");
        let mut x = PAD;
        for (g, name) in [(Grab::None, "Nothing"), (Grab::Area, "Choose an area, as {capture}"), (Grab::Screen, "Take the whole screen, as {capture}")] {
            x += d.chip(x, 254.0, name, e.base.grab == g, Hit::Grab(g));
        }
        let mut y = 304.0;
        if e.kind == Kind::Script {
            d.p.text("Then", rect(PAD, y, 50.0, 34.0), style(12.5, 600, d.pal.dim));
            let mut x = PAD + 52.0;
            for (o, name) in [(Output::Ignore, "Nothing"), (Output::Copy, "Copy what it prints"), (Output::Show, "Show what it prints")] {
                x += d.chip(x, y, name, e.base.output == o, Hit::Output(o));
            }
            y += 46.0;
        }
        d.label(y, "Icon");
        y += 24.0;
        const LINE: usize = 20;
        let step = wide / LINE as f32;
        for (i, (name, _)) in ICONS.iter().enumerate() {
            let r = rect(PAD + (i % LINE) as f32 * step, y + (i / LINE) as f32 * 42.0, step, 40.0).center(36.0, 36.0);
            let on = e.base.icon == *name;
            if on {
                d.p.fill(r, 18.0, d.strong);
            }
            icon(d.p, name, r, 17.0, if on { Color::WHITE } else { d.pal.dim });
            d.hits.push((r, 18.0, Hit::Icon(name)));
        }
    }

    fn settings(&self, d: &mut Draw, home: &Home, autostart: bool) {
        let s = &home.settings;
        let (right, line) = (320.0, 54.0);
        let mut y = 4.0;
        let name = |d: &Draw, y: f32, title: &str, text: &str| {
            let two = !text.is_empty();
            d.p.text(title, rect(PAD, y + if two { 0.0 } else { 7.0 }, 290.0, 20.0), style(14.5, 600, d.pal.text));
            d.p.text(text, rect(PAD, y + 19.0, 290.0, 18.0), style(12.0, 400, d.pal.dim));
        };
        name(d, y, "How hard to wiggle", "Firm, if the ring comes uncalled");
        let mut x = right;
        for (v, t) in [(Sensitivity::Light, "Light"), (Sensitivity::Normal, "Normal"), (Sensitivity::Firm, "Firm")] {
            x += d.chip(x, y, t, s.sensitivity == v, Hit::Sensitivity(v));
        }
        y += line;
        name(d, y, "Shortcut", "Opens the ring without a wiggle");
        let keys = if self.listening { "Press the keys…".to_string() } else { s.shortcut.replace('+', " + ") };
        d.chip(right, y, if keys.is_empty() { "None" } else { &keys }, self.listening, Hit::Shortcut);
        y += line;
        name(d, y, "Theme", "");
        let mut x = right;
        for (v, t) in [(Theme::Dark, "Dark"), (Theme::Light, "Light"), (Theme::System, "Like Windows")] {
            x += d.chip(x, y, t, s.theme == v, Hit::Theme(v));
        }
        y += line;
        name(d, y, "Colour", "");
        for (i, a) in ACCENTS.iter().enumerate() {
            let at = (right + 17.0 + i as f32 * 42.0, y + 17.0);
            let col = Color::parse(a).unwrap_or(Color::WHITE);
            d.p.circle(at.0, at.1, 12.0, col);
            if s.accent.eq_ignore_ascii_case(a) {
                d.p.arc(at.0, at.1, 16.0, 2.0, 0.0, 1.0, col);
            }
            d.hits.push((rect(at.0 - 17.0, at.1 - 17.0, 34.0, 34.0), 17.0, Hit::Accent(a)));
        }
        y += line;
        name(d, y, "Start with Windows", "");
        d.switch(right, y + 5.0, autostart, Hit::Autostart);
        y += line;
        name(d, y, "Quiet in full screen", "No wiggling in games and presentations");
        d.switch(right, y + 5.0, s.quiet_in_fullscreen, Hit::Quiet);
        y += line;
        name(d, y, "For agents", "Lets Claude Code see your captures");
        let w = d.button(right, y, "copy", "Copy the setup command", false, Hit::Connect);
        d.p.text("Run it once in a terminal.", rect(right + w + 6.0, y, 240.0, 36.0), style(12.5, 400, d.pal.dim));
        y += line;
        name(d, y, "Files", "Actions, plugins and pictures");
        let w = d.button(right, y, "folder", "Actions", false, Hit::Folder);
        d.button(right + w, y, "gallery", "Captures", false, Hit::Pictures);
    }

    /// Where a point of the monitor is in the panel, in units.
    fn inside(&self, s: &Stage, x: f32, y: f32) -> (f32, f32) {
        ((x - self.area.x) / s.k(), (y - self.area.y) / s.k())
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.area.contains(x, y)
    }
    fn find(&self, s: &Stage, x: f32, y: f32) -> Option<(bool, &(Rect, f32, Hit))> {
        let (x, y) = self.inside(s, x, y);
        if let Some(h) = self.chrome_hits.iter().find(|h| h.0.contains(x, y)) {
            return Some((true, h));
        }
        let by = y - HEAD;
        if !(0.0..self.seen()).contains(&by) {
            return None;
        }
        self.body_hits.iter().find(|h| h.0.contains(x, by + self.scroll)).map(|h| (false, h))
    }
    pub fn hit(&self, s: &Stage, x: f32, y: f32) -> Option<Hit> {
        self.find(s, x, y).map(|h| h.1 .2.clone())
    }
    pub fn moved(&mut self, s: &Stage, x: f32, y: f32) -> Result<()> {
        let k = s.k();
        let found = self.find(s, x, y).map(|(c, h)| (c, h.clone()));
        self.hover = found.as_ref().map(|f| f.1 .2.clone());
        let on = |f: &Frame, h: Option<&(Rect, f32, Hit)>| match h {
            // Pictures and fields are not buttons.
            Some((_, _, Hit::Name | Hit::Value)) | None => f.hide(ms(90)),
            Some((r, q, Hit::Shot(_))) => f.go(r.inset(-4.0, -4.0).scale(k), (q + 4.0) * k, s.motion.follow(), ms(90)),
            Some((r, q, _)) => f.go(r.scale(k), q * k, s.motion.follow(), ms(90)),
        };
        on(&self.chrome_frame, found.as_ref().filter(|f| f.0).map(|f| &f.1))?;
        on(&self.body_frame, found.as_ref().filter(|f| !f.0).map(|f| &f.1))
    }
    /// Put the caret where the pointer is.
    pub fn point(&mut self, s: &Stage, x: f32, second: bool) {
        let x = self.inside(s, x, 0.0).0 - PAD - 14.0;
        let wide = W - 2.0 * PAD - 28.0;
        let Some(e) = &mut self.draft else { return };
        let same = e.second == second;
        e.second = second;
        if let Some(f) = e.focus() {
            let m = &s.gfx.shared;
            let off = if same { shift(m.measure(&f.before(), 14.0, 400, None).0, wide) } else { 0.0 };
            f.place(m.char_at(&f.text(), 14.0, 400, x + off));
        }
    }
    pub fn scroll(&mut self, s: &Stage, by: f32) -> Result<()> {
        let to = (self.scroll - by).clamp(0.0, (self.tall - self.seen()).max(0.0));
        if to != self.scroll {
            self.scroll = to;
            glide(&self.scroller, 0.0, -(to * s.k()).round(), s.motion.retreat())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_action_survives_the_editor() {
        for text in ["name='A'\nopen='x'", "name='A'\nrun=['wt','a b','']\ngrab='area'", "name='A'\nscript='''\na\nb'''\noutput='copy'", "name='A'\nneeds='git'\nrun=['say \"hi\"']"] {
            let a = Action::parse("a", text).unwrap();
            assert_eq!(Draft::new(Some(&a)).finish().unwrap(), a, "{text}");
        }
    }
    #[test]
    fn a_new_one_has_to_be_complete() {
        let mut d = Draft::new(None);
        assert!(d.finish().is_err());
        d.value = Field::new("ctrl+nonsense");
        d.name = Field::new("Tab");
        d.set(&Hit::Kind(Kind::Keys));
        assert!(d.finish().unwrap_err().contains("nonsense"));
        d.value = Field::new("ctrl+t");
        assert_eq!(d.finish().unwrap().keys.as_deref(), Some("ctrl+t"));
    }
}
