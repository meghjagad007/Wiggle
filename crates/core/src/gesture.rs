//! Tells a wiggle from everything else a hand does with a mouse.
//!
//! The path is cut into strokes at the points where the pointer turns back on itself. A wiggle is a
//! few straight strokes in a row, each roughly opposite to the one before, done quickly. The
//! direction does not matter, and circles, scrolling, and aiming do not count.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sensitivity {
    /// A small shake is enough.
    Light,
    #[default]
    Normal,
    /// Only a determined one counts.
    Firm,
}

struct Limits {
    /// Strokes in a row.
    strokes: usize,
    /// The shortest stroke, in units of 1/96 inch.
    length: f32,
    /// All of it has to happen within this many milliseconds.
    within: u64,
}

impl Sensitivity {
    fn limits(self) -> Limits {
        match self {
            Self::Light => Limits { strokes: 4, length: 45.0, within: 800 },
            Self::Normal => Limits { strokes: 5, length: 70.0, within: 850 },
            Self::Firm => Limits { strokes: 6, length: 110.0, within: 900 },
        }
    }
}

type Point = (f32, f32);
fn minus(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}
fn dot(a: Point, b: Point) -> f32 {
    a.0 * b.0 + a.1 * b.1
}
fn len(a: Point) -> f32 {
    a.0.hypot(a.1)
}

struct Stroke {
    from: Point,
    to: Point,
    began: u64,
}

pub struct Gesture {
    limits: Limits,
    scale: f32,
    strokes: Vec<Stroke>,
    /// Where the current stroke began, and when.
    start: Option<(Point, u64)>,
    /// The furthest it has come, and the distance travelled to get there.
    far: (Point, f32),
    travelled: f32,
    last: Point,
    last_at: u64,
    /// Where the pointer has been lately, for the trail.
    trail: VecDeque<(Point, u64)>,
}

/// How far the pointer has to come back before it counts as turning round.
const TURN: f32 = 9.0;
/// A pause ends whatever was going on.
const PAUSE: u64 = 140;
/// How much longer than the direct way a stroke may be. Half a circle is 1.57.
const BENT: f32 = 1.3;

