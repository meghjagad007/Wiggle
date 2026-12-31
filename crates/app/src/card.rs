//! What was just captured, waiting in the corner for a moment to be used.
use crate::ui::*;
use smooth_compose::glass::fade;
use smooth_compose::parts::Frame;
use smooth_compose::{Bitmap, Glass, Shape};
use smooth_shapes::{rect, Rect};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Picture,
    Copy,
    Path,
    Open,
    Delete,
}
const BUTTONS: [(Do, &str, &str); 4] = [(Do::Copy, "copy", "Copy"), (Do::Path, "link", "Path"), (Do::Open, "gallery", "Open"), (Do::Delete, "E74D", "Delete")];

pub struct Card {
    pub view: ContainerVisual,
    pub file: PathBuf,
    pub area: Rect,
    glass: Glass,
    hits: Vec<(Rect, Do)>,
    frame: Frame,
    pub hover: Option<Do>,
    /// When it goes away, unless the pointer is on it.
    pub until: Instant,
    /// Until then the picture is on its way here.
    pub lands: Instant,
    flying: Option<ContainerVisual>,
}
const W: f32 = 292.0;
const PAD: f32 = 10.0;

impl Card {
    /// `from` is where on the monitor the picture was taken.
    pub fn new(s: &Stage, file: PathBuf, pic: Rc<Bitmap>, from: Option<Rect>) -> Result<Card> {
        let k = s.k();
        let view = s.container()?;
        s.root.Children()?.InsertAtTop(&view)?;
        let inner = W - 2.0 * PAD;
        let tall = (pic.h as f32 / pic.w as f32 * inner).clamp(70.0, 190.0);
        let h = PAD + tall + 8.0 + 34.0 + PAD;
        let (m, work) = (s.mon.all, s.mon.work);
        let right = (work.right - m.left) as f32;
        let bottom = (work.bottom - m.top) as f32;
        let area = rect((right - (W + 24.0) * k).round(), (bottom - (h + 24.0) * k).round(), W * k, h * k);
        let glass = s.glass(&view)?;
        glass.set_anchor(1.0, 1.0)?;
        glass.move_to(Shape { rect: area, radius: 20.0 * k }, None)?;
        let place = rect(PAD, PAD, inner, tall);
        let row = rect(PAD, PAD + tall + 8.0, inner, 34.0).columns(4, 4.0);
        let l = s.gfx.layer()?;
        l.paint(W, h, k, |p| {
            p.fill(place, 12.0, s.pal.well);
            // A picture of an odd shape is shown whole.
            let shape = pic.w as f32 / pic.h as f32;
            if (shape - inner / tall).abs() < 0.02 {
                p.image(&pic, place, 12.0, 1.0);
            } else {
                p.image_fit(&pic, place.inset(4.0, 4.0), 1.0);
            }
            p.stroke(place, 12.0, 1.0, s.pal.line);
            for (r, (_, sign, name)) in row.iter().zip(BUTTONS) {
                let wide = p.measure(name, 12.5, 500) + 20.0;
                let x = r.cx() - wide / 2.0;
                icon(p, sign, rect(x, r.y, 14.0, r.h), 13.0, s.pal.text);
                p.text(name, rect(x + 20.0, r.y, wide, r.h), style(12.5, 500, s.pal.text));
            }
        })?;
        l.visual.SetOffset(v3(area.x, area.y))?;
        let frame = Frame::new(&s.gfx, s.mon.size(), 0.0, s.pal.track)?;
        glass.content.Children()?.InsertAtTop(&frame.visual)?;
        glass.content.Children()?.InsertAtTop(&l.visual)?;
        let on = |r: Rect| r.scale(k).offset(area.x, area.y);
        let mut hits: Vec<(Rect, Do)> = row.iter().zip(BUTTONS).map(|(r, b)| (on(*r), b.0)).collect();
        hits.push((on(place), Do::Picture));

        let now = Instant::now();
        let time = from.map_or(Duration::ZERO, |_| s.motion.flight());
        let mut flying = None;
        if let Some(f) = from.filter(|_| !time.is_zero()) {
            let to = on(place);
            // It lands as large as it is in the card, in its own shape.
            let q = (to.w / f.w).min(to.h / f.h);
            let to = to.center(f.w * q, f.h * q);
            let v = smooth_compose::play::fly(&s.gfx, &pic, k, f, to, 12.0 * k, false, time)?;
            view.Children()?.InsertAtTop(&v)?;
            flying = Some(v);
        }
        glass.show()?;
        fade(&glass.root, Some(0.0), 1.0, s.motion.popover(), time.mul_f32(0.55))?;
        Ok(Card { view, file, area, glass, hits, frame, hover: None, until: now + time + Duration::from_secs(6), lands: now + time, flying })
    }
    /// The picture is there; from now on the card is all there is.
    pub fn landed(&mut self) -> Result<bool> {
        match self.flying.take() {
            Some(f) => self.view.Children()?.Remove(&f).map(|_| true),
            None => Ok(false),
        }
    }
    pub fn moved(&mut self, s: &Stage, x: f32, y: f32) -> Result<()> {
        self.hover = self.hits.iter().find(|h| h.0.contains(x, y)).map(|h| h.1);
        let k = s.k();
        match self.hits.iter().find(|h| Some(h.1) == self.hover && h.1 != Do::Picture) {
            Some((r, _)) => self.frame.go(*r, 10.0 * k, s.motion.follow(), ms(90))?,
            None => self.frame.hide(ms(90))?,
        }
        if self.area.contains(x, y) {
            self.until = Instant::now() + Duration::from_secs(3);
        }
        Ok(())
    }
    pub fn press(&self, s: &Stage, down: bool) -> Result<()> {
        self.glass.press(down, s.motion.follow())
    }
}

/// A line of text that says how something went.
pub struct Note {
    pub view: ContainerVisual,
    pub area: Rect,
    pub until: Instant,
    _pill: Pill,
}
impl Note {
    pub fn new(s: &Stage, good: bool, text: &str, at: (f32, f32)) -> Result<Note> {
        let view = s.container()?;
        s.root.Children()?.InsertAtTop(&view)?;
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let pill = Pill::new(s, &view, if good { "E73E" } else { "E783" }, &line, at)?;
        if !good {
            pill.glass.outline(s.pal.bad, 1.5 * s.k())?;
        }
        let long = Duration::from_millis(1400 + (line.len() as u64 * 28).min(4000));
        Ok(Note { view, area: pill.area, until: Instant::now() + long, _pill: pill })
    }
}
