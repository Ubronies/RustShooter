//! Рисование поверх записи: прозрачное окно на область, карандаш мышью. Попадает в видео.
use crate::layered::Layered;
use rustshooter::editor::{size_for, Tool};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use tiny_skia::{LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct Layer {
    win: Layered,
    at: (i32, i32),
    /// штрихи, точки в пикселях области
    strokes: Vec<Vec<(f32, f32)>>,
    down: bool,
    pm: Pixmap,
    color: u32,
    width: f32,
    shown: Instant,
}

thread_local! {
    static L: RefCell<Option<Layer>> = const { RefCell::new(None) };
}

/// Фон с альфой 1/255: глазу и в видео не виден, но окно по нему ловит мышь.
fn blank(w: u32, h: u32) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 1));
    Some(pm)
}

fn paint(color: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
    p.anti_alias = true;
    p
}

impl Layer {
    fn segment(&mut self, a: (f32, f32), b: (f32, f32)) {
        let mut pb = PathBuilder::new();
        pb.move_to(a.0, a.1);
        // точка (клик без движения) — короткий отрезок, чтобы круглый конец её нарисовал
        pb.line_to(b.0 + if a == b { 0.01 } else { 0.0 }, b.1);
        let Some(path) = pb.finish() else { return };
        let st = Stroke { width: self.width, line_cap: LineCap::Round, ..Default::default() };
        self.pm.stroke_path(&path, &paint(self.color), &st, Transform::identity(), None);
    }

    fn redraw_all(&mut self) {
        if let Some(pm) = blank(self.pm.width(), self.pm.height()) { self.pm = pm; }
        for s in std::mem::take(&mut self.strokes) {
            for w in s.windows(2) { self.segment(w[0], w[1]); }
            if s.len() == 1 { self.segment(s[0], s[0]); }
            self.strokes.push(s);
        }
        self.present();
    }

    fn present(&mut self) {
        self.win.show(self.at.0, self.at.1, &self.pm);
        self.shown = Instant::now();
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_SETCURSOR {
        // крестик — всегда, даже пока состояние занято; TRUE — система стрелку поверх не ставит
        // SAFETY: системный курсор
        unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_CROSS)) };
        return 1;
    }
    let pt = ((l & 0xffff) as i16 as f32, ((l >> 16) & 0xffff) as i16 as f32);
    let handled = L.with(|c| {
        // занято — сообщение пришло синхронно изнутри нашей же обработки (ReleaseCapture шлёт WM_CAPTURECHANGED)
        let Ok(mut c) = c.try_borrow_mut() else { return false };
        let Some(ly) = c.as_mut() else { return false };
        match msg {
            WM_LBUTTONDOWN => {
                ly.down = true;
                ly.strokes.push(vec![pt]);
                ly.segment(pt, pt);
                ly.present();
                // SAFETY: своё окно
                unsafe { SetCapture(h) };
            }
            WM_MOUSEMOVE if ly.down => {
                let last = *ly.strokes.last().and_then(|s| s.last()).unwrap_or(&pt);
                ly.strokes.last_mut().map(|s| s.push(pt));
                ly.segment(last, pt);
                // игровая мышь шлёт до 1000 движений в секунду — окно обновляем не чаще 60 раз
                if ly.shown.elapsed() >= Duration::from_millis(16) { ly.present(); }
            }
            WM_LBUTTONUP if ly.down => {
                ly.down = false;
                ly.present();
                // SAFETY: захват мыши брали сами
                unsafe { ReleaseCapture() };
            }
            // правая кнопка — убрать последний штрих
            WM_RBUTTONUP => {
                ly.strokes.pop();
                ly.redraw_all();
            }
            _ => return false,
        }
        true
    });
    // SAFETY: необработанное — системе
    if handled { 0 } else { unsafe { DefWindowProcW(h, msg, w, l) } }
}

/// Включить рисование над областью (экранные пиксели).
pub fn show(x: i32, y: i32, w: u32, h: u32, color: u32, thickness: u8) {
    let Some(win) = Layered::with("RustShooter.draw", 0, proc_) else { return };
    let Some(pm) = blank(w.max(1), h.max(1)) else { return };
    let mut ly = Layer { win, at: (x, y), strokes: Vec::new(), down: false, pm, color, width: size_for(Tool::Pen, thickness), shown: Instant::now() };
    ly.present();
    L.with(|c| *c.borrow_mut() = Some(ly));
}

/// Выключить: окно и штрихи исчезают, клики снова проходят к окнам под областью.
pub fn hide() { L.with(|c| c.borrow_mut().take()); }

pub fn is_on() -> bool { L.with(|c| c.borrow().is_some()) }

#[cfg(test)]
mod tests {
    use super::*;

    /// ReleaseCapture/DestroyWindow шлют сообщения в процедуру синхронно, пока состояние занято.
    #[test]
    fn reentrant_message_does_not_panic() {
        show(0, 0, 8, 8, 0xff0000, 3);
        assert!(is_on());
        L.with(|c| {
            let _busy = c.borrow_mut();
            // SAFETY: процедура вызывается напрямую; окно не нужно — уйдёт в DefWindowProc
            unsafe { proc_(std::ptr::null_mut(), WM_LBUTTONUP, 0, 0) };
        });
        hide();
        assert!(!is_on());
    }
    /// Крестик ставится всегда, даже пока состояние занято, и сообщение считается обработанным (TRUE).
    #[test]
    fn cursor_is_cross_even_while_busy() {
        show(0, 0, 8, 8, 0xff0000, 3);
        L.with(|c| {
            let _busy = c.borrow_mut();
            // SAFETY: процедура вызывается напрямую
            assert_eq!(unsafe { proc_(std::ptr::null_mut(), WM_SETCURSOR, 0, 0) }, 1);
        });
        hide();
    }
}
