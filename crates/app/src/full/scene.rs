//! Zeichnet den Wechsel: ein Fenster über allem, darin Standbilder. Die Bewegung rechnet Windows (DirectComposition)
//! selbst aus. Sie läuft darum glatt weiter, auch während Browser und Seite mit ihrer neuen Größe beschäftigt sind.
use std::{ffi::c_void, time::Instant};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct3D::*, Direct3D11::*, DirectComposition::*, Dwm::*, Dxgi::{Common::*, IDXGIDevice}, Gdi::*},
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, Result},
};

use crate::window;

/// Bild eines Fensters, `at` ist sein Platz auf dem Bildschirm.
pub struct Picture { pub at: RECT, bitmap: HBITMAP, bits: *const u32 }
impl Drop for Picture {
    fn drop(&mut self) { unsafe { _ = DeleteObject(self.bitmap.into()) } }
}
/// Ausschnitt eines Bilds: Platz auf dem Bildschirm, erster Bildpunkt und Zeilenlänge.
pub struct Part<'a> { pub at: RECT, pixels: &'a [u32], line: usize }

pub fn width(r: &RECT) -> i32 { r.right - r.left }
pub fn height(r: &RECT) -> i32 { r.bottom - r.top }
/// Der Teil von `r`, der in `within` liegt.
pub fn common(r: &RECT, within: &RECT) -> RECT {
    let (left, top) = (r.left.clamp(within.left, within.right), r.top.clamp(within.top, within.bottom));
    RECT { left, top, right: r.right.clamp(left, within.right), bottom: r.bottom.clamp(top, within.bottom) }
}

impl Picture {
    /// Was das Fenster gerade zeigt.
    pub fn of(hwnd: HWND) -> Option<Picture> {
        let mut at = RECT::default();
        unsafe {
            GetWindowRect(hwnd, &mut at).ok()?;
            let (w, h) = (width(&at), height(&at));
            if w <= 0 || h <= 0 { return None }
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let picture = Picture { at, bitmap, bits: bits as *const u32 };
            let dc = CreateCompatibleDC(None);
            let before = SelectObject(dc, bitmap.into());
            // 2: PW_RENDERFULLCONTENT, sonst fehlen die Webseiten.
            let ok = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool() && GdiFlush().as_bool();
            SelectObject(dc, before);
            _ = DeleteDC(dc);
            ok.then_some(picture)
        }
    }
    /// Ausschnitt an dieser Stelle des Bildschirms.
    pub fn part(&self, r: &RECT) -> Option<Part<'_>> {
        let line = width(&self.at) as usize;
        cut(&self.at, unsafe { std::slice::from_raw_parts(self.bits, line * height(&self.at) as usize) }, r)
    }
}
fn cut<'a>(whole: &RECT, pixels: &'a [u32], r: &RECT) -> Option<Part<'a>> {
    let at = common(r, whole);
    if width(&at) == 0 || height(&at) == 0 { return None }
    let line = width(whole) as usize;
    let first = (at.top - whole.top) as usize * line + (at.left - whole.left) as usize;
    let past = first + (height(&at) as usize - 1) * line + width(&at) as usize;
    Some(Part { at, pixels: pixels.get(first..past)?, line })
}
/// Sichtbarer Teil des Fensters, ohne den Greifrand ringsum.
pub fn seen(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { _ = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, size_of::<RECT>() as u32) };
    r
}

/// Legt die Bilder an und übergibt sie Windows. Die Bilder rechnet der Prozessor (WARP), das Zusammensetzen macht die
/// Grafikkarte trotzdem: Ihren Treiber dafür in diesen Prozess zu laden, dauert bis zu einer halben Sekunde und kostet 50 MB.
struct Stage { context: ID3D11DeviceContext, comp: IDCompositionDevice }

