//! What everything on the screen has in common: the glass, the colours, the icons, the trail.
use crate::sys::Monitor;
use smooth_compose::glass::{fade, zoom};
use smooth_compose::play::light;
use smooth_compose::{Backdrop, Bitmap, Gfx, Glass, GlassStyle, Painter, TextStyle};
use smooth_motion::{Motion, Spring};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::Duration;
use wiggle_core::{Settings, Theme};
use windows::core::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
pub fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}
pub fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub struct Stage {
    pub gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// Its origin is the corner of the monitor, wherever the window is.
    pub root: ContainerVisual,
    pub mon: Monitor,
    pub pal: Palette,
    /// The accent as a surface that white can be read on.
    pub strong: Color,
    pub style: GlassStyle,
    pub motion: Motion,
}

impl Stage {
    pub fn new(h: HWND, mon: Monitor, s: &Settings) -> Result<Stage> {
        let gfx = Gfx::new()?;
        let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, true)? };
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (pal, strong) = colours(s);
        let style = GlassStyle::reaching(&gfx, Backdrop::Live, mon.scale, 0.55, 26.0)?;
        Ok(Stage { gfx, _target: target, root, mon, pal, strong, style, motion: motion() })
    }
    /// Take over what may have changed since the last time something was shown.
    pub fn suit(&mut self, mon: Monitor, s: &Settings) -> Result<()> {
        if self.mon.scale != mon.scale || self.gfx.recover() {
            self.style = GlassStyle::reaching(&self.gfx, Backdrop::Live, mon.scale, 0.55, 26.0)?;
        }
        self.mon = mon;
        (self.pal, self.strong) = colours(s);
        self.motion = motion();
        Ok(())
    }
    pub fn k(&self) -> f32 {
        self.mon.scale
    }
    pub fn container(&self) -> Result<ContainerVisual> {
        self.gfx.compositor.CreateContainerVisual()
    }
    /// A piece of glass on `on` that grows from its middle.
    pub fn glass(&self, on: &ContainerVisual) -> Result<Glass> {
        let g = Glass::new(&self.gfx, self.mon.size())?;
        g.style(&self.style, &self.pal)?;
        g.set_anchor(0.5, 0.5)?;
        on.Children()?.InsertAtTop(&g.root)?;
        Ok(g)
    }
    pub fn sprite(&self, col: Color) -> Result<SpriteVisual> {
        let s = self.gfx.compositor.CreateSpriteVisual()?;
        s.SetBrush(&self.gfx.compositor.CreateColorBrushWithColor(smooth_compose::glass::ui_color(col))?)?;
        Ok(s)
    }
}

fn colours(s: &Settings) -> (Palette, Color) {
    let accent = Color::parse(&s.accent).unwrap_or(smooth_shapes::color::rgb(0x7fb4ff));
    let dark = match s.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => !windows_is_light(),
    };
    let (h, sat, _) = accent.hsl();
    let mut strong = Color::from_hsl(h, sat.clamp(0.0, 0.84), 0.50);
    while strong.contrast(Color::WHITE) < 4.5 {
        strong = strong.mix(Color::BLACK, 0.06);
    }
    (Palette::new(dark, accent, 0.80), strong)
}
fn windows_is_light() -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok() && v == 1
}
fn motion() -> Motion {
    let mut on = windows::core::BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()) };
    Motion { reduced: !on.as_bool(), ..Default::default() }
}

