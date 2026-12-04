//! Захват экрана: мониторы, DXGI Desktop Duplication, курсор, геометрия виртуального рабочего стола.
//! Все координаты — физические пиксели виртуального рабочего стола (процесс Per-Monitor DPI v2).
use image::RgbaImage;
use std::ptr::{null, null_mut};
use windows_capture::dxgi_duplication_api::{DxgiDuplicationApi, DxgiDuplicationFormat};
use windows_capture::monitor::Monitor;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Как RECT из WinAPI, но сравнимый и печатаемый (для тестов и логов).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

impl Rect {
    pub fn width(&self) -> i32 { self.right - self.left }
    pub fn height(&self) -> i32 { self.bottom - self.top }
    pub fn contains(&self, (x, y): (i32, i32)) -> bool { x >= self.left && x < self.right && y >= self.top && y < self.bottom }
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Rect { Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom } }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo { pub device: String, pub rect: Rect, pub scale: f32 }

pub struct Shot { pub image: RgbaImage, pub origin: (i32, i32) }

pub fn virtual_to_monitor_px(p: (i32, i32), m: &MonitorInfo) -> (u32, u32) {
    ((p.0 - m.rect.left).max(0) as u32, (p.1 - m.rect.top).max(0) as u32)
}

pub fn stitch_layout(rects: &[Rect]) -> (Rect, Vec<(u32, u32)>) {
    let Some(first) = rects.first() else { return (Rect::default(), vec![]) };
    let b = rects.iter().fold(*first, |b, r| Rect {
        left: b.left.min(r.left), top: b.top.min(r.top), right: b.right.max(r.right), bottom: b.bottom.max(r.bottom),
    });
    (b, rects.iter().map(|r| ((r.left - b.left) as u32, (r.top - b.top) as u32)).collect())
}

fn wstr(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

fn info_of(hmon: HMONITOR) -> Option<MonitorInfo> {
    // SAFETY: cbSize выставлен, MONITORINFOEXW начинается с MONITORINFO
    unsafe {
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi.monitorInfo) == 0 { return None; }
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        Some(MonitorInfo { device: wstr(&mi.szDevice), rect: mi.monitorInfo.rcMonitor.into(), scale: dx as f32 / 96.0 })
    }
}

pub fn monitors() -> Vec<MonitorInfo> {
    unsafe extern "system" fn cb(h: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: out — &mut Vec из monitors(), живёт весь вызов EnumDisplayMonitors
        let v = unsafe { &mut *(out as *mut Vec<MonitorInfo>) };
        v.extend(info_of(h));
        1
    }
    let mut v = Vec::new();
    // SAFETY: колбэк синхронный
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(cb), &mut v as *mut _ as LPARAM) };
    v
}

fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: простой out-параметр
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn monitor_under_cursor() -> MonitorInfo {
    let (x, y) = cursor_pos();
    // SAFETY: MonitorFromPoint с NEAREST всегда возвращает монитор
    let h = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    info_of(h).unwrap_or_else(|| monitors().remove(0))
}

/// Пиксели кадра DXGI → RGBA8. HDR (FP16 scRGB) переводим сами по уровню белого монитора.
fn frame_to_rgba(data: &[u8], w: u32, h: u32, pitch: usize, fmt: DxgiDuplicationFormat, device: &str) -> RgbaImage {
    if matches!(fmt, DxgiDuplicationFormat::Rgba16F) {
        return crate::hdr::hdr_to_rgba8(data, w, h, pitch, crate::winsys::sdr_white_level(device));
    }
    let bgr = matches!(fmt, DxgiDuplicationFormat::Bgra8);
    let mut out = RgbaImage::new(w, h);
    for (y, row) in out.rows_mut().enumerate() {
        let src = &data[y * pitch..y * pitch + w as usize * 4];
        for (px, s) in row.zip(src.chunks_exact(4)) {
            px.0 = if bgr { [s[2], s[1], s[0], 255] } else { [s[0], s[1], s[2], 255] };
        }
    }
    out
}

