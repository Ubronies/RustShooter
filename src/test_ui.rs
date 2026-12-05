//! Окна Slint в тестах: софтверный рендер без окон Windows, события мыши шлём сами.
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static LAST: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
}

struct TestPlatform;
impl slint::platform::Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        let w = MinimalSoftwareWindow::new(Default::default());
        LAST.with(|l| *l.borrow_mut() = Some(w.clone()));
        Ok(w)
    }
}

/// Вызвать до создания первого окна в тесте (повторно — без вреда).
pub fn init() { let _ = slint::platform::set_platform(Box::new(TestPlatform)); }

/// Отрисовать последнее созданное окно целиком.
pub fn render(w: u32, h: u32) -> Vec<[u8; 4]> {
    let mut buf = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    LAST.with(|l| {
        let l = l.borrow();
        let win = l.as_ref().expect("окно не создано");
        win.request_redraw();
        win.draw_if_needed(|r| { r.render(&mut buf, w as usize); });
    });
    buf.iter().map(|p| [p.red, p.green, p.blue, p.alpha]).collect()
}