/// Names for icons, so that nobody has to look up code points. The picker shows them in this order.
pub const ICONS: [(&str, u32); 40] = [
    ("crop", 0xE7A8),
    ("camera", 0xE722),
    ("text", 0xE8D2),
    ("target", 0xF272),
    ("spark", 0xF4A5),
    ("search", 0xE721),
    ("globe", 0xE774),
    ("link", 0xE71B),
    ("app", 0xE71D),
    ("terminal", 0xE756),
    ("code", 0xE943),
    ("robot", 0xE99A),
    ("chat", 0xE8BD),
    ("mail", 0xE715),
    ("send", 0xE724),
    ("edit", 0xE70F),
    ("note", 0xE70B),
    ("copy", 0xE8C8),
    ("paste", 0xE77F),
    ("folder", 0xE8B7),
    ("download", 0xE896),
    ("keyboard", 0xE765),
    ("screen", 0xE7F4),
    ("gallery", 0xE8B9),
    ("video", 0xE714),
    ("music", 0xE8D6),
    ("mic", 0xE720),
    ("game", 0xE7FC),
    ("calendar", 0xE787),
    ("clock", 0xE823),
    ("pin", 0xE718),
    ("star", 0xE734),
    ("heart", 0xEB51),
    ("bulb", 0xEA80),
    ("bug", 0xEBE8),
    ("lock", 0xE72E),
    ("home", 0xE80F),
    ("bolt", 0xE945),
    ("settings", 0xE713),
    ("sliders", 0xE9E9),
];
/// Draw an icon by its name, its code point (`E70F`), or as whatever sign was given, such as an emoji.
pub fn icon(p: &Painter, name: &str, a: Rect, size: f32, col: Color) {
    let named = ICONS.iter().find(|i| i.0 == name).map(|i| i.1);
    let code = named.or_else(|| (name.len() == 4).then(|| u32::from_str_radix(name, 16).ok()).flatten()).and_then(char::from_u32);
    match code {
        Some(g) => p.icon(g, a, size, col),
        None if name.is_empty() => p.icon('\u{F4A5}', a, size, col),
        None => p.text(&name.chars().take(2).collect::<String>(), a, TextStyle { size, weight: 600, align: smooth_compose::Align::Center, color: col, wrap: false }),
    }
}
pub fn style(size: f32, weight: u16, color: Color) -> TextStyle {
    TextStyle { size, weight, align: smooth_compose::Align::Left, color, wrap: false }
}
pub fn centred(size: f32, weight: u16, color: Color) -> TextStyle {
    TextStyle { align: smooth_compose::Align::Center, ..style(size, weight, color) }
}

/// A small picture of a capture.
#[derive(Clone)]
pub struct Thumb {
    pub file: std::path::PathBuf,
    pub pic: Rc<Bitmap>,
}

/// Light that follows the pointer and stays in the air for a moment.
pub struct Trail {
    pub root: ContainerVisual,
    glow: SpriteVisual,
    spots: Vec<SpriteVisual>,
    next: usize,
    last: Option<(f32, f32)>,
    k: f32,
}
const SPOT: f32 = 34.0;
const GLOW: f32 = 230.0;
impl Trail {
    pub fn new(s: &Stage) -> Result<Trail> {
        let c = &s.gfx.compositor;
        let k = s.k();
        let root = c.CreateContainerVisual()?;
        let glow = c.CreateSpriteVisual()?;
        glow.SetSize(v2(GLOW * k, GLOW * k))?;
        glow.SetCenterPoint(v3(GLOW * k / 2.0, GLOW * k / 2.0))?;
        glow.SetBrush(&light(c, s.strong.alpha(0.85))?)?;
        root.Children()?.InsertAtTop(&glow)?;
        let brush = light(c, s.strong.mix(s.pal.accent, 0.25).alpha(0.75))?;
        let spots = (0..90)
            .map(|_| {
                let v = c.CreateSpriteVisual()?;
                v.SetSize(v2(SPOT * k, SPOT * k))?;
                v.SetCenterPoint(v3(SPOT * k / 2.0, SPOT * k / 2.0))?;
                v.SetOpacity(0.0)?;
                v.SetBrush(&brush)?;
                root.Children()?.InsertAtTop(&v)?;
                Ok(v)
            })
            .collect::<Result<_>>()?;
        Ok(Trail { root, glow, spots, next: 0, last: None, k })
    }
    /// Light up around a point.
    pub fn begin(&self, x: f32, y: f32, m: &Motion) -> Result<()> {
        let half = GLOW * self.k / 2.0;
        self.glow.SetOffset(v3(x - half, y - half))?;
        if m.reduced {
            return Ok(());
        }
        fade(&self.glow, Some(0.0), 1.0, ms(260), Duration::ZERO)?;
        zoom(&self.glow, Some(0.3), 1.0, ms(420))
    }
    pub fn to(&mut self, x: f32, y: f32, m: &Motion) -> Result<()> {
        let half = GLOW * self.k / 2.0;
        smooth_compose::parts::glide(&self.glow, x - half, y - half, m.follow())?;
        if m.reduced {
            return Ok(());
        }
        self.stamp(x, y, ms(520))
    }
    /// Fill the way from the last point with spots that go out by themselves.
    pub fn stamp(&mut self, x: f32, y: f32, time: Duration) -> Result<()> {
        let from = self.last.replace((x, y)).unwrap_or((x, y));
        let way = (x - from.0).hypot(y - from.1);
        let n = ((way / (8.0 * self.k)).ceil() as usize).min(24);
        let half = SPOT * self.k / 2.0;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let v = &self.spots[self.next];
            self.next = (self.next + 1) % self.spots.len();
            v.SetOffset(v3(from.0 + (x - from.0) * t - half, from.1 + (y - from.1) * t - half))?;
            fade(v, Some(0.62), 0.0, time, Duration::ZERO)?;
            zoom(v, Some(1.0), 0.55, time)?;
        }
        Ok(())
    }
}

