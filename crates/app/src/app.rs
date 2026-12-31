//! What happens when: from the wiggle to the action and back to nothing.
use crate::card::{Card, Do, Note};
use crate::panel::{Draft, Hit, Page, Panel, COLUMNS};
use crate::ring::{Ring, Spot, MOST};
use crate::select::Select;
use crate::shot::{Picture, Shot};
use crate::sys::{self, Monitor, Target};
use crate::ui::*;
use crate::{acts, clip, field, install, look, shot, win};
use smooth_compose::Bitmap;
use smooth_shapes::{rect, Rect};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use wiggle_core::{Action, Facts, Gesture, Grab, Home, Own};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::ContainerVisual;

/// How many captures the gallery shows.
const GALLERY: usize = 60;
const SHELF: usize = 4;

/// What a chosen part of the screen is for.
enum Use {
    Keep,
    Read,
    Act(Box<Action>),
}
// There is only ever one of it.
#[allow(clippy::large_enum_variant)]
enum Mode {
    Idle,
    Ring(Ring),
    Select(Select, Use),
    Card(Card),
    Note(Note),
    Panel(Box<Panel>),
}
/// Things that let messages in while they last, so they wait until nothing is borrowed.
pub enum After {
    Drag(Vec<PathBuf>),
    Front,
    Quit,
}
/// What the other threads have to say.
enum News {
    Thumb(PathBuf, Picture),
    Said(bool, String),
    Saved(PathBuf, Option<String>),
}

pub struct App {
    h: HWND,
    pub stage: Stage,
    pub home: Home,
    pub gesture: Gesture,
    pub paused: bool,
    mode: Mode,
    /// On their way out.
    leaving: Vec<(ContainerVisual, Instant)>,
    /// The part of the monitor the window lies on, when that is not all of it.
    small: bool,
    pub after: Vec<After>,
    thumbs: Vec<Thumb>,
    asked: Sender<PathBuf>,
    tell: Sender<News>,
    news: Receiver<News>,
    /// Where the wiggle was, on the screen, and what was there.
    at: (i32, i32),
    target: Target,
    /// Who had the keyboard before the panel took it.
    before: HWND,
    pressed: Option<(f32, f32)>,
    last: (i32, i32),
    clicked: Option<(Instant, PathBuf)>,
    pub cursor: Option<HCURSOR>,
    pub shortcut_taken: bool,
}

fn soon(d: Duration) -> Instant {
    Instant::now() + d
}

