//! Круглое окно с камерой на время записи: попадает в видео, тянется мышью.
use crate::layered::Layered;
use image::imageops::{self, FilterType};
use rustshooter::record::camera::Camera;
use rustshooter::settings::CamSize;
use std::cell::RefCell;
use tiny_skia::{FillRule, Mask, PathBuilder, Pixmap, Transform};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, GetWindowRect, HTCAPTION, WM_NCHITTEST};

pub struct Bubble { _cam: Camera }

thread_local! {
    static WIN: RefCell<Option<Layered>> = const { RefCell::new(None) };
}

/// Диаметр в физических px.
pub fn diameter(size: CamSize, scale: f32) -> u32 {
    let d = match size { CamSize::S => 160.0, CamSize::M => 240.0, CamSize::L => 320.0 };
    (d * scale) as u32
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // всё окно — «заголовок»: Windows сама таскает его мышью
    if msg == WM_NCHITTEST { return HTCAPTION as LRESULT; }
    // SAFETY: остальное — системе
    unsafe { DefWindowProcW(h, msg, w, l) }
}

/// Квадрат из центра кадра, уменьшенный до `d`, с круглой маской.
fn circle(img: image::RgbaImage, d: u32) -> Option<Pixmap> {
    let side = img.width().min(img.height());
    let sq = imageops::crop_imm(&img, (img.width() - side) / 2, (img.height() - side) / 2, side, side).to_image();
    let small = imageops::resize(&sq, d, d, FilterType::Triangle);
    let mut pm = Pixmap::from_vec(small.into_raw(), tiny_skia::IntSize::from_wh(d, d)?)?;
    let mut mask = Mask::new(d, d)?;
    let r = d as f32 / 2.0;
    mask.fill_path(&PathBuilder::from_circle(r, r, r - 1.0)?, FillRule::Winding, true, Transform::identity());
    pm.apply_mask(&mask);
    Some(pm)
}

/// Включить камеру; окно у левого нижнего угла области (`at` — левый нижний угол в экранных px).
/// Камера не открылась — `on_error` в потоке UI, окно убирается.
pub fn start(id: &str, size: CamSize, scale: f32, at: (i32, i32), on_error: impl FnOnce(String) + Send + 'static) -> Result<Bubble, String> {
    let d = diameter(size, scale);
    let win = Layered::with("RustShooter.cam", 0, proc_).ok_or("окно камеры не создалось")?;
    let gap = (16.0 * scale) as i32;
    let start = (at.0 + gap, at.1 - gap - d as i32);
    WIN.with(|w| *w.borrow_mut() = Some(win));
    let cam = Camera::start(id, move |img| {
        let Some(pm) = circle(img, d) else { return };
        let _ = slint::invoke_from_event_loop(move || WIN.with(|w| {
            let w = w.borrow();
            let Some(win) = w.as_ref() else { return };
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // SAFETY: своё окно; до первого кадра у него размер 1×1 в (0,0) — тогда ставим в стартовую точку
            unsafe { GetWindowRect(win.hwnd(), &mut r) };
            let (x, y) = if r.right - r.left <= 1 { start } else { (r.left, r.top) };
            win.show(x, y, &pm);
        }));
    }, move |e| {
        let _ = slint::invoke_from_event_loop(move || { WIN.with(|w| w.borrow_mut().take()); on_error(e); });
    });
    Ok(Bubble { _cam: cam })
}

impl Drop for Bubble {
    fn drop(&mut self) { WIN.with(|w| w.borrow_mut().take()); }
}