impl Stage {
    fn new() -> Result<Stage> {
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let device = device.ok_or_else(windows::core::Error::empty)?;
            Ok(Stage { context: context.ok_or_else(windows::core::Error::empty)?, comp: DCompositionCreateDevice(&device.cast::<IDXGIDevice>()?)? })
        }
    }
    fn surface(&self, p: &Part) -> Result<IDCompositionSurface> {
        let (w, h) = (width(&p.at), height(&p.at));
        unsafe {
            let surface = self.comp.CreateSurface(w as u32, h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_IGNORE)?;
            let mut at = POINT::default();
            let texture: ID3D11Texture2D = surface.BeginDraw(None, &mut at)?;
            let area = D3D11_BOX { left: at.x as u32, top: at.y as u32, front: 0, right: (at.x + w) as u32, bottom: (at.y + h) as u32, back: 1 };
            self.context.UpdateSubresource(&texture, 0, Some(&area), p.pixels.as_ptr() as *const c_void, p.line as u32 * 4, 0);
            surface.EndDraw()?;
            Ok(surface)
        }
    }
    /// Verlauf von `a` nach `b`: schnell los, ruhig an.
    fn run(&self, a: f32, b: f32, wait: f64, secs: f64) -> Result<IDCompositionAnimation> {
        unsafe {
            let (run, d, s) = (self.comp.CreateAnimation()?, b - a, secs as f32);
            run.AddCubic(0.0, a, 0.0, 0.0, 0.0)?;
            run.AddCubic(wait, a, 3.0 * d / s, -3.0 * d / (s * s), d / (s * s * s))?;
            run.End(wait + secs, b)?;
            Ok(run)
        }
    }
}

struct Layer { visual: IDCompositionVisual, scale: IDCompositionScaleTransform, group: IDCompositionEffectGroup, size: (f32, f32) }
impl Layer {
    fn at(&self, r: &RECT) -> [f32; 4] { [r.left as f32, r.top as f32, width(r) as f32 / self.size.0, height(r) as f32 / self.size.1] }
    fn put(&self, r: &RECT) -> Result<()> {
        let [x, y, w, h] = self.at(r);
        unsafe { self.visual.SetOffsetX2(x)?; self.visual.SetOffsetY2(y)?; self.scale.SetScaleX2(w)?; self.scale.SetScaleY2(h) }
    }
    fn glide(&self, s: &Stage, from: &RECT, to: &RECT, secs: f64) -> Result<()> {
        let (a, b) = (self.at(from), self.at(to));
        let run = |i: usize| s.run(a[i], b[i], 0.0, secs);
        unsafe { self.visual.SetOffsetX(&run(0)?)?; self.visual.SetOffsetY(&run(1)?)?; self.scale.SetScaleX(&run(2)?)?; self.scale.SetScaleY(&run(3)?) }
    }
}

/// Wie weit ein Wechsel ist: Platz des Videos auf dem Bildschirm und Deckkraft des schwarzen Grunds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose { pub video: RECT, pub dark: f32 }

pub struct Scene {
    stage: Stage,
    hwnd: HWND,
    monitor: RECT,
    root: IDCompositionVisual,
    whole: IDCompositionEffectGroup,
    dark: Layer,
    video: Layer,
    from: Pose,
    to: Pose,
    secs: f64,
    began: Option<Instant>,
    _target: IDCompositionTarget,
}
impl Drop for Scene {
    fn drop(&mut self) { unsafe { _ = DestroyWindow(self.hwnd) } }
}

pub fn ease(t: f64) -> f64 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }

