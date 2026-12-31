//! Choosing a part of a still picture of the screen: drag a box, or click a window.
use crate::shot::Shot;
use crate::ui::*;
use smooth_compose::glass::{fade, go};
use smooth_compose::Layer;
use smooth_motion::Spring;
use smooth_shapes::color::Color;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::RECT;
use windows::UI::Composition::*;

pub struct Select {
    pub view: ContainerVisual,
    pub shot: Shot,
    /// Windows on it, front to back, in pixels of the monitor.
    frames: Vec<RECT>,
    props: CompositionPropertySet,
    size: Layer,
    down: Option<(f32, f32)>,
    /// Left, top, right, bottom.
    pub area: [f32; 4],
    drawn: bool,
    hint: Pill,
}
const SIDES: [&HSTRING; 4] = [h!("l"), h!("t"), h!("r"), h!("b")];

impl Select {
    pub fn new(s: &Stage, shot: Shot, windows: &[RECT], what: &str) -> Result<Select> {
        let c = &s.gfx.compositor;
        let (k, (w, h)) = (s.k(), s.mon.size());
        let view = s.container()?;
        s.root.Children()?.InsertAtTop(&view)?;
        let still = s.gfx.layer()?;
        still.paint(w, h, 1.0, |p| p.raw(shot.w, shot.h, &shot.bgra))?;
        view.Children()?.InsertAtTop(&still.visual)?;

        let props = c.CreatePropertySet()?;
        for (n, v) in SIDES.iter().zip([0.0, 0.0, w, h]) {
            props.InsertScalar(n, v)?;
        }
        let expr = |e: String| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("a"), &props)?;
            Ok(x)
        };
        // Four dark pieces around what is chosen.
        let dark = s.container()?;
        for (at, size) in [
            ("Vector3(0, 0, 0)".into(), format!("Vector2({w}, a.t)")),
            ("Vector3(0, a.b, 0)".into(), format!("Vector2({w}, Max({h} - a.b, 0))")),
            ("Vector3(0, a.t, 0)".into(), "Vector2(a.l, Max(a.b - a.t, 0))".into()),
            ("Vector3(a.r, a.t, 0)".to_string(), format!("Vector2(Max({w} - a.r, 0), Max(a.b - a.t, 0))")),
        ] {
            let v = s.sprite(Color::BLACK.alpha(0.46))?;
            v.StartAnimation(h!("Offset"), &expr(at)?)?;
            v.StartAnimation(h!("Size"), &expr(size)?)?;
            dark.Children()?.InsertAtTop(&v)?;
        }
        view.Children()?.InsertAtTop(&dark)?;
        fade(&dark, Some(0.0), 1.0, s.motion.content_in(), Duration::ZERO)?;
        let line = c.CreateShapeVisual()?;
        line.SetSize(v2(w, h))?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.SetCornerRadius(v2(3.0 * k, 3.0 * k))?;
        geo.StartAnimation(h!("Offset"), &expr("Vector2(a.l, a.t)".into())?)?;
        geo.StartAnimation(h!("Size"), &expr("Vector2(Max(a.r - a.l, 0), Max(a.b - a.t, 0))".into())?)?;
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        shape.SetStrokeThickness(2.0 * k)?;
        shape.SetStrokeBrush(&c.CreateColorBrushWithColor(smooth_compose::glass::ui_color(s.pal.accent))?)?;
        line.Shapes()?.Append(&shape)?;
        view.Children()?.InsertAtTop(&line)?;
        let size = s.gfx.layer()?;
        view.Children()?.InsertAtTop(&size.visual)?;
        let hint = Pill::new(s, &view, "crop", &format!("{what}: drag a box, click a window, or press Enter for the whole screen"), (w / 2.0, 44.0 * k))?;

        let (ox, oy) = (shot.at.left, shot.at.top);
        let frames = windows.iter().map(|r| RECT { left: r.left - ox, top: r.top - oy, right: r.right - ox, bottom: r.bottom - oy }).collect();
        Ok(Select { view, shot, frames, props, size, down: None, area: [0.0, 0.0, w, h], drawn: false, hint })
    }
    fn set(&mut self, a: [f32; 4], on: Option<Spring>) -> Result<()> {
        if a == self.area {
            return Ok(());
        }
        self.area = a;
        SIDES.iter().zip(a).try_for_each(|(n, v)| go(&self.props, n, None, v, on, Duration::ZERO))
    }
    fn under(&self, x: f32, y: f32) -> [f32; 4] {
        let (w, h) = (self.shot.w as f32, self.shot.h as f32);
        let hit = self.frames.iter().find(|r| x >= r.left as f32 && x < r.right as f32 && y >= r.top as f32 && y < r.bottom as f32);
        hit.map_or([0.0, 0.0, w, h], |r| [(r.left as f32).max(0.0), (r.top as f32).max(0.0), (r.right as f32).min(w), (r.bottom as f32).min(h)])
    }
    pub fn press(&mut self, x: f32, y: f32) {
        self.down = Some((x, y));
    }
    pub fn moved(&mut self, s: &Stage, x: f32, y: f32) -> Result<()> {
        let k = s.k();
        let Some((ax, ay)) = self.down else {
            return self.set(self.under(x, y), s.motion.follow());
        };
        if !self.drawn && (x - ax).hypot(y - ay) < 5.0 * k {
            return Ok(());
        }
        if !self.drawn {
            self.drawn = true;
            self.hint.glass.pop_out(s.motion.popover())?;
        }
        let a = [ax.min(x), ay.min(y), ax.max(x), ay.max(y)];
        self.set(a, None)?;
        // How large it is, next to the corner that moves.
        let text = format!("{} × {}", (a[2] - a[0]) as i32, (a[3] - a[1]) as i32);
        let w = s.gfx.shared.measure(&text, 12.0, 600, None).0.ceil() + 18.0;
        self.size.paint(w, 24.0, k, |p| {
            p.fill(p.area(), 12.0, s.strong);
            p.text(&text, p.area(), centred(12.0, 600, Color::WHITE));
        })?;
        let (sw, sh) = s.mon.size();
        let at = ((x + 14.0 * k).min(sw - (w + 6.0) * k), (y + 16.0 * k).min(sh - 30.0 * k));
        self.size.visual.SetOffset(v3(at.0.round(), at.1.round()))
    }
    /// What was chosen, in places on the screen. None when the box is too small to mean anything.
    pub fn release(&mut self, x: f32, y: f32) -> Option<RECT> {
        self.down.take()?;
        if !std::mem::take(&mut self.drawn) {
            self.area = self.under(x, y);
        }
        let [l, t, r, b] = self.area;
        (r - l >= 3.0 && b - t >= 3.0).then(|| self.place(l, t, r, b))
    }
    pub fn everything(&self) -> RECT {
        self.shot.at
    }
    fn place(&self, l: f32, t: f32, r: f32, b: f32) -> RECT {
        let (x, y) = (self.shot.at.left, self.shot.at.top);
        RECT { left: x + l as i32, top: y + t as i32, right: x + r as i32, bottom: y + b as i32 }
    }
}