impl App {
    pub fn new(h: HWND) -> std::result::Result<App, String> {
        let home = Home::open(sys::base()).map_err(|e| format!("{}: {e}", sys::base().display()))?;
        let (x, y) = sys::cursor();
        let mon = Monitor::at(x, y);
        let stage = Stage::new(h, mon, &home.settings).map_err(|e| e.message())?;
        let (tell, news) = channel();
        let (asked, wanted) = channel::<PathBuf>();
        let (id, say) = (h.0 as isize, tell.clone());
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            for f in wanted {
                if let Ok(p) = shot::read(&f, 340) {
                    let _ = say.send(News::Thumb(f, p));
                    win::wake(id);
                }
            }
        });
        let gesture = Gesture::new(home.settings.sensitivity, mon.scale);
        let cursor = pointer(&stage);
        let mut a = App {
            h,
            stage,
            home,
            gesture,
            paused: false,
            mode: Mode::Idle,
            leaving: vec![],
            small: false,
            after: vec![],
            thumbs: vec![],
            asked,
            tell,
            news,
            at: (0, 0),
            target: Target::default(),
            before: HWND::default(),
            pressed: None,
            last: (i32::MIN, 0),
            clicked: None,
            cursor,
            shortcut_taken: false,
        };
        a.look_for_shots(SHELF);
        a.keys();
        Ok(a)
    }

    // ---- the window

    fn cover(&mut self) {
        let r = self.stage.mon.all;
        self.small = false;
        let _ = self.stage.root.SetOffset(v3(0.0, 0.0));
        unsafe {
            let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
    /// Only as large as `a`, so that everything around it can be clicked.
    fn shrink(&mut self, a: Rect) {
        let k = self.stage.k();
        let (w, h) = self.stage.mon.size();
        let a = a.inset(-30.0 * k, -34.0 * k);
        let (l, t) = (a.x.max(0.0).floor(), a.y.max(0.0).floor());
        let (r, b) = (a.right().min(w).ceil(), a.bottom().min(h).ceil());
        self.small = true;
        let _ = self.stage.root.SetOffset(v3(-l, -t));
        let m = self.stage.mon.all;
        unsafe {
            let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), m.left + l as i32, m.top + t as i32, (r - l) as i32, (b - t) as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
    fn hide(&mut self) {
        for (v, _) in self.leaving.drain(..) {
            let _ = self.stage.root.Children().and_then(|c| c.Remove(&v));
        }
        unsafe {
            let _ = ShowWindow(self.h, SW_HIDE);
        }
    }
    /// Stop showing what is shown.
    fn leave(&mut self) {
        let s = &self.stage;
        let (view, time) = match std::mem::replace(&mut self.mode, Mode::Idle) {
            Mode::Idle => return,
            Mode::Ring(r) => {
                let _ = r.leave(s);
                (r.view, ms(200))
            }
            // Nothing between the choice and what comes of it.
            Mode::Select(v, _) => (v.view, Duration::ZERO),
            Mode::Card(c) => (c.view, ms(180)),
            Mode::Note(n) => (n.view, ms(180)),
            Mode::Panel(p) => {
                let _ = p.leave(s);
                win::PANEL.store(false, std::sync::atomic::Ordering::Relaxed);
                unsafe {
                    if GetForegroundWindow() == self.h && IsWindow(Some(self.before)).as_bool() {
                        let _ = SetForegroundWindow(self.before);
                    }
                }
                (p.view, ms(200))
            }
        };
        let time = if s.motion.reduced { Duration::ZERO } else { time };
        if time.is_zero() {
            let _ = s.root.Children().and_then(|c| c.Remove(&view));
        } else {
            let _ = smooth_compose::glass::fade(&view, None, 0.0, time.saturating_sub(ms(40)), Duration::ZERO);
            self.leaving.push((view, soon(time)));
        }
        win::steal(self.h, false);
        self.pressed = None;
    }

    /// Does what is due, and says when to come back.
    pub fn tick(&mut self) -> Option<Duration> {
        let now = Instant::now();
        let root = self.stage.root.Children();
        self.leaving.retain(|(v, t)| {
            let stays = now < *t;
            if !stays {
                let _ = root.as_ref().map(|c| c.Remove(v));
            }
            stays
        });
        let mut next: Vec<Instant> = self.leaving.iter().map(|l| l.1).collect();
        let gone = self.leaving.is_empty();
        let (sx, sy) = sys::cursor();
        let mut area = None;
        let over = match &mut self.mode {
            Mode::Idle => {
                if gone {
                    self.hide();
                }
                false
            }
            Mode::Ring(r) => {
                next.push(now + Duration::from_secs(1));
                let m = self.stage.mon.all;
                r.forgotten(((sx - m.left) as f32, (sy - m.top) as f32), self.stage.k())
            }
            Mode::Card(c) => {
                if now >= c.lands {
                    let _ = c.landed();
                    if gone && !self.small {
                        area = Some(c.area);
                    }
                    if c.hover.is_some() {
                        c.until = c.until.max(now + Duration::from_secs(1));
                    }
                    next.push(c.until);
                } else {
                    next.push(c.lands);
                }
                now >= c.until
            }
            Mode::Note(n) => {
                if gone && !self.small {
                    area = Some(n.area);
                }
                next.push(n.until);
                now >= n.until
            }
            _ => false,
        };
        if let Some(a) = area {
            self.shrink(a);
        }
        if over {
            self.leave();
            next = self.leaving.iter().map(|l| l.1).collect();
            next.push(now);
        }
        next.into_iter().min().map(|t| t.saturating_duration_since(now) + ms(2))
    }

    // ---- captures

    fn dir(&self) -> PathBuf {
        shot::dir(&self.home.settings.captures)
    }
    /// Bring the small pictures up to date; those that are missing arrive later.
    fn look_for_shots(&mut self, most: usize) {
        let files = shot::recent(&self.dir(), most);
        self.thumbs.retain(|t| files.contains(&t.file));
        for f in &files {
            if !self.thumbs.iter().any(|t| t.file == *f) {
                let _ = self.asked.send(f.clone());
            }
        }
        self.sort();
    }
    fn sort(&mut self) {
        let when = |t: &Thumb| std::fs::metadata(&t.file).and_then(|m| m.modified()).ok();
        // One that is still being written is the newest.
        self.thumbs.sort_by_cached_key(|t| std::cmp::Reverse((when(t).is_none(), when(t))));
    }
    pub fn news(&mut self) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Thumb(file, p) => {
                    if !self.thumbs.iter().any(|t| t.file == file) {
                        self.thumbs.push(Thumb { file, pic: Bitmap::new(p.w, p.h, p.bgra) });
                        self.sort();
                    }
                    self.repaint();
                }
                News::Said(good, text) => self.note(good, &text),
                News::Saved(file, Some(e)) => {
                    self.thumbs.retain(|t| t.file != file);
                    self.note(false, &format!("The picture could not be kept: {e}"));
                }
                News::Saved(_, None) => {}
            }
        }
    }
    /// The monitor as it looks without Wiggle on it.
    fn still(&self) -> Result<Shot> {
        unsafe {
            let shown = IsWindowVisible(self.h).as_bool();
            if shown {
                let _ = SetWindowDisplayAffinity(self.h, WDA_EXCLUDEFROMCAPTURE);
                let _ = DwmFlush();
            }
            let s = Shot::take(self.stage.mon.all);
            if shown {
                let _ = SetWindowDisplayAffinity(self.h, WDA_NONE);
            }
            s
        }
    }
    fn here(&mut self) {
        let (x, y) = sys::cursor();
        let mon = Monitor::at(x, y);
        let _ = self.stage.suit(mon, &self.home.settings);
        self.at = (x, y);
    }
    /// The pointer in pixels of the monitor.
    fn local(&self, (x, y): (i32, i32)) -> (f32, f32) {
        ((x - self.stage.mon.all.left) as f32, (y - self.stage.mon.all.top) as f32)
    }

    fn choose(&mut self, what: Use) {
        let still = match self.still() {
            Ok(s) => s,
            Err(e) => return self.note(false, &format!("The screen could not be read: {}", e.message())),
        };
        self.leave();
        let frames: Vec<RECT> = sys::windows(self.h).into_iter().filter_map(|h| sys::intersect(sys::frame(h), self.stage.mon.all)).collect();
        let name = match &what {
            Use::Keep => "Capture",
            Use::Read => "Copy text",
            Use::Act(a) => &a.name,
        };
        match Select::new(&self.stage, still, &frames, name) {
            Ok(mut v) => {
                let (x, y) = self.local(sys::cursor());
                let _ = v.moved(&self.stage, x, y);
                self.mode = Mode::Select(v, what);
                self.cover();
                win::steal(self.h, true);
            }
            Err(e) => self.note(false, &e.message()),
        }
    }
    fn chosen(&mut self, r: Option<RECT>) {
        let Mode::Select(v, _) = &self.mode else { return };
        let got = r.and_then(|r| v.shot.crop(r));
        let Mode::Select(v, what) = std::mem::replace(&mut self.mode, Mode::Idle) else { return };
        // Put back for `leave`, which knows how to end it.
        self.mode = Mode::Select(v, Use::Keep);
        self.leave();
        match got {
            Some(s) => self.finish(s, what),
            None => self.settle(),
        }
    }
    fn finish(&mut self, s: Shot, what: Use) {
        if let Use::Read = what {
            let (tell, id) = (self.tell.clone(), self.h.0 as isize);
            std::thread::spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let said = match look::text(&s) {
                    Ok(t) if t.is_empty() => (false, "There is no text in it".to_string()),
                    Ok(t) => match clip::text(&t) {
                        Ok(()) => (true, format!("Copied “{}”", cut(&t, 60))),
                        Err(e) => (false, e.message()),
                    },
                    Err(e) => (false, format!("The text could not be read: {}", e.message())),
                };
                let _ = tell.send(News::Said(said.0, said.1));
                win::wake(id);
            });
            return self.settle();
        }
        let file = match shot::place(&self.dir()) {
            Ok(f) => f,
            Err(e) => return self.note(false, &format!("{}: {e}", self.dir().display())),
        };
        let small = s.small(900).ok();
        if let Some(t) = s.small(340).ok().map(|p| Thumb { file: file.clone(), pic: Bitmap::new(p.w, p.h, p.bgra) }) {
            self.thumbs.insert(0, t);
        }
        let from = {
            let (x, y) = self.local((s.at.left, s.at.top));
            rect(x, y, s.w as f32, s.h as f32)
        };
        let keep = matches!(what, Use::Keep);
        let (tell, id, to) = (self.tell.clone(), self.h.0 as isize, file.clone());
        let act = match what {
            Use::Act(a) => Some((a, self.facts(Some(&file)))),
            _ => None,
        };
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let done = s.png().map_err(|e| e.message()).and_then(|png| {
                acts::write(&to, &png).map_err(|e| e.to_string())?;
                if keep {
                    clip::image(&s, &png).map_err(|e| e.message())?;
                }
                Ok(())
            });
            let ok = done.is_ok();
            let _ = tell.send(News::Saved(to, done.err()));
            if let Some((a, f)) = act.filter(|_| ok) {
                perform(&a, f, &tell);
            }
            win::wake(id);
        });
        match (keep, small) {
            (true, Some(p)) => {
                self.leave();
                self.cover();
                if let Ok(c) = Card::new(&self.stage, file, Bitmap::new(p.w, p.h, p.bgra), Some(from)) {
                    self.mode = Mode::Card(c);
                }
                self.settle();
            }
            _ => self.settle(),
        }
    }
    /// Look after what is left on the screen.
    fn settle(&mut self) {
        win::timer(self.h, Some(ms(1)));
    }
    fn note(&mut self, good: bool, text: &str) {
        if let Mode::Panel(p) = &mut self.mode {
            p.word = Some(text.into());
            return self.repaint();
        }
        if matches!(self.mode, Mode::Select(..) | Mode::Ring(_)) {
            return;
        }
        self.leave();
        let c = sys::cursor();
        if self.leaving.is_empty() {
            let _ = self.stage.suit(Monitor::at(c.0, c.1), &self.home.settings);
        }
        let (x, y) = self.local(c);
        if let Ok(n) = Note::new(&self.stage, good, &cut(text, 120), (x, y + 44.0 * self.stage.k())) {
            self.cover();
            self.mode = Mode::Note(n);
        }
        self.settle();
    }

    // ---- actions

    fn facts(&self, capture: Option<&Path>) -> Facts {
        let mut f = Facts::default();
        let (date, time, _) = sys::clock();
        f.set("title", self.target.title.as_str());
        f.set("app", self.target.app.as_str());
        f.set("x", self.at.0.to_string());
        f.set("y", self.at.1.to_string());
        f.set("date", date);
        f.set("time", time);
        f.set("home", sys::home().display().to_string());
        f.set("captures", self.dir().display().to_string());
        if let Some(c) = capture {
            f.set("capture", c.display().to_string());
        }
        f
    }
    /// Those on the ring.
    fn offered(&self) -> Vec<Action> {
        let can = |a: &&Action| !self.home.hidden(&a.id) && a.needs.as_ref().is_none_or(|n| sys::find(n, None).is_some());
        self.home.actions.iter().filter(can).take(MOST).cloned().collect()
    }
    pub fn act(&mut self, a: Action) {
        match (a.own, a.grab) {
            (Some(Own::Capture), _) => self.choose(Use::Keep),
            (Some(Own::ReadText), _) => self.choose(Use::Read),
            (Some(Own::Point), _) => self.point(),
            (Some(Own::Gallery), _) => self.panel(Page::Gallery),
            (Some(Own::Settings), _) => self.panel(Page::Actions),
            (None, Grab::Area) => self.choose(Use::Act(a.into())),
            (Some(Own::Screen), _) | (None, Grab::Screen) => match self.still() {
                Ok(s) => {
                    self.leave();
                    self.finish(s, if a.own.is_some() { Use::Keep } else { Use::Act(a.into()) });
                }
                Err(e) => self.note(false, &e.message()),
            },
            (None, Grab::None) => {
                self.leave();
                let (f, tell, id) = (self.facts(None), self.tell.clone(), self.h.0 as isize);
                std::thread::spawn(move || {
                    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                    perform(&a, f, &tell);
                    win::wake(id);
                });
                self.settle();
            }
        }
    }
    /// Collect what is under the pointer, for an agent.
    fn point(&mut self) {
        // The program there is asked what it is, so nothing of ours may be in the way.
        self.leave();
        self.hide();
        let _ = unsafe { DwmFlush() };
        let shot = match self.still().map(|s| s.crop(self.target.frame).unwrap_or(s)) {
            Ok(s) => s,
            Err(e) => return self.note(false, &e.message()),
        };
        let (file, s) = (shot::place(&self.dir()), &self.stage);
        let at = ((self.at.0 - shot.at.left) as f32, (self.at.1 - shot.at.top) as f32);
        let k = s.k();
        let marked = s.gfx.offscreen(shot.w, shot.h, 1.0, |p| {
            p.raw(shot.w, shot.h, &shot.bgra);
            p.circle(at.0, at.1, 26.0 * k, s.strong.alpha(0.16));
            p.arc(at.0, at.1, 26.0 * k, 6.0 * k, 0.0, 1.0, smooth_shapes::color::Color::WHITE.alpha(0.9));
            p.arc(at.0, at.1, 26.0 * k, 3.5 * k, 0.0, 1.0, s.strong);
            p.circle(at.0, at.1, 3.0 * k, s.strong);
        });
        let (file, bgra) = match (file, marked) {
            (Ok(f), Ok(m)) => (f, m),
            (Err(e), _) => return self.note(false, &e.to_string()),
            (_, Err(e)) => return self.note(false, &e.message()),
        };
        let (tell, id, target, place) = (self.tell.clone(), self.h.0 as isize, self.target.clone(), self.at);
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let e = look::element(place.0, place.1);
            let done = shot::encode(shot.w, shot.h, &bgra).map_err(|e| e.message()).and_then(|png| {
                acts::write(&file, &png).map_err(|e| e.to_string())?;
                let path = file.display().to_string();
                let text = look::describe(&target, e.as_ref(), place, &path);
                let json = serde_json::json!({ "capture": path, "text": text });
                std::fs::write(sys::base().join("pointed.json"), json.to_string()).map_err(|e| e.to_string())?;
                clip::text(&text).map_err(|e| e.message())
            });
            let _ = tell.send(match done {
                Ok(()) => News::Said(true, "Ready to paste to your agent".into()),
                Err(e) => News::Said(false, e),
            });
            win::wake(id);
        });
    }

    /// The ring, around the pointer. `at` is the middle of the wiggle.
    pub fn open(&mut self, at: Option<(f32, f32)>) {
        if matches!(self.mode, Mode::Ring(_) | Mode::Select(..) | Mode::Panel(_)) {
            return;
        }
        self.home.refresh();
        self.leave();
        self.here();
        if let Some((x, y)) = at {
            self.at = (x as i32, y as i32);
        }
        self.target = sys::target(self.at.0, self.at.1, self.h);
        let actions = self.offered();
        let shots: Vec<Thumb> = self.thumbs.iter().take(SHELF).cloned().collect();
        let made = Ring::new(&self.stage, self.local(self.at), &actions.iter().collect::<Vec<_>>(), &shots);
        let Ok(mut r) = made else { return };
        // The way the pointer came lights up.
        if !self.stage.motion.reduced {
            let way: Vec<(f32, f32)> = self.gesture.trail().collect();
            let n = way.len();
            for (i, p) in way.into_iter().enumerate() {
                let p = self.local((p.0 as i32, p.1 as i32));
                let _ = r.trail.stamp(p.0, p.1, ms(180 + 420 * i as u64 / n.max(1) as u64));
            }
        }
        self.mode = Mode::Ring(r);
        self.cover();
        win::steal(self.h, true);
        self.look_for_shots(SHELF);
        self.settle();
    }
    pub fn panel(&mut self, page: Page) {
        if let Mode::Panel(p) = &mut self.mode {
            let _ = p.go(&self.stage, page);
            return self.repaint();
        }
        self.home.refresh();
        let was_idle = matches!(self.mode, Mode::Idle);
        self.leave();
        if was_idle {
            self.here();
        }
        self.look_for_shots(GALLERY);
        let from = self.local(sys::cursor());
        let Ok(p) = Panel::new(&self.stage, from, page) else { return };
        self.before = unsafe { GetForegroundWindow() };
        self.mode = Mode::Panel(Box::new(p));
        win::PANEL.store(true, std::sync::atomic::Ordering::Relaxed);
        self.repaint();
        self.cover();
        self.after.push(After::Front);
        self.settle();
    }
    fn repaint(&mut self) {
        if let Mode::Panel(p) = &mut self.mode {
            let _ = p.paint(&self.stage, &self.home, &self.thumbs, install::starts());
            // What is under the pointer may have another size now, or be something else.
            let (x, y) = self.local(sys::cursor());
            if let Mode::Panel(p) = &mut self.mode {
                let _ = p.moved(&self.stage, x, y);
            }
        }
    }
    pub fn command(&mut self, c: &str) {
        match c {
            "open" => self.open(None),
            "gallery" => self.panel(Page::Gallery),
            "settings" => self.panel(Page::Actions),
            "pause" => self.paused = !self.paused,
            "quit" => self.after.push(After::Quit),
            other => {
                let id = other.strip_prefix("run:").unwrap_or(other);
                self.home.refresh();
                match self.home.actions.iter().find(|a| a.id == id).cloned() {
                    Some(a) => {
                        self.leave();
                        self.here();
                        self.target = sys::target(self.at.0, self.at.1, self.h);
                        self.act(a);
                    }
                    None => self.note(false, &format!("There is no action called “{id}”")),
                }
            }
        }
    }
    /// Register the shortcut from the settings.
    fn keys(&mut self) {
        self.shortcut_taken = !win::shortcut(self.h, &self.home.settings.shortcut);
    }

    // ---- the mouse and the keyboard

    /// The mouse was moved, wherever it is.
    pub fn sensed(&mut self, now: u64) {
        let p = sys::cursor();
        if let Mode::Ring(_) = self.mode {
            return self.moved();
        }
        if self.paused || matches!(self.mode, Mode::Select(..) | Mode::Panel(_)) {
            return;
        }
        // Dragging something about is not wiggling.
        let held = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|b| unsafe { GetAsyncKeyState(b.0 as i32) } < 0);
        if held {
            return self.gesture.reset();
        }
        if let Some(mid) = self.gesture.moved(p.0 as f32, p.1 as f32, now) {
            if !(self.home.settings.quiet_in_fullscreen && sys::busy()) {
                self.open(Some(mid));
            }
        }
    }
    pub fn moved(&mut self) {
        let p = sys::cursor();
        if p == self.last {
            return;
        }
        self.last = p;
        let (x, y) = self.local(p);
        let s = &self.stage;
        let far = |from: Option<(f32, f32)>| from.is_some_and(|f| (f.0 - x).hypot(f.1 - y) > 6.0 * s.k());
        let mut drag = None;
        match &mut self.mode {
            Mode::Ring(r) => {
                let stays = r.moved(s, x, y).unwrap_or(false);
                if let (true, Some(Spot::Shot(i))) = (far(self.pressed), r.hover) {
                    drag = self.thumbs.get(i).map(|t| vec![t.file.clone()]);
                } else if !stays {
                    self.leave();
                    self.settle();
                }
            }
            Mode::Select(v, _) => _ = v.moved(s, x, y),
            Mode::Card(c) => {
                if far(self.pressed) && c.hover == Some(Do::Picture) {
                    drag = Some(vec![c.file.clone()]);
                } else {
                    let _ = c.moved(s, x, y);
                }
            }
            Mode::Panel(p) => {
                if far(self.pressed) {
                    if let Some(Hit::Shot(i)) = p.hover {
                        if let Some(t) = self.thumbs.get(i) {
                            drag = Some(if p.chosen.contains(&t.file) { p.chosen.iter().cloned().collect() } else { vec![t.file.clone()] });
                        }
                    }
                }
                if drag.is_none() {
                    let _ = p.moved(s, x, y);
                }
            }
            _ => {}
        }
        if let Some(files) = drag {
            self.pressed = None;
            self.leave();
            self.hide();
            self.after.push(After::Drag(files));
        }
    }
    pub fn press(&mut self) {
        let (x, y) = self.local(sys::cursor());
        self.last = (i32::MIN, 0);
        self.moved();
        self.pressed = Some((x, y));
        match &mut self.mode {
            Mode::Select(v, _) => v.press(x, y),
            Mode::Card(c) => _ = c.press(&self.stage, true),
            _ => {}
        }
    }
    pub fn release(&mut self) {
        let (x, y) = self.local(sys::cursor());
        let Some(_) = self.pressed.take() else { return };
        match &mut self.mode {
            Mode::Ring(r) => match r.hover {
                Some(Spot::Action(i)) => self.pick(i),
                Some(Spot::Shot(i)) => {
                    let file = self.thumbs.get(i).map(|t| t.file.clone());
                    self.leave();
                    self.settle();
                    if let Some(f) = file {
                        self.open_file(&f);
                    }
                }
                // Clicks that come right after a wiggle were not meant for the ring.
                None => {
                    self.leave();
                    self.settle();
                }
            },
            Mode::Select(v, _) => {
                let r = v.release(x, y);
                if r.is_some() {
                    self.chosen(r);
                }
            }
            Mode::Card(c) => {
                let _ = c.press(&self.stage, false);
                if let Some(d) = c.hover {
                    let file = c.file.clone();
                    self.on_card(d, file);
                }
            }
            Mode::Panel(p) => {
                let hit = p.hit(&self.stage, x, y);
                if let Some(h) = hit {
                    if matches!(h, Hit::Name | Hit::Value) {
                        p.point(&self.stage, x, h == Hit::Value);
                    }
                    self.on_panel(h);
                } else if !p.contains(x, y) {
                    self.leave();
                    self.settle();
                }
            }
            _ => {}
        }
    }
    fn pick(&mut self, i: usize) {
        if let Some(a) = self.offered().get(i).cloned() {
            if let Mode::Ring(r) = &mut self.mode {
                r.hover = Some(Spot::Action(i));
            }
            self.act(a);
        }
    }
    fn open_file(&mut self, f: &Path) {
        if let Err(e) = sys::open(&f.display().to_string()) {
            self.note(false, &e.message());
        }
    }
    fn on_card(&mut self, d: Do, file: PathBuf) {
        self.leave();
        self.settle();
        match d {
            Do::Picture | Do::Open => self.open_file(&file),
            Do::Copy => self.copy(&[file]),
            Do::Path => self.copy_paths(&[file]),
            Do::Delete => self.delete(&[file]),
        }
    }
    /// One as a picture, several as files.
    fn copy(&mut self, files: &[PathBuf]) {
        let done = match files {
            [one] => shot::read(one, u32::MAX).and_then(|p| {
                let s = Shot { at: RECT::default(), w: p.w, h: p.h, bgra: p.bgra };
                clip::image(&s, &s.png()?)
            }),
            many => clip::files(many),
        };
        self.said(done, if files.len() == 1 { "Copied" } else { "Files copied" });
    }
    fn copy_paths(&mut self, files: &[PathBuf]) {
        let list: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
        let done = clip::text(&list.join("\n"));
        self.said(done, if files.len() == 1 { "Path copied" } else { "Paths copied" });
    }
    fn said(&mut self, done: Result<()>, text: &str) {
        match done {
            Ok(()) => self.note(true, text),
            Err(e) => self.note(false, &e.message()),
        }
    }
    fn delete(&mut self, files: &[PathBuf]) {
        if sys::recycle(files) {
            self.thumbs.retain(|t| !files.contains(&t.file));
            if let Mode::Panel(p) = &mut self.mode {
                p.chosen.clear();
            }
            self.note(true, if files.len() == 1 { "In the recycle bin" } else { "All in the recycle bin" });
        } else {
            self.note(false, "It could not be deleted");
        }
    }

    fn on_panel(&mut self, h: Hit) {
        let Mode::Panel(p) = &mut self.mode else { return };
        let files: Vec<PathBuf> = p.chosen.iter().cloned().collect();
        p.word = None;
        if h != Hit::Remove {
            if let Some(d) = &mut p.draft {
                d.sure = false;
            }
        }
        let mut save = false;
        let mut failed = None;
        match h {
            Hit::Close => {
                self.leave();
                return self.settle();
            }
            Hit::Tab(page) => _ = p.go(&self.stage, page),
            Hit::Shot(i) => {
                let Some(f) = self.thumbs.get(i).map(|t| t.file.clone()) else { return };
                let twice = self.clicked.take().is_some_and(|(t, was)| was == f && t.elapsed() < Duration::from_millis(unsafe { GetDoubleClickTime() } as u64));
                if twice {
                    p.chosen.insert(f.clone());
                    self.repaint();
                    return self.open_file(&f);
                }
                if !p.chosen.remove(&f) {
                    p.chosen.insert(f.clone());
                }
                self.clicked = Some((Instant::now(), f));
            }
            Hit::CopyShots => return self.copy(&files),
            Hit::CopyPaths => return self.copy_paths(&files),
            Hit::OpenShot => return files.first().into_iter().for_each(|f| self.open_file(f)),
            Hit::ShowShot => return files.first().into_iter().for_each(|f| sys::reveal(f)),
            Hit::DeleteShots => return self.delete(&files),
            Hit::Toggle(id) => failed = self.home.toggle(&id).err(),
            Hit::Up(i) | Hit::Down(i) => {
                let to = if matches!(h, Hit::Up(_)) { i.saturating_sub(1) } else { i + 1 };
                if let Some(id) = self.home.actions.get(i).map(|a| a.id.clone()) {
                    failed = self.home.shift(&id, to).err();
                }
            }
            Hit::New | Hit::Edit(_) => {
                let a = if let Hit::Edit(id) = &h { self.home.actions.iter().find(|a| a.id == *id) } else { None };
                p.draft = Some(Draft::new(a));
                let _ = p.go(&self.stage, Page::Edit);
            }
            Hit::Kind(_) | Hit::Grab(_) | Hit::Output(_) | Hit::Icon(_) => {
                if let Some(d) = &mut p.draft {
                    d.set(&h);
                    d.error = None;
                }
            }
            Hit::Name | Hit::Value => {}
            Hit::Save => {
                let Some(d) = &mut p.draft else { return };
                match d.finish() {
                    Ok(a) => match self.home.put(&a) {
                        Ok(_) => {
                            p.draft = None;
                            let _ = p.go(&self.stage, Page::Actions);
                        }
                        Err(e) => d.error = Some(e.to_string()),
                    },
                    Err(e) => d.error = Some(e),
                }
            }
            Hit::Cancel => {
                p.draft = None;
                let _ = p.go(&self.stage, Page::Actions);
            }
            Hit::EditFile => {
                let file = p.draft.as_ref().and_then(|d| d.file().cloned());
                self.leave();
                self.settle();
                if let Some(f) = file {
                    if std::process::Command::new(sys::system("notepad.exe")).arg(&f).spawn().is_err() {
                        sys::reveal(&f);
                    }
                }
                return;
            }
            Hit::Remove => {
                let Some(d) = &mut p.draft else { return };
                if !std::mem::replace(&mut d.sure, true) {
                    return self.repaint();
                }
                // A plugin goes with its folder.
                let file = d.file().map(|f| if f.ends_with("action.toml") { f.parent().unwrap_or(f).to_path_buf() } else { f.clone() });
                if file.is_some_and(|f| sys::recycle(&[f])) {
                    p.draft = None;
                    let _ = p.go(&self.stage, Page::Actions);
                    p.word = Some("In the recycle bin".into());
                    self.home.refresh();
                } else {
                    d.error = Some("It could not be deleted".into());
                }
            }
            Hit::Sensitivity(v) => (self.home.settings.sensitivity, save) = (v, true),
            Hit::Theme(v) => (self.home.settings.theme, save) = (v, true),
            Hit::Accent(v) => (self.home.settings.accent, save) = (v.into(), true),
            Hit::Quiet => (self.home.settings.quiet_in_fullscreen, save) = (!self.home.settings.quiet_in_fullscreen, true),
            Hit::Shortcut => {
                p.listening = !p.listening;
                // Or it would open the ring instead of being heard.
                win::shortcut(self.h, "");
                if !p.listening {
                    self.keys();
                }
            }
            Hit::Autostart => {
                if let Err(e) = install::start_with_windows(!install::starts()) {
                    p.word = Some(e.message());
                }
            }
            Hit::Folder => sys::open(&self.home.dir.join("actions").display().to_string()).unwrap_or_default(),
            Hit::Pictures => {
                let d = self.dir();
                let _ = std::fs::create_dir_all(&d);
                sys::open(&d.display().to_string()).unwrap_or_default();
            }
            Hit::Connect => {
                let done = clip::text(&format!("claude mcp add wiggle --scope user -- \"{}\" mcp", install::exe().display()));
                return self.said(done, "Copied. Run it in a terminal, and Claude Code can see your captures.");
            }
        }
        if save {
            failed = self.home.save().err();
            self.restyle();
        }
        if let (Some(e), Mode::Panel(p)) = (failed, &mut self.mode) {
            p.word = Some(format!("That could not be saved: {e}"));
        }
        self.repaint();
    }
    /// New colours need new glass.
    fn restyle(&mut self) {
        self.gesture.tune(self.home.settings.sensitivity, self.stage.k());
        let old = (self.stage.pal, self.stage.strong);
        let mon = self.stage.mon;
        let _ = self.stage.suit(mon, &self.home.settings);
        if old == (self.stage.pal, self.stage.strong) {
            return;
        }
        self.cursor = pointer(&self.stage);
        if let Mode::Panel(p) = &mut self.mode {
            let _ = p.restyle(&self.stage);
        }
    }

    pub fn wheel(&mut self, by: f32) {
        if let Mode::Panel(p) = &mut self.mode {
            let _ = p.scroll(&self.stage, by * 120.0);
            self.last = (i32::MIN, 0);
            self.moved();
        }
    }
    /// A digit chooses from the ring.
    pub fn digit(&mut self, i: usize) {
        if let Mode::Ring(_) = &self.mode {
            self.pick(i);
        }
    }
    pub fn escape(&mut self) {
        match &mut self.mode {
            Mode::Panel(p) if p.page == Page::Edit => self.on_panel(Hit::Cancel),
            _ => {
                self.leave();
                self.settle();
            }
        }
    }
    pub fn enter(&mut self) {
        if let Mode::Select(v, _) = &self.mode {
            let all = v.everything();
            self.chosen(Some(all));
        }
    }
    pub fn key(&mut self, vk: u16) {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
        let Mode::Panel(p) = &mut self.mode else { return };
        if p.listening {
            if vk == VK_ESCAPE.0 || vk == VK_BACK.0 {
                p.listening = false;
                if vk == VK_BACK.0 {
                    self.home.settings.shortcut.clear();
                    let _ = self.home.save();
                }
                self.keys();
            } else if let Some(c) = field::chord(vk, ctrl, shift, alt) {
                p.listening = false;
                self.home.settings.shortcut = c;
                let _ = self.home.save();
                self.keys();
                if self.shortcut_taken {
                    if let Mode::Panel(p) = &mut self.mode {
                        p.word = Some("Another program already uses these keys.".into());
                    }
                }
            }
            return self.repaint();
        }
        match (VIRTUAL_KEY(vk), p.page) {
            (VK_ESCAPE, _) => return self.escape(),
            (VK_RETURN, Page::Edit) => return self.on_panel(Hit::Save),
            (VK_TAB, Page::Edit) => {
                if let Some(d) = &mut p.draft {
                    d.second = !d.second;
                }
            }
            (_, Page::Edit) => {
                if let Some(f) = p.draft.as_mut().and_then(Draft::focus) {
                    if !f.key(vk, ctrl && !alt) {
                        return;
                    }
                }
            }
            (VK_TAB, page) => {
                let all = [Page::Gallery, Page::Actions, Page::Settings];
                let i = all.iter().position(|a| *a == page).unwrap_or(0);
                return self.on_panel(Hit::Tab(all[(i + if shift { 2 } else { 1 }) % 3]));
            }
            (VK_C, Page::Gallery) if ctrl && !p.chosen.is_empty() => return self.on_panel(if shift { Hit::CopyPaths } else { Hit::CopyShots }),
            (VK_DELETE, Page::Gallery) if !p.chosen.is_empty() => return self.on_panel(Hit::DeleteShots),
            (VK_RETURN, Page::Gallery) if p.chosen.len() == 1 => return self.on_panel(Hit::OpenShot),
            (VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN, Page::Gallery) if !self.thumbs.is_empty() => {
                // Without a choice it begins at the newest.
                let n = self.thumbs.len() - 1;
                let to = match self.thumbs.iter().position(|t| p.chosen.contains(&t.file)) {
                    None => 0,
                    Some(i) => match VIRTUAL_KEY(vk) {
                        VK_LEFT => i.saturating_sub(1),
                        VK_RIGHT => (i + 1).min(n),
                        VK_UP => i.checked_sub(COLUMNS).unwrap_or(i),
                        _ => (i + COLUMNS).min(n),
                    },
                };
                p.chosen = [self.thumbs[to].file.clone()].into();
            }
            _ => return,
        }
        self.repaint();
    }
    pub fn typed(&mut self, c: u16) {
        let Mode::Panel(p) = &mut self.mode else { return };
        let Some(c) = char::from_u32(c as u32).filter(|c| !c.is_control()) else { return };
        if p.page != Page::Edit {
            return;
        }
        if let Some(d) = &mut p.draft {
            d.error = None;
            if let Some(f) = d.focus() {
                f.insert(c.encode_utf8(&mut [0; 4]));
            }
        }
        self.repaint();
    }
    /// Somebody else has the keyboard now.
    pub fn lost(&mut self) {
        if let Mode::Panel(_) = self.mode {
            self.leave();
            self.settle();
        }
    }
    /// Crosshairs to choose with, the arrow of the ring, or what is usual.
    pub fn sign(&self) -> Option<HCURSOR> {
        unsafe {
            match &self.mode {
                Mode::Ring(_) => self.cursor,
                Mode::Select(..) => LoadCursorW(None, IDC_CROSS).ok(),
                Mode::Panel(p) if matches!(p.hover, Some(Hit::Name | Hit::Value)) => LoadCursorW(None, IDC_IBEAM).ok(),
                Mode::Panel(p) if p.hover.is_some() => LoadCursorW(None, IDC_HAND).ok(),
                Mode::Card(c) if c.hover.is_some() => LoadCursorW(None, IDC_HAND).ok(),
                _ => LoadCursorW(None, IDC_ARROW).ok(),
            }
        }
    }
    /// Screens came or went.
    pub fn display(&mut self) {
        self.leave();
        self.hide();
        self.here();
        self.gesture.tune(self.home.settings.sensitivity, self.stage.k());
    }
}

fn cut(t: &str, most: usize) -> String {
    let line = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        line
    } else {
        line.chars().take(most).collect::<String>() + "…"
    }
}

/// Collect what else the action needs, and do it. Away from the window's thread.
fn perform(a: &Action, mut f: Facts, tell: &Sender<News>) {
    if a.wants("clipboard") {
        f.set("clipboard", clip::read().unwrap_or_default());
    }
    if a.wants("selection") {
        let s = acts::selection();
        if s.is_empty() {
            let _ = tell.send(News::Said(false, "Mark some text first".into()));
            return;
        }
        f.set("selection", s);
    }
    let _ = match acts::run(a, &f) {
        Ok(None) => Ok(()),
        Ok(Some(t)) => tell.send(News::Said(true, t)),
        Err(e) => tell.send(News::Said(false, format!("{}: {e}", a.name))),
    };
}
