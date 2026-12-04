#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod tray;
mod overlay;
mod install;
use slint::ComponentHandle;
use tray::TrayCmd;

fn main() {
    if std::env::args().any(|a| a == install::UNINSTALL_ARG) { return install::uninstall(); }
    if !tray::single() { return; }
    if install::is_installed() {
        // версия в «Приложениях» и путь автозапуска — к этой копии
        install::register_uninstall();
        let _ = rustshooter::winsys::set_autostart(rustshooter::settings::Settings::load().autostart);
    }
    // рисуем видеокартой (кадр 4K перерисовывается на каждое движение мыши); нет OpenGL — программно
    let sel = || slint::BackendSelector::new().with_winit_window_attributes_hook(overlay::window_attributes);
    if sel().renderer_name("femtovg".into()).select().is_err() { let _ = sel().renderer_name("software".into()).select(); }
    rustshooter::capture::warm_up();
    overlay::prewarm();
    tray::set_can_install(!install::is_installed() && !install::is_dev_build());
    let settings = SettingsWindow::new().expect("окно настроек");
    let weak = settings.as_weak();
    tray::set_silent(false);
    tray::install(move |cmd| { match cmd {
        TrayCmd::Settings | TrayCmd::About => { if let Some(w) = weak.upgrade() { let _ = w.show(); } }
        // временно до Task 9: выделение сохраняется в rs-overlay.png во временной папке
        TrayCmd::Screenshot | TrayCmd::Click => overlay::open(overlay::Mode::Region, &rustshooter::settings::Settings::load(), |o| {
            if let overlay::Outcome::Selected { shot, rect: (x, y, w, h), title } = o {
                let _ = image::imageops::crop_imm(&shot.image, x, y, w, h).to_image().save(std::env::temp_dir().join("rs-overlay.png"));
                tray::toast("RustShooter", &format!("{w}×{h} {title}"));
            }
            overlay::close();
        }),
        TrayCmd::Install => match install::install().and_then(|exe| { tray::release(); install::launch(&exe) }) {
            Ok(()) => { let _ = slint::quit_event_loop(); }
            Err(e) => tray::toast("RustShooter", &format!("Не установилось: {e}")),
        },
        TrayCmd::Quit => { let _ = slint::quit_event_loop(); }
        _ => tray::toast("RustShooter", "Будет в следующей версии"),
    }});
    // окон может не быть вовсе: программа живёт в трее
    slint::run_event_loop_until_quit().expect("цикл событий");
    tray::remove();
}
