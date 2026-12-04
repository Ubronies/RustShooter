#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod tray;
use slint::ComponentHandle;
use tray::TrayCmd;

fn main() {
    if !tray::single() { return; }
    let settings = SettingsWindow::new().expect("окно настроек");
    let weak = settings.as_weak();
    tray::set_silent(false);
    tray::install(move |cmd| match cmd {
        TrayCmd::Settings | TrayCmd::About => { if let Some(w) = weak.upgrade() { let _ = w.show(); } }
        TrayCmd::Quit => { let _ = slint::quit_event_loop(); }
        _ => tray::toast("RustShooter", "Будет в следующей версии"),
    });
    // окон может не быть вовсе: программа живёт в трее
    slint::run_event_loop_until_quit().expect("цикл событий");
    tray::remove();
}