pub fn grab_monitor(m: &MonitorInfo, with_cursor: bool) -> Result<Shot, String> {
    let c = ((m.rect.left + m.rect.right) / 2, (m.rect.top + m.rect.bottom) / 2);
    // SAFETY: точка внутри монитора
    let hmon = unsafe { MonitorFromPoint(POINT { x: c.0, y: c.1 }, MONITOR_DEFAULTTONEAREST) };
    // Rgba16F первым: на HDR-мониторе Windows отдаст FP16, на обычном — Bgra8 (крейт добавляет его сам)
    // shortcut: устройство D3D создаётся на каждый снимок (~десятки мс); держать открытым, если оверлей будет тормозить
    let mut dup = DxgiDuplicationApi::new_options(Monitor::from_raw_hmonitor(hmon), &[DxgiDuplicationFormat::Rgba16F])
        .map_err(|e| format!("DXGI: {e}"))?;
    let mut image = None;
    // первый кадр бывает «пустым» (LastPresentTime == 0) — даём ещё 4 попытки, потом берём что есть
    for attempt in 0..5 {
        let Ok(mut f) = dup.acquire_next_frame(33) else { continue };
        if f.frame_info().LastPresentTime == 0 && attempt < 4 { continue; }
        let mut b = f.buffer().map_err(|e| format!("DXGI: {e}"))?;
        let (w, h, pitch, fmt) = (b.width(), b.height(), b.row_pitch() as usize, b.format());
        image = Some(frame_to_rgba(b.as_raw_buffer(), w, h, pitch, fmt, &m.device));
        break;
    }
    let mut image = image.ok_or("DXGI: кадр не получен")?;
    if (image.width() as i32, image.height() as i32) != (m.rect.width(), m.rect.height()) {
        // shortcut: DXGI отдаёт повёрнутый монитор «лёжа»; поворот добавим, когда встретится портретный экран
        return Err(format!("размер кадра {}x{} не совпал с монитором {:?}", image.width(), image.height(), m.rect));
    }
    if with_cursor {
        if let Some((cur, x, y)) = cursor_image() {
            blend_over(&mut image, &cur, x - m.rect.left, y - m.rect.top);
        }
    }
    Ok(Shot { image, origin: (m.rect.left, m.rect.top) })
}

/// Все мониторы одной картинкой; места, где мониторов нет, прозрачные.
pub fn grab_all(with_cursor: bool) -> Result<Shot, String> {
    let ms = monitors();
    let (b, off) = stitch_layout(&ms.iter().map(|m| m.rect).collect::<Vec<_>>());
    let mut image = RgbaImage::new(b.width() as u32, b.height() as u32);
    for (m, (x, y)) in ms.iter().zip(off) {
        image::imageops::replace(&mut image, &grab_monitor(m, with_cursor)?.image, x as i64, y as i64);
    }
    Ok(Shot { image, origin: (b.left, b.top) })
}

/// Курсор рисуем сами: DXGI его не включает. Рисуем дважды — на чёрном и на белом —
/// и из разницы получаем прозрачность (так работают и цветные, и монохромные курсоры).
fn cursor_image() -> Option<(RgbaImage, i32, i32)> {
    // SAFETY: GDI-объекты создаём и удаляем здесь же; буфер DIB живёт, пока жив bmp
    unsafe {
        let mut ci: CURSORINFO = std::mem::zeroed();
        ci.cbSize = size_of::<CURSORINFO>() as u32;
        if GetCursorInfo(&mut ci) == 0 || ci.flags & CURSOR_SHOWING == 0 || ci.hCursor.is_null() { return None; }
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(ci.hCursor, &mut ii) == 0 { return None; }
        let mut bm: BITMAP = std::mem::zeroed();
        let src = if ii.hbmColor.is_null() { ii.hbmMask } else { ii.hbmColor };
        GetObjectW(src, size_of::<BITMAP>() as i32, (&mut bm as *mut BITMAP).cast());
        // у монохромного курсора маска двойной высоты (AND + XOR)
        let (w, h) = (bm.bmWidth, if ii.hbmColor.is_null() { bm.bmHeight / 2 } else { bm.bmHeight });
        if !ii.hbmColor.is_null() { DeleteObject(ii.hbmColor); }
        if !ii.hbmMask.is_null() { DeleteObject(ii.hbmMask); }
        if w <= 0 || h <= 0 { return None; }

        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32,
            biCompression: BI_RGB, ..std::mem::zeroed()
        };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() { DeleteDC(dc); return None; }
        let old = SelectObject(dc, bmp);
        let n = (w * h * 4) as usize;
        let buf = std::slice::from_raw_parts_mut(bits as *mut u8, n);
        let mut draw = |bg: u8| {
            buf.fill(bg);
            DrawIconEx(dc, 0, 0, ci.hCursor, w, h, 0, null_mut(), DI_NORMAL);
            GdiFlush();
            buf.to_vec()
        };
        let (black, white) = (draw(0), draw(255));
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        Some((cursor_from_bw(&black, &white, w as u32, h as u32), ci.ptScreenPos.x - ii.xHotspot as i32, ci.ptScreenPos.y - ii.yHotspot as i32))
    }
}

/// BGRA на чёрном и на белом фоне → RGBA с прозрачностью: α = 1 − (белый − чёрный).
fn cursor_from_bw(black: &[u8], white: &[u8], w: u32, h: u32) -> RgbaImage {
    let mut out = RgbaImage::new(w, h);
    for (px, (b, wh)) in out.pixels_mut().zip(black.chunks_exact(4).zip(white.chunks_exact(4))) {
        let a = 255 - (wh[1] as i32 - b[1] as i32).clamp(0, 255);
        // на чёрном фоне цвет уже умножен на α — делим обратно
        let un = |c: u8| if a == 0 { 0 } else { (c as i32 * 255 / a).min(255) as u8 };
        px.0 = [un(b[2]), un(b[1]), un(b[0]), a as u8];
    }
    out
}