/// Move a visual that is `size` wide about its middle.
pub fn grow(v: &impl Interface, size: f32, to: f32, on: Option<Spring>) -> Result<()> {
    v.cast::<Visual>()?.SetCenterPoint(v3(size / 2.0, size / 2.0))?;
    smooth_compose::glass::scale(v, None, to, on, Duration::ZERO)
}

/// Letters on a small piece of glass: the note at the end of an action, or a hint.
pub struct Pill {
    pub glass: Glass,
    pub area: Rect,
}
impl Pill {
    /// Around the point `at`, but always inside the screen.
    pub fn new(s: &Stage, on: &ContainerVisual, sign: &str, text: &str, at: (f32, f32)) -> Result<Pill> {
        let k = s.k();
        let (sw, sh) = s.mon.size();
        let wide = s.gfx.shared.measure(text, 14.0, 600, None).0.min(520.0);
        let (w, h) = (wide.ceil() + 62.0, 40.0);
        let x = (at.0 - w * k / 2.0).clamp(12.0 * k, (sw - (w + 12.0) * k).max(12.0 * k));
        let y = (at.1 - h * k / 2.0).clamp(12.0 * k, (sh - (h + 12.0) * k).max(12.0 * k));
        let area = rect(x.round(), y.round(), w * k, h * k);
        let glass = s.glass(on)?;
        glass.outline(s.pal.accent, 1.5 * k)?;
        glass.move_to(smooth_compose::Shape { rect: area, radius: h * k / 2.0 }, None)?;
        let l = s.gfx.layer()?;
        l.paint(w, h, k, |p| {
            icon(p, sign, rect(14.0, 0.0, 22.0, h), 16.0, s.pal.accent);
            p.text(text, rect(44.0, 0.0, w - 58.0, h), style(14.0, 600, if s.pal.dark { s.pal.accent } else { s.pal.text }));
        })?;
        l.visual.SetOffset(v3(area.x, area.y))?;
        glass.content.Children()?.InsertAtTop(&l.visual)?;
        glass.pop_in(area.center_point(), s.motion.popover())?;
        Ok(Pill { glass, area })
    }
}

