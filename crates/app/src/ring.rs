//! The ring around the pointer: actions, and the latest captures below it.
use crate::ui::*;
use smooth_compose::glass::fade;
use smooth_compose::parts::Frame;
use smooth_compose::{Glass, Layer, Shape};
use smooth_motion::Spring;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::time::{Duration, Instant};
use wiggle_core::Action;
use windows::core::*;
use windows::UI::Composition::*;

/// How many fit.
pub const MOST: usize = 12;
const SIZE: f32 = 58.0;
const BIG: f32 = 68.0;
/// Around the pointer nothing is chosen.
const CALM: f32 = 44.0;
const TILE: (f32, f32) = (88.0, 56.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Action(usize),
    Shot(usize),
}

struct Item {
    name: String,
    glass: Glass,
    fill: SpriteVisual,
    inner: ContainerVisual,
    /// Its middle, and the way it leans out when chosen.
    at: (f32, f32),
    out: (f32, f32),
}
struct Shelf {
    glass: Glass,
    tiles: Vec<Rect>,
    frame: Frame,
}
pub struct Ring {
    pub view: ContainerVisual,
    centre: (f32, f32),
    reach: f32,
    items: Vec<Item>,
    label: Glass,
    text: Layer,
    holder: ContainerVisual,
    shelf: Option<Shelf>,
    pub hover: Option<Spot>,
    pub born: Instant,
    pub trail: Trail,
}

impl Ring {
    /// `at` is where the wiggle was, in pixels of the monitor.
    pub fn new(s: &Stage, at: (f32, f32), actions: &[&Action], shots: &[Thumb]) -> Result<Ring> {
        let k = s.k();
        let view = s.container()?;
        s.root.Children()?.InsertAtTop(&view)?;
        let trail = Trail::new(s)?;
        view.Children()?.InsertAtTop(&trail.root)?;
        trail.begin(at.0, at.1, &s.motion)?;

        // All of it has to be on the screen.
        let n = actions.len().min(MOST);
        let reach = if n > 8 { 150.0 } else { 122.0 };
        let (w, h) = s.mon.size();
        let edge = (reach + BIG / 2.0 + 18.0) * k;
        let below = if shots.is_empty() { edge } else { edge + (TILE.1 + 34.0) * k };
        let centre = (at.0.clamp(edge.min(w / 2.0), (w - edge).max(w / 2.0)), at.1.clamp(edge.min(h / 2.0), (h - below).max(h / 2.0)));

        let mut items = vec![];
        for (i, a) in actions.iter().take(n).enumerate() {
            let turn = i as f32 / n as f32 * std::f32::consts::TAU;
            let out = (turn.sin(), -turn.cos());
            let spot = (centre.0 + out.0 * reach * k, centre.1 + out.1 * reach * k);
            let glass = s.glass(&view)?;
            let inner = s.container()?;
            glass.pin(&inner, BIG * k, BIG * k)?;
            let fill = s.sprite(s.strong)?;
            fill.SetSize(v2(BIG * k, BIG * k))?;
            fill.SetOpacity(0.0)?;
            let l = s.gfx.layer()?;
            l.paint(BIG, BIG, k, |p| icon(p, &a.icon, p.area(), 22.0, s.pal.text))?;
            // While it is filled, the sign on it is white in both themes.
            let lit = s.gfx.layer()?;
            lit.paint(BIG, BIG, k, |p| icon(p, &a.icon, p.area(), 22.0, Color::WHITE))?;
            let on = s.container()?;
            on.SetSize(v2(BIG * k, BIG * k))?;
            on.Children()?.InsertAtTop(&l.visual)?;
            fill.Children()?.InsertAtTop(&lit.visual)?;
            on.Children()?.InsertAtTop(&fill)?;
            inner.Children()?.InsertAtTop(&on)?;
            glass.content.Children()?.InsertAtTop(&inner)?;
            glass.move_to(disc(centre, 12.0 * k), None)?;
            glass.show()?;
            // The first ones are faster, so the ring opens like a fan.
            let spring = s.motion.panel().map(|p| Spring::new(p.omega * (1.55 - 0.45 * i as f32 / n as f32), 0.66));
            glass.move_to(disc(spot, SIZE * k), spring)?;
            fade(&glass.root, Some(0.0), 1.0, s.motion.content_in(), Duration::ZERO)?;
            items.push(Item { name: a.name.clone(), glass, fill, inner: on, at: spot, out });
        }

        let label = s.glass(&view)?;
        label.outline(s.pal.accent, 1.5 * k)?;
        let holder = s.container()?;
        label.content.Children()?.InsertAtTop(&holder)?;
        let text = s.gfx.layer()?;
        holder.Children()?.InsertAtTop(&text.visual)?;

        let shelf = if shots.is_empty() { None } else { Some(Shelf::new(s, &view, (centre.0, centre.1 + (reach + BIG / 2.0 + 14.0) * k), shots)?) };
        let mut r = Ring { view, centre, reach, items, label, text, holder, shelf, hover: None, born: Instant::now(), trail };
        r.caption(s, false)?;
        r.label.pop_in(centre, s.motion.popover())?;
        Ok(r)
    }