/// Наложить `src` (обычная, не премультиплицированная альфа) на непрозрачную `dst` в точке (x, y); вылезающее за край обрезается.
fn blend_over(dst: &mut RgbaImage, src: &RgbaImage, x: i32, y: i32) {
    for (sx, sy, s) in src.enumerate_pixels() {
        let (dx, dy) = (x + sx as i32, y + sy as i32);
        if dx < 0 || dy < 0 || dx >= dst.width() as i32 || dy >= dst.height() as i32 { continue; }
        let d = dst.get_pixel_mut(dx as u32, dy as u32);
        let a = s[3] as u32;
        for i in 0..3 { d[i] = ((s[i] as u32 * a + d[i] as u32 * (255 - a) + 127) / 255) as u8; }
    }
}

fn frame_bounds(hwnd: HWND) -> Option<Rect> {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: размер буфера — RECT, как требует DWMWA_EXTENDED_FRAME_BOUNDS
    let ok = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&mut r as *mut RECT).cast(), size_of::<RECT>() as u32) } == 0;
    let r = Rect::from(r);
    (ok && r.width() > 0 && r.height() > 0).then_some(r)
}

fn title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: длина буфера передана
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Активное окно без тени (рамка DWM), с заголовком.
pub fn foreground_window_rect() -> Option<(Rect, String)> {
    // SAFETY: без аргументов
    let h = unsafe { GetForegroundWindow() };
    if h.is_null() { return None; }
    frame_bounds(h).map(|r| (r, title(h)))
}

/// Видимые окна сверху вниз (без свёрнутых, спрятанных DWM и своих) — для подсветки окна под курсором.
pub fn window_rects_at_z() -> Vec<(Rect, String)> {
    unsafe extern "system" fn cb(h: HWND, out: LPARAM) -> BOOL {
        // SAFETY: out — &mut Vec из вызывающей функции; h — живое окно из EnumWindows
        unsafe {
            let v = &mut *(out as *mut Vec<(Rect, String)>);
            if IsWindowVisible(h) == 0 || IsIconic(h) != 0 { return 1; }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if pid == std::process::id() { return 1; }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&mut cloaked as *mut u32).cast(), 4);
            if cloaked != 0 { return 1; }
            if let Some(r) = frame_bounds(h) { v.push((r, title(h))); }
            1
        }
    }
    let mut v = Vec::new();
    // SAFETY: колбэк синхронный, EnumWindows идёт в порядке Z сверху вниз
    unsafe { EnumWindows(Some(cb), &mut v as *mut _ as LPARAM) };
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect { Rect { left, top, right, bottom } }

    #[test]
    fn stitch_two_side_by_side() {
        let (b, off) = stitch_layout(&[r(0, 0, 1920, 1080), r(1920, 0, 4480, 1440)]);
        assert_eq!(b, r(0, 0, 4480, 1440));
        assert_eq!(off, vec![(0, 0), (1920, 0)]);
    }

    #[test]
    fn stitch_negative_left() {
        let (b, off) = stitch_layout(&[r(-2560, 0, 0, 1440), r(0, 0, 1920, 1080)]);
        assert_eq!(b.left, -2560);
        assert_eq!(off[1], (2560, 0));
    }

    #[test]
    fn cursor_alpha_from_two_backgrounds() {
        // пиксели BGRA: 1) непрозрачный красный, 2) прозрачный, 3) белый на 50%
        let black = [0, 0, 255, 0, 0, 0, 0, 0, 128, 128, 128, 0];
        let white = [0, 0, 255, 0, 255, 255, 255, 0, 255, 255, 255, 0];
        let img = cursor_from_bw(&black, &white, 3, 1);
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 0)[3], 0);
        let p = img.get_pixel(2, 0).0;
        assert!((p[3] as i32 - 128).abs() <= 1 && p[0] >= 254, "{p:?}");
    }

    #[test]
    fn blend_clips_and_mixes() {
        let mut dst = RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]));
        let src = RgbaImage::from_pixel(2, 2, image::Rgba([255, 255, 255, 128]));
        blend_over(&mut dst, &src, 1, -1); // торчит вправо и вверх
        assert_eq!(dst.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(dst.get_pixel(1, 0).0, [128, 128, 128, 255]);
        assert_eq!(dst.get_pixel(1, 1).0, [0, 0, 0, 255]);
    }

    #[test]
    fn real_monitors_present() {
        let ms = monitors();
        assert!(!ms.is_empty());
        assert!(ms.iter().all(|m| m.rect.width() > 0 && m.device.starts_with(r"\\.\")), "{ms:?}");
    }

    #[test]
    fn virtual_to_monitor_px_scaled() {
        let m = MonitorInfo { device: "B".into(), rect: r(1920, 0, 4800, 1620), scale: 1.5 };
        assert_eq!(virtual_to_monitor_px((1920 + 300, 150), &m), (300, 150));
    }
}
