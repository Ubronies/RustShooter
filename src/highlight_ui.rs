//! Окно подсветки курсора и кликов на время записи: 96×96 вокруг курсора, в видео попадает, мышь пропускает.
use crate::layered::Layered;
use rustshooter::record::highlight::ring;
use std::time::{Duration, Instant};
use tiny_skia::{Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

const SIZE: u32 = 96;
const WAVE: Duration = Duration::from_millis(300);

/// Окно живёт в замыкании таймера: уничтожение `Highlight` останавливает таймер и закрывает окно.
pub struct Highlight(#[allow(dead_code)] slint::Timer);

struct St { cursor: bool, clicks: bool, down: bool, waves: Vec<Instant>, drawn_empty: bool }

fn render(st: &St) -> Option<Pixmap> {
    let mut pm = Pixmap::new(SIZE, SIZE)?;
    let c = SIZE as f32 / 2.0;
    let mut p = Paint::default();
    p.anti_alias = true;
    if st.cursor {
        p.set_color_rgba8(0xff, 0xd6, 0x0a, 90);
        pm.fill_path(&PathBuilder::from_circle(c, c, 20.0)?, &p, tiny_skia::FillRule::Winding, Transform::identity(), None);
    }
    for w in &st.waves {
        let (r, a) = ring(w.elapsed().as_secs_f32() / WAVE.as_secs_f32());
        p.set_color_rgba8(0xff, 0xb3, 0x00, (a * 230.0) as u8);
        let st = Stroke { width: 3.0, ..Default::default() };
        pm.stroke_path(&PathBuilder::from_circle(c, c, r)?, &p, &st, Transform::identity(), None);
    }
    Some(pm)
}

/// None — обе галочки выключены или окно не создалось.
pub fn start(cursor: bool, clicks: bool) -> Option<Highlight> {
    if !cursor && !clicks { return None; }
    let l = Layered::new()?;
    let mut st = St { cursor, clicks, down: false, waves: Vec::new(), drawn_empty: false };
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(16), move || {
        let mut pt = POINT { x: 0, y: 0 };
        // SAFETY: простые запросы состояния мыши
        let down = unsafe { GetCursorPos(&mut pt); GetAsyncKeyState(VK_LBUTTON as i32) < 0 || GetAsyncKeyState(VK_RBUTTON as i32) < 0 };
        // shortcut: опрос раз в 16 мс пропустит клик короче кадра — у живой руки таких не бывает
        if st.clicks && down && !st.down { st.waves.push(Instant::now()); }
        st.down = down;
        st.waves.retain(|w| w.elapsed() < WAVE);
        let half = SIZE as i32 / 2;
        if st.waves.is_empty() && !st.cursor {
            if !st.drawn_empty { l.hide(); st.drawn_empty = true; }
        } else if let Some(pm) = render(&st) {
            st.drawn_empty = false;
            l.show(pt.x - half, pt.y - half, &pm);
        }
    });
    Some(Highlight(timer))
}