impl Scene {
    /// Von hinten nach vorn: `page` an seinem Platz, schwarzer Grund, `video` in der Stellung `from`.
    pub fn show(monitor: RECT, page: Option<&Part>, video: &Part, from: Pose, to: Pose, secs: f64) -> Result<Scene> {
        let local = |r: &RECT| RECT { left: r.left - monitor.left, top: r.top - monitor.top, right: r.right - monitor.left, bottom: r.bottom - monitor.top };
        unsafe {
            let stage = Stage::new()?;
            // Alles anlegen, was scheitern kann, dann erst das Fenster.
            let root = stage.comp.CreateVisual()?;
            let whole = stage.comp.CreateEffectGroup()?;
            root.SetEffect(&whole)?;
            let mut below: Option<IDCompositionVisual> = None;
            let mut layer = |p: &Part| -> Result<Layer> {
                let l = Layer { visual: stage.comp.CreateVisual()?, scale: stage.comp.CreateScaleTransform()?, group: stage.comp.CreateEffectGroup()?, size: (width(&p.at) as f32, height(&p.at) as f32) };
                l.visual.SetContent(&stage.surface(p)?)?;
                l.visual.SetTransform(&l.scale)?;
                l.visual.SetEffect(&l.group)?;
                l.visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                root.AddVisual(&l.visual, true, below.as_ref())?;
                below = Some(l.visual.clone());
                Ok(l)
            };
            if let Some(p) = page { layer(p)?.put(&local(&p.at))? }
            let dark = layer(&Part { at: RECT { left: 0, top: 0, right: 8, bottom: 8 }, pixels: &[0; 64], line: 8 })?;
            dark.put(&RECT { left: -8, top: -8, right: width(&monitor) + 8, bottom: height(&monitor) + 8 })?;
            dark.group.SetOpacity2(from.dark)?;
            let video = layer(video)?;
            video.put(&local(&from.video))?;
            let hwnd = window::create_cover(&monitor)?;
            let target = stage.comp.CreateTargetForHwnd(hwnd, true).inspect_err(|_| _ = DestroyWindow(hwnd))?;
            let scene = Scene { stage, hwnd, monitor, root, whole, dark, video, from, to, secs, began: None, _target: target };
            scene._target.SetRoot(&scene.root)?;
            scene.stage.comp.Commit()?;
            _ = ShowWindow(hwnd, SW_SHOWNA);
            Ok(scene)
        }
    }
    fn local(&self, r: &RECT) -> RECT {
        let m = &self.monitor;
        RECT { left: r.left - m.left, top: r.top - m.top, right: r.right - m.left, bottom: r.bottom - m.top }
    }
    /// Setzt die Bewegung in Gang.
    pub fn play(&mut self) {
        self.began = Some(Instant::now());
        let go = || -> Result<()> {
            self.video.glide(&self.stage, &self.local(&self.from.video), &self.local(&self.to.video), self.secs)?;
            unsafe { self.dark.group.SetOpacity(&self.stage.run(self.from.dark, self.to.dark, 0.0, self.secs)?)?; self.stage.comp.Commit() }
        };
        if let Err(e) = go() { eprintln!("Vollbild: {e}") }
    }
    /// Millisekunden, bis die Bewegung am Ziel ist.
    pub fn left(&self) -> u32 { self.began.map_or(0.0, |t| (self.secs - t.elapsed().as_secs_f64()).max(0.0) * 1000.0) as u32 }
    /// Stellung in diesem Augenblick, damit ein Gegenwechsel dort weitermacht.
    pub fn now(&self) -> Pose {
        let k = self.began.map_or(0.0, |t| ease(t.elapsed().as_secs_f64() / self.secs));
        let m = |a: i32, b: i32| (a as f64 + (b - a) as f64 * k).round() as i32;
        let (a, b) = (&self.from.video, &self.to.video);
        Pose { video: RECT { left: m(a.left, b.left), top: m(a.top, b.top), right: m(a.right, b.right), bottom: m(a.bottom, b.bottom) }, dark: self.from.dark + (self.to.dark - self.from.dark) * k as f32 }
    }
    /// Blendet alles aus und gibt den Blick auf das Fenster darunter frei.
    pub fn fade(&self, wait: f64, secs: f64) {
        unsafe { if self.stage.run(1.0, 0.0, wait, secs).and_then(|run| self.whole.SetOpacity(&run)).and_then(|_| self.stage.comp.Commit()).is_err() { _ = ShowWindow(self.hwnd, SW_HIDE) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT { RECT { left, top, right, bottom } }
    #[test]
    fn parts() {
        let (whole, pixels) = (rect(10, 20, 13, 22), [1, 2, 3, 4, 5, 6]);
        let cut = |r: RECT| cut(&whole, &pixels, &r).map(|p| (p.at, p.pixels.to_vec()));
        assert_eq!(cut(rect(11, 21, 99, 99)), Some((rect(11, 21, 13, 22), vec![5, 6])));
        assert_eq!(cut(rect(-5, -5, 12, 99)), Some((rect(10, 20, 12, 22), vec![1, 2, 3, 4, 5])));
        assert_eq!(cut(rect(50, 50, 60, 60)), None);
        assert_eq!(cut(rect(12, 21, 11, 20)), None);
    }
}
