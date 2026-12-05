// Throwaway spike: does DXGI / WGC capture an exclusive-fullscreen game without minimizing it?
use std::{thread, time::Duration};
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    dxgi_duplication_api::DxgiDuplicationApi,
    encoder::ImageFormat,
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::*,
};
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST}, UI::WindowsAndMessaging::GetCursorPos};

fn monitor_under_cursor() -> Monitor {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    Monitor::from_raw_hmonitor(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) })
}

struct One;
impl GraphicsCaptureApiHandler for One {
    type Flags = ();
    type Error = Box<dyn std::error::Error + Send + Sync>;
    fn new(_: Context<()>) -> Result<Self, Self::Error> { Ok(One) }
    fn on_frame_arrived(&mut self, f: &mut Frame, c: InternalCaptureControl) -> Result<(), Self::Error> {
        f.save_as_image("wgc.png", ImageFormat::Png)?;
        c.stop();
        Ok(())
    }
}

fn main() {
    println!("Через 10 секунд снимаю монитор под курсором. Переключайся в игру (полный экран)...");
    thread::sleep(Duration::from_secs(10));
    let m = monitor_under_cursor();
    println!("Монитор: {:?}", m.device_name());

    match DxgiDuplicationApi::new_options(m, &[windows_capture::dxgi_duplication_api::DxgiDuplicationFormat::Bgra8]) {
        Ok(mut dup) => {
            let mut ok = false;
            for _ in 0..30 {
                if let Ok(mut f) = dup.acquire_next_frame(100) {
                    if f.frame_info().LastPresentTime != 0 {
                        println!("DXGI: {:?}", f.save_as_image("dxgi.png", ImageFormat::Png));
                        ok = true;
                        break;
                    }
                }
            }
            if !ok { println!("DXGI: кадр не получен за 3 с"); }
        }
        Err(e) => println!("DXGI: ошибка {e}"),
    }

    let s = Settings::new(monitor_under_cursor(), CursorCaptureSettings::Default, DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default, MinimumUpdateIntervalSettings::Default, DirtyRegionSettings::Default, ColorFormat::Rgba8, ());
    println!("WGC: {:?}", One::start(s));
    println!("Готово: dxgi.png и wgc.png рядом с exe. Нажми Enter.");
    let _ = std::io::stdin().read_line(&mut String::new());
}