impl Gesture {
    pub fn new(s: Sensitivity, scale: f32) -> Self {
        Self { limits: s.limits(), scale, strokes: vec![], start: None, far: ((0.0, 0.0), 0.0), travelled: 0.0, last: (0.0, 0.0), last_at: 0, trail: VecDeque::new() }
    }
    pub fn tune(&mut self, s: Sensitivity, scale: f32) {
        *self = Self::new(s, scale);
    }
    pub fn reset(&mut self) {
        self.strokes.clear();
        self.start = None;
    }
    /// The points of the last moments, oldest first.
    pub fn trail(&self) -> impl Iterator<Item = Point> + '_ {
        self.trail.iter().map(|t| t.0)
    }

    /// The pointer is at `x`, `y` (physical pixels) at `now` (milliseconds). Returns the middle of
    /// the wiggle when this completes one.
    pub fn moved(&mut self, x: f32, y: f32, now: u64) -> Option<Point> {
        let p = (x, y);
        if now.saturating_sub(self.last_at) > PAUSE {
            self.reset();
            self.trail.clear();
        }
        self.trail.push_back((p, now));
        while self.trail.front().is_some_and(|t| now - t.1 > 450) {
            self.trail.pop_front();
        }
        let step = len(minus(p, self.last));
        (self.last, self.last_at) = (p, now);
        let Some((from, began)) = self.start else {
            self.begin(p, now);
            return None;
        };
        self.travelled += step;
        let (far, way) = self.far;
        if len(minus(p, from)) >= len(minus(far, from)) {
            self.far = (p, self.travelled);
        } else if len(minus(p, far)) > TURN * self.scale && dot(minus(p, far), minus(far, from)) < 0.0 {
            let stroke = minus(far, from);
            let long = len(stroke);
            let straight = way <= long * BENT;
            let back = self.strokes.last().is_none_or(|b| {
                let b = minus(b.to, b.from);
                dot(b, stroke) < -0.75 * len(b) * long
            });
            if !back || !straight || long < self.limits.length * self.scale {
                self.strokes.clear();
            }
            if straight && long >= self.limits.length * self.scale {
                self.strokes.push(Stroke { from, to: far, began });
            }
            self.start = Some((far, now));
            self.far = (p, len(minus(p, far)));
            self.travelled = self.far.1;
        }
        self.strokes.retain(|s| now - s.began <= self.limits.within);
        // The stroke under way counts as soon as it is long enough.
        let (from, _) = self.start?;
        let (far, way) = self.far;
        let current = len(minus(far, from)) >= self.limits.length * self.scale && way <= len(minus(far, from)) * BENT;
        if current && self.strokes.len() + 1 >= self.limits.strokes {
            let ends: Vec<Point> = self.strokes.iter().flat_map(|s| [s.from, s.to]).collect();
            let n = ends.len() as f32;
            let sum = ends.iter().fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
            self.reset();
            return Some((sum.0 / n, sum.1 / n));
        }
        None
    }

    fn begin(&mut self, p: Point, now: u64) {
        self.start = Some((p, now));
        self.far = (p, 0.0);
        self.travelled = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Follow `f` for `ms`, one sample every 8 ms.
    fn play(s: Sensitivity, ms: u64, f: impl Fn(f32) -> Point) -> Option<(u64, Point)> {
        let mut g = Gesture::new(s, 1.0);
        (0..ms).step_by(8).find_map(|t| {
            let p = f(t as f32 / 1000.0);
            g.moved(p.0, p.1, 1000 + t).map(|c| (t, c))
        })
    }
    fn shake(angle: f32, size: f32, hertz: f32) -> impl Fn(f32) -> Point {
        move |t| {
            let d = size / 2.0 * (t * hertz * std::f32::consts::TAU).sin();
            (500.0 + d * angle.cos(), 400.0 + d * angle.sin())
        }
    }

    #[test]
    fn a_wiggle_counts_in_any_direction() {
        for deg in (0..180).step_by(15) {
            let (t, c) = play(Sensitivity::Normal, 1500, shake((deg as f32).to_radians(), 200.0, 4.0)).unwrap_or_else(|| panic!("{deg}"));
            assert!(t < 800, "{deg}: {t} ms");
            assert!(len(minus(c, (500.0, 400.0))) < 40.0, "{deg}: around the middle, not {c:?}");
        }
    }
    #[test]
    fn one_that_drifts_counts_too() {
        let f = shake(0.1, 220.0, 4.0);
        assert!(play(Sensitivity::Normal, 1500, |t| (f(t).0 + t * 80.0, f(t).1 + t * 60.0)).is_some());
    }
    #[test]
    fn circles_do_not() {
        for hertz in [1.0, 2.0, 4.0] {
            let circle = |t: f32| {
                let (s, c) = (t * hertz * std::f32::consts::TAU).sin_cos();
                (500.0 + 120.0 * c, 400.0 + 120.0 * s)
            };
            assert_eq!(play(Sensitivity::Light, 4000, circle), None);
        }
    }
    #[test]
    fn small_slow_and_plain_movements_do_not() {
        assert_eq!(play(Sensitivity::Normal, 3000, shake(0.0, 30.0, 5.0)), None, "a trembling hand");
        assert_eq!(play(Sensitivity::Normal, 6000, shake(0.0, 300.0, 0.8)), None, "going back and forth to read");
        assert_eq!(play(Sensitivity::Normal, 2000, |t| (t * 900.0, t * 300.0)), None, "a straight line");
        assert_eq!(play(Sensitivity::Normal, 300, shake(0.0, 300.0, 4.0)), None, "there and back once");
    }
    #[test]
    fn firm_needs_more_than_light() {
        let small = || shake(0.0, 80.0, 4.5);
        assert!(play(Sensitivity::Light, 2000, small()).is_some());
        assert!(play(Sensitivity::Firm, 2000, small()).is_none());
        assert!(play(Sensitivity::Firm, 2000, shake(0.0, 260.0, 4.5)).is_some());
    }
    #[test]
    fn a_pause_starts_over() {
        let mut g = Gesture::new(Sensitivity::Normal, 1.0);
        let f = shake(0.0, 200.0, 4.0);
        for t in (0..450).step_by(8) {
            assert!(g.moved(f(t as f32 / 1000.0).0, 400.0, t).is_none());
        }
        for t in (450..800).step_by(8) {
            assert!(g.moved(f(t as f32 / 1000.0).0, 400.0, t + 400).is_none());
        }
    }
}