/// The pointer of the ring: white, with a blue edge.
pub fn pointer(s: &Stage) -> Option<HCURSOR> {
    use windows::Win32::Graphics::Gdi::*;
    let n = (32.0 * s.k()).round() as u32;
    let px = s.gfx.offscreen(n, n, s.k(), |p| arrow(p, 4.0, 3.0, 0.92, s.strong)).ok()?;
    // Cursors want colours that are not multiplied with their opacity.
    let px: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|c| [0, 1, 2].map(|i| if c[3] == 0 { 0 } else { (c[i] as u32 * 255 / c[3] as u32).min(255) as u8 }).into_iter().chain([c[3]])).collect();
    unsafe {
        let head = BITMAPV5HEADER {
            bV5Size: size_of::<BITMAPV5HEADER>() as u32,
            bV5Width: n as i32,
            bV5Height: -(n as i32),
            bV5Planes: 1,
            bV5BitCount: 32,
            bV5Compression: BI_BITFIELDS,
            bV5RedMask: 0xff0000,
            bV5GreenMask: 0xff00,
            bV5BlueMask: 0xff,
            bV5AlphaMask: 0xff000000,
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let colour = CreateDIBSection(None, &head as *const _ as _, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
        let mask = CreateBitmap(n as i32, n as i32, 1, 1, None);
        let info = ICONINFO { fIcon: false.into(), xHotspot: (4.0 * s.k()) as u32, yHotspot: (3.0 * s.k()) as u32, hbmMask: mask, hbmColor: colour };
        let made = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(colour.into());
        let _ = DeleteObject(mask.into());
        made.map(|i| HCURSOR(i.0))
    }
}
pub fn arrow(p: &Painter, x: f32, y: f32, k: f32, edge: Color) {
    let points = [(0.0, 0.0), (5.6, 21.5), (11.2, 12.6), (21.6, 10.6)].map(|(a, b)| (x + a * k, y + b * k));
    p.line(&points, 5.2 * k, true, edge);
    p.line(&points, 2.2 * k, true, Color::WHITE);
    p.polygon(&points, Color::WHITE);
}

/// The program's own picture, 64 units wide.
pub fn emblem(p: &Painter) {
    let col = smooth_shapes::color::rgb;
    p.fill_gradient(rect(2.0, 2.0, 60.0, 60.0), 16.0, &[(0.0, col(0x1b2030)), (1.0, col(0x0d0f15))], false);
    p.stroke(rect(2.0, 2.0, 60.0, 60.0), 16.0, 1.0, Color::WHITE.alpha(0.14));
    let wave: Vec<(f32, f32)> = (0..=60)
        .map(|i| {
            let t = i as f32 / 60.0;
            (12.0 + 26.0 * t, 33.0 + (4.0 + 11.0 * t) * (t * 15.0).sin() * 0.95)
        })
        .collect();
    for (i, w) in wave.windows(2).enumerate() {
        p.line(w, 6.0, false, col(0x2b6fe8).alpha(0.25 + 0.75 * i as f32 / 60.0));
    }
    arrow(p, 34.0, 29.0, 1.05, col(0x2b6fe8));
}

/// Write the emblem as an icon file with all the sizes Windows asks for.
pub fn draw_icon(to: &str) -> std::result::Result<(), Box<dyn std::error::Error>> {
    use windows::Win32::System::WinRT::*;
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
    };
    let gfx = Gfx::new()?;
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut pictures = vec![];
    for n in sizes {
        let px = gfx.offscreen(n, n, n as f32 / 64.0, |p| emblem(p))?;
        // PNG keeps colours that are not multiplied with their opacity.
        let px: Vec<u8> =
            px.as_chunks::<4>().0.iter().flat_map(|c| [0, 1, 2].map(|i| if c[3] == 0 { 0 } else { (c[i] as u32 * 255 / c[3] as u32).min(255) as u8 }).into_iter().chain([c[3]])).collect();
        pictures.push(crate::shot::encode(n, n, &px)?);
    }
    let mut out = vec![0u8, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len() as u32;
    for (n, p) in sizes.iter().zip(&pictures) {
        out.extend([*n as u8, *n as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((p.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        at += p.len() as u32;
    }
    out.extend(pictures.concat());
    std::fs::write(to, out)?;
    Ok(())
}