    fn caption(&mut self, s: &Stage, moving: bool) -> Result<()> {
        let k = s.k();
        let (text, col, digit) = match self.hover {
            Some(Spot::Action(i)) => (self.items[i].name.clone(), s.pal.accent, if i < 9 { format!("{}", i + 1) } else { String::new() }),
            Some(Spot::Shot(_)) => ("Open, or drag it out".into(), s.pal.accent, String::new()),
            None => ("Pick one".into(), s.pal.dim, String::new()),
        };
        let col = if s.pal.dark { col } else { s.pal.text };
        let wide = s.gfx.shared.measure(&text, 15.0, 600, None).0.min(140.0).ceil();
        let more = if digit.is_empty() { 0.0 } else { 18.0 };
        let (w, h) = (wide + more + 34.0, 36.0);
        let area = rect(self.centre.0 - w * k / 2.0, self.centre.1 + 24.0 * k, w * k, h * k);
        self.label.move_to(Shape { rect: area, radius: h * k / 2.0 }, if moving { s.motion.follow() } else { None })?;
        self.text.paint(w, h, k, |p| {
            p.text(&text, rect(17.0, 0.0, wide + 2.0, h), style(15.0, 600, col));
            p.text(&digit, rect(w - 17.0 - 10.0, 0.0, 12.0, h), centred(12.0, 500, s.pal.faint));
        })?;
        self.label.pin(&self.holder, w * k, h * k)
    }

    fn find(&self, x: f32, y: f32, k: f32) -> Option<Spot> {
        if let Some(i) = self.shelf.as_ref().and_then(|s| s.tiles.iter().position(|t| t.inset(-4.0 * k, -6.0 * k).contains(x, y))) {
            return Some(Spot::Shot(i));
        }
        let (dx, dy) = (x - self.centre.0, y - self.centre.1);
        let d = dx.hypot(dy) / k;
        if self.items.is_empty() || !(CALM..self.reach + 62.0).contains(&d) {
            return None;
        }
        // Between the shelf and the ring the lowest action must not light up.
        if self.shelf.as_ref().is_some_and(|s| y > s.glass.target().rect.y) {
            return None;
        }
        let turn = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
        Some(Spot::Action((turn * self.items.len() as f32).round() as usize % self.items.len()))
    }

    /// Returns false when the pointer has left for good.
    pub fn moved(&mut self, s: &Stage, x: f32, y: f32) -> Result<bool> {
        let k = s.k();
        self.trail.to(x, y, &s.motion)?;
        // The hand is still shaking when the ring opens.
        if self.born.elapsed() < ms(260) {
            return Ok(true);
        }
        let now = self.find(x, y, k);
        if now != self.hover {
            let was = std::mem::replace(&mut self.hover, now);
            for (spot, on) in [(was, false), (now, true)] {
                if let Some(Spot::Action(i)) = spot {
                    self.items[i].light(s, on)?;
                }
            }
            if let Some(sh) = &self.shelf {
                match now {
                    Some(Spot::Shot(i)) => sh.frame.go(sh.tiles[i].inset(-2.0 * k, -2.0 * k), 11.0 * k, s.motion.follow(), ms(90))?,
                    _ => sh.frame.hide(ms(90))?,
                }
            }
            self.caption(s, true)?;
        }
        let far = (x - self.centre.0).hypot(y - self.centre.1) / k;
        Ok(far < self.reach + 200.0 || self.born.elapsed() < ms(600))
    }
    /// The pointer is on another screen, or nobody does anything.
    pub fn forgotten(&self, at: (f32, f32), k: f32) -> bool {
        self.born.elapsed() > Duration::from_secs(8) && self.find(at.0, at.1, k).is_none()
    }

    /// All goes back to where it came from; what was chosen lights up once more.
    pub fn leave(&self, s: &Stage) -> Result<()> {
        let k = s.k();
        let out = s.motion.content_out() + ms(60);
        for (i, it) in self.items.iter().enumerate() {
            if self.hover == Some(Spot::Action(i)) {
                it.glass.move_to(disc(it.at, BIG * 1.18 * k), s.motion.follow())?;
            } else {
                it.glass.move_to(disc(self.centre, 14.0 * k), s.motion.retreat())?;
            }
        }
        fade(&self.view, None, 0.0, out, Duration::ZERO)
    }
}

impl Item {
    fn light(&self, s: &Stage, on: bool) -> Result<()> {
        let k = s.k();
        let (d, push) = if on { (BIG, 6.0) } else { (SIZE, 0.0) };
        let at = (self.at.0 + self.out.0 * push * k, self.at.1 + self.out.1 * push * k);
        self.glass.move_to(disc(at, d * k), s.motion.follow())?;
        fade(&self.fill, None, if on { 1.0 } else { 0.0 }, if on { ms(90) } else { ms(160) }, Duration::ZERO)?;
        grow(&self.inner, BIG * k, if on { 1.14 } else { 1.0 }, s.motion.follow())
    }
}

fn disc(at: (f32, f32), d: f32) -> Shape {
    Shape { rect: rect(at.0 - d / 2.0, at.1 - d / 2.0, d, d), radius: d / 2.0 }
}

impl Shelf {
    fn new(s: &Stage, on: &ContainerVisual, top: (f32, f32), shots: &[Thumb]) -> Result<Shelf> {
        let k = s.k();
        let (gap, pad) = (8.0, 9.0);
        let n = shots.len() as f32;
        let (w, h) = (pad * 2.0 + TILE.0 * n + gap * (n - 1.0), pad * 2.0 + TILE.1);
        let area = rect((top.0 - w * k / 2.0).round(), top.1.round(), w * k, h * k);
        let glass = s.glass(on)?;
        let tile = |i: usize| rect(pad + i as f32 * (TILE.0 + gap), pad, TILE.0, TILE.1);
        let l = s.gfx.layer()?;
        l.paint(w, h, k, |p| {
            for (i, t) in shots.iter().enumerate() {
                p.image(&t.pic, tile(i), 9.0, 1.0);
                p.stroke(tile(i), 9.0, 1.0, s.pal.line);
            }
        })?;
        let inner = s.container()?;
        glass.pin(&inner, w * k, h * k)?;
        inner.Children()?.InsertAtTop(&l.visual)?;
        glass.content.Children()?.InsertAtTop(&inner)?;
        let frame = Frame::new(&s.gfx, s.mon.size(), 2.0 * k, s.pal.accent)?;
        glass.above.Children()?.InsertAtTop(&frame.visual)?;
        // It drops down from the ring.
        glass.move_to(Shape { rect: area.offset(0.0, -40.0 * k).center(area.w * 0.5, area.h * 0.7), radius: 18.0 * k }, None)?;
        glass.show()?;
        glass.move_to(Shape { rect: area, radius: 18.0 * k }, s.motion.panel())?;
        fade(&glass.root, Some(0.0), 1.0, s.motion.content_in(), s.motion.popover() / 2)?;
        let tiles = (0..shots.len()).map(|i| tile(i).scale(k).offset(area.x, area.y)).collect();
        Ok(Shelf { glass, tiles, frame })
    }
}
